//! Every rule-model field read from the generated correctness fixtures, hashes against the
//! system tools, the cache, and cancellation.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use jiff::Timestamp;
use namechanger_core::metadata::{AudioField, ExifField, FileField, HashAlgorithm, PdfField};
use namechanger_core::{Field, FileId, Item, ItemKind, Metadata, MetadataSource, Value};
use namechanger_meta::{CancelToken, Cancelled, Meta, Progress};
use xtask::fixtures::{Set, generate};

fn fixtures() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = generate(Set::Correctness, dir.path()).unwrap().root;
    (dir, root)
}

fn item(path: &Path) -> Item {
    let meta = std::fs::symlink_metadata(path).unwrap();
    let kind = if meta.is_dir() {
        ItemKind::Folder
    } else if meta.is_symlink() {
        ItemKind::Symlink
    } else {
        ItemKind::File
    };
    Item {
        path: path.to_owned(),
        id: FileId {
            dev: meta.dev(),
            ino: meta.ino(),
        },
        size: if kind == ItemKind::File {
            meta.len()
        } else {
            0
        },
        modified: Timestamp::try_from(meta.modified().unwrap()).unwrap(),
        root: Arc::from(path.parent().unwrap()),
        kind,
    }
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

fn time(value: &str) -> Value {
    Value::Timestamp(value.parse().unwrap())
}

fn fetch(path: &Path, fields: &[Field]) -> Metadata {
    Meta::new().fetch(&item(path), fields).unwrap()
}

#[test]
fn exif_fields_come_from_the_jpeg_header() {
    let (_dir, root) = fixtures();
    let fields = [
        ExifField::Taken,
        ExifField::CameraMake,
        ExifField::CameraModel,
        ExifField::LensModel,
        ExifField::Iso,
        ExifField::Aperture,
        ExifField::Shutter,
        ExifField::FocalLength,
        ExifField::Width,
        ExifField::Height,
    ]
    .map(Field::Exif);
    let metadata = fetch(&root.join("media/IMG_4821.JPG"), &fields);
    let get = |field| metadata.get(Field::Exif(field)).cloned();

    // 14:03 at +02:00.
    assert_eq!(get(ExifField::Taken), Some(time("2024-09-01T12:03:00Z")));
    assert_eq!(get(ExifField::CameraMake), Some(text("Canon")));
    assert_eq!(get(ExifField::CameraModel), Some(text("Canon EOS R6")));
    assert_eq!(
        get(ExifField::LensModel),
        Some(text("RF24-105mm F4 L IS USM"))
    );
    // Raw values; core formats them as 400, f2.8, 1-250 and 35mm.
    assert_eq!(get(ExifField::Iso), Some(Value::Number(400.0)));
    assert_eq!(get(ExifField::Aperture), Some(Value::Number(2.8)));
    assert_eq!(get(ExifField::Shutter), Some(Value::Number(1.0 / 250.0)));
    assert_eq!(get(ExifField::FocalLength), Some(Value::Number(35.0)));
    assert_eq!(get(ExifField::Width), Some(Value::Number(64.0)));
    assert_eq!(get(ExifField::Height), Some(Value::Number(48.0)));
}

#[test]
fn files_without_exif_have_no_exif_fields() {
    let (_dir, root) = fixtures();
    let taken = [Field::Exif(ExifField::Taken)];
    assert_eq!(
        fetch(&root.join("media/no exif.jpg"), &taken),
        Metadata::default()
    );
    assert_eq!(
        fetch(&root.join("media/[Draft] Notes (v2).txt"), &taken),
        Metadata::default()
    );
    assert_eq!(fetch(&root.join("media"), &taken), Metadata::default());
}

#[test]
fn audio_tags_from_flac_and_mp3() {
    let (_dir, root) = fixtures();
    let fields = [
        AudioField::Title,
        AudioField::Artist,
        AudioField::AlbumArtist,
        AudioField::Album,
        AudioField::Track,
        AudioField::Disc,
        AudioField::Year,
        AudioField::Genre,
    ]
    .map(Field::Audio);
    for (file, title, track) in [
        ("media/track07 Song Name.flac", "Song Name", 7.0),
        ("media/01 Intro.mp3", "Intro", 1.0),
    ] {
        let metadata = fetch(&root.join(file), &fields);
        let get = |field| metadata.get(Field::Audio(field)).cloned();
        assert_eq!(get(AudioField::Title), Some(text(title)), "{file}");
        assert_eq!(get(AudioField::Artist), Some(text("Café Tacvba")), "{file}");
        assert_eq!(
            get(AudioField::AlbumArtist),
            Some(text("Café Tacvba")),
            "{file}"
        );
        assert_eq!(get(AudioField::Album), Some(text("Re")), "{file}");
        assert_eq!(get(AudioField::Track), Some(Value::Number(track)), "{file}");
        assert_eq!(get(AudioField::Disc), Some(Value::Number(1.0)), "{file}");
        assert_eq!(get(AudioField::Year), Some(Value::Number(1994.0)), "{file}");
        assert_eq!(get(AudioField::Genre), Some(text("Rock")), "{file}");
    }
}

#[test]
fn pdf_info_dictionary() {
    let (_dir, root) = fixtures();
    let fields = [
        PdfField::Title,
        PdfField::Author,
        PdfField::Subject,
        PdfField::Created,
        PdfField::Pages,
    ]
    .map(Field::Pdf);
    let metadata = fetch(&root.join("media/Holiday Report 09.01.2024.pdf"), &fields);
    let get = |field| metadata.get(Field::Pdf(field)).cloned();
    assert_eq!(get(PdfField::Title), Some(text("Holiday Report")));
    assert_eq!(get(PdfField::Author), Some(text("Alex Example")));
    assert_eq!(get(PdfField::Subject), Some(text("Trip to Italy")));
    // 09:30 at +01:00.
    assert_eq!(get(PdfField::Created), Some(time("2024-01-09T08:30:00Z")));
    assert_eq!(get(PdfField::Pages), Some(Value::Number(3.0)));
}

#[test]
fn file_fields_for_a_file_and_a_folder() {
    let (_dir, root) = fixtures();
    let fields = [
        FileField::Size,
        FileField::Kind,
        FileField::Created,
        FileField::Modified,
        FileField::Added,
    ]
    .map(Field::File);
    let photo = root.join("media/IMG_4821.JPG");
    let metadata = fetch(&photo, &fields);
    let get = |field| metadata.get(Field::File(field)).cloned();
    let size = std::fs::metadata(&photo).unwrap().len();
    assert_eq!(get(FileField::Size), Some(Value::Number(size as f64)));
    // The fixture mtime is the time taken.
    assert_eq!(get(FileField::Modified), Some(time("2024-09-01T12:03:00Z")));
    assert!(matches!(get(FileField::Created), Some(Value::Timestamp(_))));
    let type_id = fetch(&photo, &[Field::TypeId]);
    if cfg!(target_os = "macos") {
        assert_eq!(type_id.get(Field::TypeId), Some(&text("public.jpeg")));
        assert!(matches!(get(FileField::Kind), Some(Value::Text(name)) if name.contains("JPEG")));
        assert!(matches!(get(FileField::Added), Some(Value::Timestamp(_))));
    } else {
        assert_eq!(type_id.get(Field::TypeId), Some(&text("image/jpeg")));
        assert!(get(FileField::Kind).is_some());
        assert_eq!(get(FileField::Added), None);
    }

    let folder = fetch(&root.join("media"), &[Field::TypeId]);
    let expected = if cfg!(target_os = "macos") {
        "public.folder"
    } else {
        "inode/directory"
    };
    assert_eq!(folder.get(Field::TypeId), Some(&text(expected)));
}

/// The digest a system tool prints first on its output line.
fn tool(program: &str, args: &[&str], path: &Path) -> String {
    let output = Command::new(program).args(args).arg(path).output().unwrap();
    assert!(output.status.success(), "{program} failed");
    String::from_utf8(output.stdout)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_owned()
}

/// Bitwise CRC-32 (IEEE, reflected, polynomial 0xEDB88320) as the reference for crc32fast.
fn crc32_reference(bytes: &[u8]) -> String {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                crc >> 1 ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    format!("{:08x}", !crc)
}

#[test]
fn hashes_match_the_system_tools() {
    let (_dir, root) = fixtures();
    let fields = [
        HashAlgorithm::Md5,
        HashAlgorithm::Sha1,
        HashAlgorithm::Sha256,
        HashAlgorithm::Sha512,
        HashAlgorithm::Crc32,
    ]
    .map(Field::Hash);
    let md5 = if cfg!(target_os = "macos") {
        ("md5", &["-q"][..])
    } else {
        ("md5sum", &[][..])
    };
    for file in [
        "media/IMG_4821.JPG",
        "media/track07 Song Name.flac",
        "media/Holiday Report 09.01.2024.pdf",
        "swap/a.txt",
    ] {
        let path = root.join(file);
        let metadata = fetch(&path, &fields);
        let get = |algorithm| match metadata.get(Field::Hash(algorithm)) {
            Some(Value::Text(digest)) => digest.clone(),
            other => panic!("{file}: {other:?}"),
        };
        assert_eq!(get(HashAlgorithm::Md5), tool(md5.0, md5.1, &path), "{file}");
        for (algorithm, bits) in [
            (HashAlgorithm::Sha1, "1"),
            (HashAlgorithm::Sha256, "256"),
            (HashAlgorithm::Sha512, "512"),
        ] {
            assert_eq!(
                get(algorithm),
                tool("shasum", &["-a", bits], &path),
                "{file}"
            );
        }
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(get(HashAlgorithm::Crc32), crc32_reference(&bytes), "{file}");
    }
}

#[test]
fn a_second_read_is_served_from_the_cache() {
    let (dir, root) = fixtures();
    let photo = dir.path().join("copy.jpg");
    std::fs::copy(root.join("media/IMG_4821.JPG"), &photo).unwrap();
    let item = item(&photo);
    let fields = [
        Field::Exif(ExifField::Taken),
        Field::Hash(HashAlgorithm::Crc32),
    ];
    let meta = Meta::new();
    let first = meta.load(
        std::slice::from_ref(&item),
        &fields,
        &CancelToken::new(),
        &|_| {},
    );
    let first = first.unwrap().remove(0).unwrap();
    assert_eq!(first.iter().count(), 2);

    // The file is gone, so only the cache can answer.
    std::fs::remove_file(&photo).unwrap();
    assert_eq!(meta.fetch(&item, &fields).unwrap(), first);
    // The whole EXIF group came from the one header read.
    let iso = meta.fetch(&item, &[Field::Exif(ExifField::Iso)]).unwrap();
    assert_eq!(
        iso.get(Field::Exif(ExifField::Iso)),
        Some(&Value::Number(400.0))
    );
    // A group not read before needs the file.
    assert!(
        meta.fetch(&item, &[Field::Audio(AudioField::Title)])
            .is_err()
    );
    // A changed mtime is a different file.
    let changed = Item {
        modified: item
            .modified
            .checked_add(jiff::SignedDuration::from_secs(1))
            .unwrap(),
        ..item.clone()
    };
    assert!(meta.fetch(&changed, &fields).is_err());
    meta.clear();
    assert!(meta.fetch(&item, &fields).is_err());
}

#[test]
fn a_changed_file_replaces_its_cache_entry() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.txt");
    let crc = [Field::Hash(HashAlgorithm::Crc32)];
    let meta = Meta::new();
    std::fs::write(&path, "one").unwrap();
    let before = item(&path);
    let first = meta.fetch(&before, &crc).unwrap();

    std::fs::write(&path, "two, longer").unwrap();
    let after = item(&path);
    assert_eq!(after.id, before.id);
    let second = meta.fetch(&after, &crc).unwrap();
    assert_ne!(second, first);
    // The old values are gone: the old stamp reads the file again.
    std::fs::remove_file(&path).unwrap();
    assert!(meta.fetch(&before, &crc).is_err());
}

#[test]
fn load_reports_progress_and_keeps_item_order() {
    let (_dir, root) = fixtures();
    let paths = ["swap/a.txt", "media/IMG_4821.JPG", "swap/b.txt", "media"];
    let items: Vec<Item> = paths.iter().map(|path| item(&root.join(path))).collect();
    let bytes: u64 = items.iter().map(|item| item.size).sum();
    let last = Mutex::new(Vec::new());
    let fields = [Field::Hash(HashAlgorithm::Sha256)];
    let results = Meta::new()
        .load(&items, &fields, &CancelToken::new(), &|progress| {
            last.lock().unwrap().push(progress);
        })
        .unwrap();
    let digest = |index: usize| results[index].as_ref().unwrap().get(fields[0]).cloned();
    for index in 0..3 {
        let expected = tool("shasum", &["-a", "256"], &items[index].path);
        assert_eq!(digest(index), Some(text(&expected)), "{}", paths[index]);
    }
    // A folder has no hash.
    assert_eq!(digest(3), None);
    let reports = last.into_inner().unwrap();
    let done = reports
        .iter()
        .max_by_key(|p| (p.files_done, p.bytes_done))
        .unwrap();
    assert_eq!(
        *done,
        Progress {
            files_done: 4,
            files_total: 4,
            bytes_done: bytes,
            bytes_total: bytes,
        }
    );
}

#[test]
fn cancelling_stops_a_hash_and_caches_nothing_for_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.bin");
    std::fs::write(&path, vec![7u8; 64 << 20]).unwrap();
    let item = item(&path);
    let meta = Meta::new();
    let cancel = CancelToken::new();
    let fields = [Field::Hash(HashAlgorithm::Sha512)];
    let result = meta.load(std::slice::from_ref(&item), &fields, &cancel, &|progress| {
        if progress.bytes_done >= 4 << 20 {
            cancel.cancel();
        }
    });
    assert_eq!(result, Err(Cancelled));
    std::fs::remove_file(&path).unwrap();
    assert!(meta.fetch(&item, &fields).is_err());
}

#[test]
fn kind_is_the_readable_name_of_the_type_identifier() {
    let (_dir, root) = fixtures();
    let pdf = root.join("media/Holiday Report 09.01.2024.pdf");
    let metadata = fetch(&pdf, &[Field::File(FileField::Kind)]);
    let Some(Value::Text(name)) = metadata.get(Field::File(FileField::Kind)) else {
        panic!("no kind");
    };
    assert!(name.contains("PDF"), "{name}");
}

/// Movies made by ffmpeg, with and without Apple's creation date. Skipped without ffmpeg.
#[test]
fn movie_dates_prefer_apples_creation_date_over_mvhd() {
    let ffmpeg = |out: &Path, extra: &[&str]| {
        Command::new("ffmpeg")
            .args(["-nostdin", "-loglevel", "error", "-y", "-f", "lavfi"])
            .args(["-i", "color=c=black:s=16x16:d=0.1", "-c:v", "mpeg4"])
            .args(["-metadata", "creation_time=2024-09-01T12:03:00Z"])
            .args(extra)
            .arg(out)
            .status()
    };
    let dir = tempfile::tempdir().unwrap();
    let probe = dir.path().join("probe.mp4");
    if !ffmpeg(&probe, &[]).is_ok_and(|status| status.success()) {
        eprintln!("skipped: ffmpeg is not available");
        return;
    }
    let taken = [Field::Exif(ExifField::Taken)];
    let apple = [
        "-metadata",
        "com.apple.quicktime.creationdate=2024-09-01T16:03:00+0200",
        "-movflags",
        "use_metadata_tags",
    ];
    for ext in ["mov", "mp4"] {
        let plain = dir.path().join(format!("plain.{ext}"));
        let tagged = dir.path().join(format!("apple.{ext}"));
        assert!(ffmpeg(&plain, &[]).unwrap().success());
        assert!(ffmpeg(&tagged, &apple).unwrap().success());
        assert_eq!(
            fetch(&plain, &taken).get(taken[0]),
            Some(&time("2024-09-01T12:03:00Z")),
            "{ext} mvhd"
        );
        assert_eq!(
            fetch(&tagged, &taken).get(taken[0]),
            Some(&time("2024-09-01T14:03:00Z")),
            "{ext} apple"
        );
    }
}
