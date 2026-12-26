//! Optional host control: remove virtio and filesystem-image transport jitter.
#![cfg(all(feature = "trace", not(feature = "myfs")))]
use axfs::{
    fops::{File, OpenOptions},
    trace,
};
use std::{hint::black_box, time::Instant};

const N: usize = 32768;

fn measure(file: &File, on: bool) -> u128 {
    if on {
        trace::start(N).unwrap();
    }
    let mut buf = [0; 512];
    let t = Instant::now();
    for _ in 0..N {
        let n = file.read_at(0, black_box(&mut buf)).unwrap();
        assert_eq!(n, 512);
        black_box(&buf);
    }
    let elapsed = t.elapsed().as_nanos();
    if on {
        let capture = trace::stop();
        assert_eq!(capture.events.len(), N);
        assert_eq!(capture.dropped, 0);
    }
    elapsed
}

#[test]
#[ignore = "run explicitly with --release --ignored --nocapture"]
fn fat_ramdisk_control() {
    axtask::init_scheduler();
    let data = std::fs::read("resources/fat16.img").unwrap();
    let disk = axdriver_block::ramdisk::RamDisk::copy_from_slice(&data);
    axfs::init_filesystems(axdriver::AxDeviceContainer::from_one(disk));
    let mut opts = OpenOptions::new();
    opts.read(true);
    let file = File::open("/long.txt", &opts).unwrap();
    measure(&file, false);
    measure(&file, true);
    for trial in 0..12 {
        let first = trial % 2 == 1;
        let a = measure(&file, first);
        let b = measure(&file, !first);
        let (off, on) = if first { (b, a) } else { (a, b) };
        println!("RAM,{trial},{N},{off},{on}");
    }
}
