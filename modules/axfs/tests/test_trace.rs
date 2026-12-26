#![cfg(all(feature = "trace", not(feature = "myfs")))]

use axerrno::AxError;
use axfs::{
    fops::{File, OpenOptions},
    trace::*,
};

fn event(file_id: u64, offset: u64, n: usize) -> ReadEvent {
    ReadEvent {
        seq: 1,
        file_id,
        offset,
        requested: n,
        result: Ok(n),
    }
}
fn region(file_id: u64, page: u64) -> Region {
    Region {
        file_id,
        offset: page * REGION_SIZE,
    }
}

#[test]
fn split_actual_bytes_at_boundaries() {
    let mut e = event(1, 4090, 8192);
    e.result = Ok(20);
    let a = analyze(&[e], &Filter::default(), 2);
    assert_eq!(a.heat[&region(1, 0)].bytes, 6);
    assert_eq!(a.heat[&region(1, 1)].bytes, 14);
    assert_eq!(a.template, [region(1, 0), region(1, 1)]);
    assert_eq!(a.candidates, [region(1, 1), region(1, 0)]);
    assert_eq!(a.raw.short, 1);
    assert_eq!(
        coverage(&[e], &Filter::default(), &a.candidates[..1]),
        (1, 2)
    );
}

#[test]
fn multiple_pages_and_exact_end() {
    let a = analyze(
        &[event(3, 3000, 6000), event(3, 0, 4096)],
        &Filter::default(),
        9,
    );
    assert_eq!(a.heat.len(), 3);
    assert_eq!(
        a.heat[&region(3, 0)],
        Heat {
            accesses: 2,
            bytes: 5192
        }
    );
    assert_eq!(a.heat[&region(3, 1)].bytes, 4096);
    assert_eq!(a.heat[&region(3, 2)].bytes, 808);
}

#[test]
fn maximum_offset_does_not_wrap() {
    let a = analyze(&[event(1, u64::MAX, 1)], &Filter::default(), 1);
    assert_eq!(a.candidates[0].offset, u64::MAX - 4095);
}

#[test]
fn filter_request_and_start_not_actual_end() {
    let f = Filter {
        file_id: Some(2),
        offsets: Some(4..8),
        lengths: Some(3..=5),
        data_only: true,
    };
    let mut short = event(2, 4, 3);
    short.result = Ok(1);
    assert!(f.matches(&short));
    assert!(f.matches(&event(2, 7, 5)));
    for e in [
        event(1, 4, 3),
        event(2, 3, 3),
        event(2, 8, 3),
        event(2, 4, 2),
        event(2, 4, 6),
    ] {
        assert!(!f.matches(&e));
    }
}

#[test]
fn zero_error_and_eof_have_no_heat() {
    let mut eof = event(1, 10, 1);
    eof.result = Ok(0);
    let mut err = eof;
    err.result = Err(AxError::PermissionDenied);
    let a = analyze(
        &[eof, err, event(1, 0, 0)],
        &Filter {
            data_only: true,
            ..Default::default()
        },
        4,
    );
    assert_eq!((a.raw.eof, a.raw.errors, a.raw.events), (1, 1, 3));
    assert_eq!(a.selected.events, 0);
    assert!(a.template.is_empty());
    assert!(analyze(&[err, eof], &Filter::default(), 2).heat.is_empty());
}

#[test]
fn order_frequency_and_file_isolation() {
    let x = event(2, 4096, 1);
    let y = event(2, 0, 1);
    let z = event(1, 0, 1);
    let a = analyze(&[x, y, z, y, z, y], &Filter::default(), 2);
    assert_eq!(a.template, [region(2, 1), region(2, 0), region(1, 0)]);
    assert_eq!(a.candidates, [region(2, 0), region(1, 0)]);
    assert_eq!(
        coverage(&[z, x, x, y], &Filter::default(), &a.candidates),
        (2, 4)
    );
}

#[test]
fn every_top_k_matches_full_order() {
    let events: Vec<_> = (0..101).map(|i| event(i % 3, (i % 11) * 4096, 1)).collect();
    let f = Filter::default();
    let mut expected = analyze(&events, &f, 0).heat.into_iter().collect::<Vec<_>>();
    expected.sort_by_key(|(r, h)| (core::cmp::Reverse(h.accesses), *r));
    for k in 0..=35 {
        let a = analyze(&events, &f, k);
        assert_eq!(
            a.candidates,
            expected.iter().take(k).map(|(r, _)| *r).collect::<Vec<_>>()
        );
    }
    assert_eq!(coverage(&[], &f, &[]), (0, 0));
    assert!(analyze(&[], &f, 10).candidates.is_empty());
}

// One test owns the global filesystem and collector. Other tests are pure.
#[test]
fn fat_cursor_short_read_error_and_overflow() {
    axtask::init_scheduler();
    let image = std::fs::read("resources/fat16.img").unwrap();
    let disk = axdriver_block::ramdisk::RamDisk::copy_from_slice(&image);
    axfs::init_filesystems(axdriver::AxDeviceContainer::from_one(disk));
    let mut opts = OpenOptions::new();
    opts.read(true);
    let mut file = File::open("./short.txt", &opts).unwrap();
    let mut write = OpenOptions::new();
    write.write(true);
    let mut wo = File::open("/short.txt", &write).unwrap();
    let mut buf = [0; 64];
    assert_eq!(file.read_at(0, &mut buf).unwrap(), 14);
    assert!(stop().events.is_empty());
    start(8).unwrap();
    assert_eq!(start(1), Err(AxError::AlreadyExists));
    assert_eq!(file.read(&mut buf[..3]).unwrap(), 3);
    assert_eq!(file.read_at(13, &mut buf).unwrap(), 1);
    assert_eq!(file.read(&mut buf).unwrap(), 11);
    assert_eq!(file.read(&mut buf).unwrap(), 0);
    assert_eq!(wo.read(&mut buf), Err(AxError::PermissionDenied));
    assert_eq!(wo.seek(axio::SeekFrom::Current(0)).unwrap(), 0);
    let c = stop();
    assert_eq!(c.events.len(), 5);
    for (i, e) in c.events.iter().enumerate() {
        assert_eq!(e.seq, i as u64 + 1);
        assert_eq!(e.file_id, file_id("/short.txt"));
        assert_eq!(e.offset, [0, 13, 3, 14, 0][i]);
        assert_eq!(e.requested, if i == 0 { 3 } else { 64 });
        assert_eq!(
            e.result,
            [Ok(3), Ok(1), Ok(11), Ok(0), Err(AxError::PermissionDenied)][i]
        );
    }
    for capacity in [0, 4] {
        start(capacity).unwrap();
        for _ in 0..10 {
            assert_eq!(file.read_at(0, &mut buf).unwrap(), 14);
        }
        let c = stop();
        assert_eq!(c.events.len(), capacity);
        assert_eq!(c.dropped, 10 - capacity as u64);
    }
    assert_eq!(start(usize::MAX), Err(AxError::NoMemory));

    // Exercise the public std-like API as well as the lower-level operations.
    use axio::prelude::Read;
    axfs::api::set_current_dir("/very/long").unwrap();
    let mut relative = axfs::api::File::open("path/test.txt").unwrap();
    axfs::api::set_current_dir("/").unwrap();
    let mut absolute = axfs::api::File::open("/very/long/path/test.txt").unwrap();
    start(2).unwrap();
    assert_eq!(relative.read(&mut buf).unwrap(), 14);
    assert_eq!(absolute.read(&mut buf).unwrap(), 14);
    let c = stop();
    assert_eq!(c.dropped, 0);
    assert_eq!(c.events.len(), 2);
    assert!(
        c.events
            .iter()
            .all(|e| e.file_id == file_id("/very/long/path/test.txt"))
    );
}
