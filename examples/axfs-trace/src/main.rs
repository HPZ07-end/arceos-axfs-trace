//! Deterministic FAT workload. Each request is a single logical read, including short reads.
#![no_std]
#![no_main]

#[macro_use]
extern crate axstd as std;
extern crate alloc;

use alloc::vec;
use axfs::{
    api,
    fops::{File, OpenOptions},
    trace::{self, Capture, Filter, Region},
};
use std::time::Instant;

const PAGE: usize = 4096;
const MODEL: &str = "/model.bin";
const COUNT: usize = 128;

fn open(path: &str) -> File {
    let mut opts = OpenOptions::new();
    opts.read(true);
    File::open(path, &opts).unwrap()
}

fn read(file: &File, page: usize, buf: &mut [u8]) -> usize {
    let n = file.read_at((page * PAGE) as u64, buf).unwrap();
    assert!(n > 0);
    n
}

fn sequence(model: &File, config: &File, log: &File, mode: &str, later: bool) -> Capture {
    let mut buf = [0; PAGE];
    trace::start(512).unwrap();
    for i in 0..96 {
        // Subsequent pass shifts the scan and replaces one of the four hot pages.
        let scan = 1 + (i + usize::from(later) * 7) % 32;
        let hot = if later {
            [19, 7, 23, 30]
        } else {
            [19, 7, 23, 11]
        };
        let page = if mode == "scan" || i % 5 == 0 {
            scan
        } else {
            hot[i % 4]
        };
        read(model, page, &mut buf);
        if mode == "mixed" && i % 4 == 0 {
            read(config, 0, &mut buf[..64]);
            read(log, i % 16, &mut buf);
            read(model, 0, &mut buf);
            read(model, 3, &mut buf[..128]);
        }
    }
    let capture = trace::stop();
    assert_eq!(capture.dropped, 0);
    capture
}

fn evaluate(model: &File, config: &File, log: &File, mode: &str) {
    let train = sequence(model, config, log, mode, false);
    let mut filter = Filter::default();
    let id = trace::file_id(MODEL);
    for stage in 0..4 {
        match stage {
            1 => filter.file_id = Some(id),
            2 => filter.offsets = Some(PAGE as u64..(33 * PAGE) as u64),
            3 => {
                filter.lengths = Some(PAGE..=65536);
                filter.data_only = true;
            }
            _ => {}
        }
        let a = trace::analyze(&train.events, &filter, 0);
        println!(
            "FILTER,{mode},{stage},{},{},{},{}",
            a.selected.events, a.selected.bytes, a.selected.short, a.selected.errors
        );
    }
    let a = trace::analyze(&train.events, &filter, 32);
    assert_eq!(a.selected.events, 96);
    assert_eq!(a.raw.errors, 0);
    println!(
        "TEMPLATE,{mode},{:?}",
        a.template
            .iter()
            .map(|r| r.offset / 4096)
            .collect::<alloc::vec::Vec<_>>()
    );
    for r in &a.candidates {
        let h = a.heat[r];
        println!("HOT,{mode},{},{},{}", r.offset / 4096, h.accesses, h.bytes);
    }
    // Freeze candidates before observing the next pass.
    let test = sequence(model, config, log, mode, true);
    for (phase, capture) in [("train", &train), ("test", &test)] {
        for e in &capture.events {
            println!(
                "EVENT,{mode},{phase},{},{},{},{},{}",
                e.seq,
                e.file_id,
                e.offset,
                e.requested,
                e.result.unwrap()
            );
        }
    }
    for k in [1, 4, 8, 16, 32] {
        let top = &a.candidates[..k.min(a.candidates.len())];
        let (hits, total) = trace::coverage(&test.events, &filter, top);
        let prefix: alloc::vec::Vec<_> = (1..=top.len())
            .map(|p| Region {
                file_id: id,
                offset: (p * PAGE) as u64,
            })
            .collect();
        let (base, _) = trace::coverage(&test.events, &filter, &prefix);
        println!("COVER,{mode},{k},{},{hits},{total},{base}", top.len());
    }
}

fn measure(file: &File, len: usize, on: bool) -> (u128, usize) {
    let mut buf = [0; PAGE];
    if on {
        trace::start(COUNT).unwrap();
    }
    let mut bytes = 0;
    let start = Instant::now();
    for i in 0..COUNT {
        bytes += read(file, i % 4, &mut buf[..len]);
    }
    let ns = start.elapsed().as_nanos();
    if on {
        let c = trace::stop();
        assert_eq!(c.events.len(), COUNT);
        assert_eq!(c.dropped, 0);
    }
    (ns, bytes)
}

#[unsafe(no_mangle)]
fn main() {
    for (path, size) in [
        (MODEL, 33 * PAGE),
        ("/config.txt", PAGE),
        ("/log.txt", 16 * PAGE),
    ] {
        api::write(path, vec![0x5au8; size]).unwrap();
        assert_eq!(api::metadata(path).unwrap().len(), size as u64);
    }
    let model = open(MODEL);
    let config = open("/config.txt");
    let log = open("/log.txt");
    println!("MODEL,{}", trace::file_id(MODEL));
    for len in [512, PAGE] {
        measure(&model, len, false);
        measure(&model, len, true);
        for trial in 0..6 {
            let first = trial % 2 == 1;
            let a = measure(&model, len, first);
            let b = measure(&model, len, !first);
            assert_eq!(a.1, b.1);
            let (off, on) = if first { (b, a) } else { (a, b) };
            println!("BENCH,{len},{trial},{COUNT},{},{},{}", a.1, off.0, on.0);
        }
    }
    for mode in ["scan", "hot", "mixed"] {
        evaluate(&model, &config, &log, mode);
    }
    println!("AXFS_DONE");
}
