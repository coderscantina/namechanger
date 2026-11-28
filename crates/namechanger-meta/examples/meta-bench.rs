//! Milestone 04 timings. Run in release:
//!
//! ```sh
//! cargo run --release -p namechanger-meta --example meta-bench -- exif 10000
//! cargo run --release -p namechanger-meta --example meta-bench -- cancel 1024
//! ```
//!
//! `exif N` copies the fixture JPEG N times into a temp dir and loads the EXIF date twice:
//! cold (first read in this fresh process, OS page cache warm from the copy) and warm (served
//! from the cache). `cancel MB` hashes a file of MB megabytes with SHA-256, cancels after
//! 200 ms and prints how long the load took to return after the cancel.

use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use jiff::Timestamp;
use namechanger_core::metadata::{ExifField, HashAlgorithm};
use namechanger_core::{Field, FileId, Item, ItemKind};
use namechanger_meta::{CancelToken, Meta};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let count = |default| args.get(1).and_then(|n| n.parse().ok()).unwrap_or(default);
    match args.first().map(String::as_str) {
        Some("exif") => exif(count(10_000)),
        Some("cancel") => cancel(count(1024)),
        _ => eprintln!("usage: bench exif [files] | bench cancel [megabytes]"),
    }
}

fn item(path: &Path) -> Item {
    let meta = std::fs::metadata(path).expect("stat");
    Item {
        path: path.to_owned(),
        id: FileId {
            dev: meta.dev(),
            ino: meta.ino(),
        },
        size: meta.len(),
        modified: Timestamp::try_from(meta.modified().expect("mtime")).expect("mtime"),
        root: Arc::from(path.parent().expect("parent")),
        kind: ItemKind::File,
    }
}

fn exif(files: usize) {
    let dir = tempfile::tempdir().expect("temp dir");
    let fixtures =
        xtask::fixtures::generate(xtask::fixtures::Set::Correctness, dir.path()).expect("fixtures");
    let source = fixtures.root.join("media/IMG_4821.JPG");
    let photos = dir.path().join("photos");
    std::fs::create_dir(&photos).expect("photos dir");
    let items: Vec<Item> = (0..files)
        .map(|n| {
            let path = photos.join(format!("IMG_{n:05}.JPG"));
            std::fs::copy(&source, &path).expect("copy");
            item(&path)
        })
        .collect();
    let fields = [Field::Exif(ExifField::Taken)];
    let meta = Meta::new();
    for pass in ["cold", "warm"] {
        let started = Instant::now();
        let results = meta
            .load(&items, &fields, &CancelToken::new(), &|_| {})
            .expect("not cancelled");
        let elapsed = started.elapsed();
        let dated = results
            .iter()
            .filter(|result| matches!(result, Ok(metadata) if metadata.get(fields[0]).is_some()))
            .count();
        println!("exif {pass}: {files} files, {dated} dated, {elapsed:.1?}");
    }
}

fn cancel(megabytes: usize) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("big.bin");
    let block: Vec<u8> = (0..1 << 20).map(|i: u32| (i * 31 % 251) as u8).collect();
    {
        use std::io::Write;
        let mut file = std::fs::File::create(&path).expect("create");
        for _ in 0..megabytes {
            file.write_all(&block).expect("write");
        }
    }
    let items = [item(&path)];
    let meta = Meta::new();
    let token = CancelToken::new();
    let fields = [Field::Hash(HashAlgorithm::Sha256)];
    std::thread::scope(|scope| {
        let worker = scope.spawn(|| meta.load(&items, &fields, &token, &|_| {}));
        std::thread::sleep(Duration::from_millis(200));
        let cancelled_at = Instant::now();
        token.cancel();
        let result = worker.join().expect("worker");
        println!(
            "cancel: {megabytes} MB sha256, cancelled after 200 ms, returned {:?} in {:.2?}",
            result.map(|_| ()),
            cancelled_at.elapsed()
        );
    });
    let started = Instant::now();
    meta.load(&items, &fields, &CancelToken::new(), &|_| {})
        .expect("not cancelled");
    println!(
        "full hash: {megabytes} MB sha256 in {:.2?}",
        started.elapsed()
    );
}
