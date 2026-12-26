//! System-wide logical read tracing. Start and stop between workloads.
//! Events are ordered by completion (acquisition of the collector lock).
//! No filesystem calls, allocation or logging while recording a read.
use alloc::{collections::BTreeMap, vec::Vec};
use axerrno::{AxError, AxResult};
use axsync::Mutex;
use core::sync::atomic::{AtomicBool, Ordering};

/// Stable FNV-1a identifier of a canonical absolute path, not an inode.
pub fn file_id(absolute_path: &str) -> u64 {
    absolute_path.bytes().fold(0xcbf29ce484222325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    })
}

/// One completed read, including unsuccessful calls.
#[derive(Clone, Copy, Debug)]
pub struct ReadEvent {
    /// One-based position within the capture.
    pub seq: u64,
    /// Identifier computed at open time.
    pub file_id: u64,
    /// Byte position before reading.
    pub offset: u64,
    /// Buffer size.
    pub requested: usize,
    /// Bytes actually transferred or the original axfs error.
    pub result: AxResult<usize>,
}

/// A stopped session owns its buffer so analysis does not lock the collector.
#[derive(Default, Debug)]
pub struct Capture {
    /// Earliest events, in order.
    pub events: Vec<ReadEvent>,
    /// New events discarded at capacity.
    pub dropped: u64,
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static SESSION: Mutex<Option<(usize, Capture)>> = Mutex::new(None);

/// Begin a fresh capture. A second start cannot erase an active session.
pub fn start(capacity: usize) -> AxResult {
    let mut capture = Capture::default();
    capture
        .events
        .try_reserve_exact(capacity)
        .map_err(|_| AxError::NoMemory)?;
    let mut session = SESSION.lock();
    if session.is_some() {
        return Err(AxError::AlreadyExists);
    }
    *session = Some((capacity, capture));
    ENABLED.store(true, Ordering::Release);
    Ok(())
}

/// Disable tracing and transfer the captured events to the caller.
pub fn stop() -> Capture {
    let mut session = SESSION.lock();
    ENABLED.store(false, Ordering::Release);
    session
        .take()
        .map(|(_, capture)| capture)
        .unwrap_or_default()
}

pub(crate) fn record(file_id: u64, offset: u64, requested: usize, result: AxResult<usize>) {
    if !ENABLED.load(Ordering::Acquire) {
        return;
    }
    if let Some((capacity, capture)) = SESSION.lock().as_mut() {
        if capture.events.len() >= *capacity {
            capture.dropped = capture.dropped.saturating_add(1);
            return;
        }
        capture.events.push(ReadEvent {
            seq: capture.events.len() as u64 + 1,
            file_id,
            offset,
            requested,
            result,
        });
    }
}

/// Conditions are combined with AND. None means unrestricted.
#[derive(Default, Clone, Debug)]
pub struct Filter {
    /// Match this path identifier.
    pub file_id: Option<u64>,
    /// Half-open range of starting offsets.
    pub offsets: Option<core::ops::Range<u64>>,
    /// Inclusive range of requested lengths.
    pub lengths: Option<core::ops::RangeInclusive<usize>>,
    /// Exclude errors and reads returning zero.
    pub data_only: bool,
}

impl Filter {
    /// Test a single event before expanding it into regions.
    pub fn matches(&self, e: &ReadEvent) -> bool {
        self.file_id.is_none_or(|id| id == e.file_id)
            && self.offsets.as_ref().is_none_or(|r| r.contains(&e.offset))
            && self
                .lengths
                .as_ref()
                .is_none_or(|r| r.contains(&e.requested))
            && (!self.data_only || matches!(e.result, Ok(n) if n > 0))
    }
}

/// Logical region width in bytes.
pub const REGION_SIZE: u64 = 4096;

/// File and aligned byte offset of a logical region.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Region {
    /// File identifier.
    pub file_id: u64,
    /// Start of the region, in bytes.
    pub offset: u64,
}

/// Statistics for one region.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Heat {
    /// Number of reads touching this region.
    pub accesses: u64,
    /// Actual bytes transferred in this region.
    pub bytes: u64,
}

/// Raw or selected event totals.
#[derive(Default, Debug)]
pub struct Totals {
    /// Count of recorded events, including errors.
    pub events: usize,
    /// Actual bytes read.
    pub bytes: u64,
    /// Failed reads.
    pub errors: usize,
    /// Nonempty requests that returned zero.
    pub eof: usize,
    /// Positive transfers smaller than requested.
    pub short: usize,
}

impl Totals {
    fn add(&mut self, e: &ReadEvent) {
        self.events += 1;
        match e.result {
            Err(_) => self.errors += 1,
            Ok(0) => self.eof += usize::from(e.requested > 0),
            Ok(n) => {
                self.bytes += n as u64;
                self.short += usize::from(n < e.requested);
            }
        }
    }
}

/// Results for the retained portion of a capture.
#[derive(Default, Debug)]
pub struct Analysis {
    /// Before filtering.
    pub raw: Totals,
    /// After filtering.
    pub selected: Totals,
    /// Complete histogram.
    pub heat: BTreeMap<Region, Heat>,
    /// Most frequently touched regions, up to K.
    pub candidates: Vec<Region>,
    /// Unique regions in first-touch order, independent of K.
    pub template: Vec<Region>,
}

/// Split actual transfers only. Inclusive last byte avoids end-exclusive overflow.
fn visit(e: &ReadEvent, mut f: impl FnMut(Region, u64)) {
    let Ok(n) = e.result else { return };
    if n == 0 {
        return;
    }
    let last = e.offset.saturating_add(n as u64 - 1);
    let mut pos = e.offset;
    loop {
        let offset = pos / REGION_SIZE * REGION_SIZE;
        let end = last.min(offset + (REGION_SIZE - 1));
        f(
            Region {
                file_id: e.file_id,
                offset,
            },
            end - pos + 1,
        );
        if end == last {
            break;
        }
        pos = end + 1;
    }
}

/// Rank by descending reads, descending bytes, then ascending file and offset.
pub fn analyze(events: &[ReadEvent], filter: &Filter, k: usize) -> Analysis {
    use core::cmp::Reverse;
    let mut out = Analysis::default();
    for e in events {
        out.raw.add(e);
        if !filter.matches(e) {
            continue;
        }
        out.selected.add(e);
        visit(e, |r, n| {
            let h = out.heat.entry(r).or_default();
            if h.accesses == 0 {
                out.template.push(r)
            }
            h.accesses += 1;
            h.bytes += n;
        });
    }
    // Filter comparisons and template-only callers do not need a ranking buffer.
    if k == 0 {
        return out;
    }
    let mut ranked: Vec<_> = out
        .heat
        .iter()
        .map(|(&r, h)| (Reverse(h.accesses), Reverse(h.bytes), r))
        .collect();
    if k < ranked.len() {
        ranked.select_nth_unstable(k);
        ranked.truncate(k);
    }
    ranked.sort_unstable();
    out.candidates = ranked.into_iter().map(|(_, _, r)| r).collect();
    out
}

/// Count hits and total region touches on a later sequence. (0,0) means no data.
pub fn coverage(events: &[ReadEvent], filter: &Filter, candidates: &[Region]) -> (u64, u64) {
    let set: alloc::collections::BTreeSet<_> = candidates.iter().copied().collect();
    let (mut hits, mut total) = (0, 0);
    for e in events.iter().filter(|e| filter.matches(e)) {
        visit(e, |r, _| {
            hits += u64::from(set.contains(&r));
            total += 1;
        });
    }
    (hits, total)
}
