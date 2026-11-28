//! The contents of each set. fixtures/README.md lists what each one is for; keep both in sync.

use jiff::Timestamp;
use jiff::tz::{Offset, TimeZone};

use super::audio::{Tags, flac, mp3};
use super::jpeg::{Exif, jpeg};
use super::pdf::{Info, pdf};
use super::{BASE, Tree};

struct Camera {
    make: &'static str,
    model: &'static str,
    lens: &'static str,
}

const CANON: Camera = Camera {
    make: "Canon",
    model: "Canon EOS R6",
    lens: "RF24-105mm F4 L IS USM",
};
const SONY: Camera = Camera {
    make: "SONY",
    model: "ILCE-7M4",
    lens: "FE 35mm F1.8",
};
const PIXEL: Camera = Camera {
    make: "Google",
    model: "Pixel 8",
    lens: "Pixel 8 back camera 6.9mm f/1.68",
};

/// Photos are taken in a +02:00 zone, the EXIF time is local to it.
fn photo(camera: &Camera, unix: u64, variant: u32) -> Vec<u8> {
    let zone = TimeZone::fixed(Offset::constant(2));
    let local = Timestamp::from_second(unix as i64)
        .expect("fixture times are valid")
        .to_zoned_datetime(zone);
    let taken = local.strftime("%Y:%m:%d %H:%M:%S").to_string();
    let exif = Exif {
        taken: &taken,
        offset: Some("+02:00"),
        make: camera.make,
        model: camera.model,
        lens: camera.lens,
        iso: [100, 200, 400, 800, 1600, 3200][variant as usize % 6],
        aperture: [(28, 10), (40, 10), (18, 10), (56, 10)][variant as usize % 4],
        shutter: [(1, 250), (1, 60), (1, 1000), (1, 8), (2, 1)][variant as usize % 5],
        focal_length: [(35, 1), (24, 1), (105, 1), (69, 10)][variant as usize % 4],
    };
    jpeg(64, 48, Some(&exif))
}

fn text(content: &str) -> Vec<u8> {
    format!("{content}\n").into_bytes()
}

/// 2024-09-01 14:03:00 +02:00, the composition example's EXIF date.
const TAKEN: u64 = BASE + 3 * 60;

pub(super) fn correctness() -> Tree {
    let mut tree = Tree::default();

    // The same visible name in NFC and in NFD, kept apart because APFS treats them as one name.
    tree.file("unicode/nfc/Caf\u{e9}.txt", text("nfc"));
    tree.file("unicode/nfd/Cafe\u{301}.txt", text("nfd"));
    tree.file("unicode/Gr\u{f6}\u{df}e Stra\u{df}e.txt", text("german"));
    tree.file("unicode/\u{1F389} Party.txt", text("emoji"));
    tree.file("unicode/\u{5199}\u{771F}.txt", text("cjk"));
    tree.file("unicode/\u{c6}sop \u{152}uvre.txt", text("ligatures"));

    // Case-only targets: lowercasing the extension or capitalizing changes only the case.
    tree.file("case/Photo.JPG", text("photo"));
    tree.file("case/readme.TXT", text("readme"));
    tree.file("case/MIXED case.md", text("mixed"));

    tree.file("swap/a.txt", text("a"));
    tree.file("swap/b.txt", text("b"));
    // 1 -> 2 -> 3 -> 1.
    tree.file("cycle/1.txt", text("1"));
    tree.file("cycle/2.txt", text("2"));
    tree.file("cycle/3.txt", text("3"));
    // Replacing `_` and `-` with a space makes all three the same name.
    tree.file("collision/report 1.txt", text("space"));
    tree.file("collision/report_1.txt", text("underscore"));
    tree.file("collision/report-1.txt", text("dash"));

    tree.file(
        "packages/Example.app/Contents/Info.plist",
        text("<plist version=\"1.0\"><dict/></plist>"),
    );
    tree.file(
        "packages/Example.app/Contents/MacOS/example",
        text("#!/bin/sh"),
    );
    tree.file(
        "packages/Holiday.photoslibrary/database/Photos.sqlite",
        text("not a database"),
    );
    tree.file(
        "packages/plain folder.app.backup/inside.txt",
        text("not a package"),
    );

    tree.file("hidden/.hidden.txt", text("hidden"));
    tree.file("hidden/.zshrc", text("export EDITOR=vi"));
    tree.file("hidden/.config/settings.toml", text("a = 1"));
    tree.file("hidden/visible.txt", text("visible"));

    tree.file("extensions/archive.tar.gz", text("tar.gz"));
    tree.file("extensions/backup.tar.bz2", text("tar.bz2"));
    tree.file("extensions/data.tar.xz", text("tar.xz"));
    tree.file("extensions/logs.tar.zst", text("tar.zst"));
    tree.file("extensions/report.final.txt", text("two dots"));
    tree.file("extensions/no_extension", text("none"));
    tree.file("extensions/trailing dot.", text("trailing dot"));
    tree.file("extensions/UPPER.TXT", text("upper"));
    tree.file("extensions/ leading space.txt", text("leading space"));

    tree.file("nested/top.txt", text("top"));
    tree.file("nested/level1/a.txt", text("a"));
    tree.file("nested/level1/level2/b.txt", text("b"));
    tree.file("nested/level1/level2/level3/deep.txt", text("deep"));
    tree.file("nested/Folder With Spaces/inner.txt", text("inner"));
    tree.dir("nested/empty folder");

    // Day first: 13.01 decides the group.
    tree.file("dates/dmy/Report 09.01.2024.txt", text("dmy"));
    tree.file("dates/dmy/Report 13.01.2024.txt", text("dmy"));
    tree.file("dates/dmy/Report 25.12.2023.txt", text("dmy"));
    // Month first: 09-13 decides the group.
    tree.file("dates/mdy/Statement 09-13-2024.txt", text("mdy"));
    tree.file("dates/mdy/Statement 10-02-2024.txt", text("mdy"));
    // Nothing above 12: the scan has to ask.
    tree.file("dates/ambiguous/Invoice 03.04.2024.txt", text("ambiguous"));
    tree.file("dates/ambiguous/Invoice 05.06.2024.txt", text("ambiguous"));
    for name in [
        "2024-09-01 Meeting",
        "2024_09_01 Notes",
        "20240901_Scan",
        "Trip 01.09.24",
        "Budget 2024-09",
        "Party 1 Sep 2024",
        "Party Sep 1, 2024",
        "Feier 3 Okt 2024",
        "Fest 24 Dezember 2024",
        "Not a date 31.02.2024",
        "Not a date 2024-13-01",
        "Version 1.2.3",
    ] {
        tree.file(format!("dates/formats/{name}.txt"), text(name));
    }

    // Values listed in fixtures/README.md; namechanger-meta tests read them back.
    let exif = Exif {
        taken: "2024:09:01 14:03:00",
        offset: Some("+02:00"),
        make: CANON.make,
        model: CANON.model,
        lens: CANON.lens,
        iso: 400,
        aperture: (28, 10),
        shutter: (1, 250),
        focal_length: (35, 1),
    };
    tree.file_at("media/IMG_4821.JPG", jpeg(64, 48, Some(&exif)), TAKEN);
    tree.file("media/no exif.jpg", jpeg(16, 16, None));
    let song = Tags {
        title: "Song Name",
        artist: "Caf\u{e9} Tacvba",
        album_artist: "Caf\u{e9} Tacvba",
        album: "Re",
        track: (7, 12),
        disc: (1, 1),
        year: 1994,
        genre: "Rock",
    };
    tree.file("media/track07 Song Name.flac", flac(&song));
    tree.file(
        "media/01 Intro.mp3",
        mp3(&Tags {
            title: "Intro",
            track: (1, 12),
            ..song
        }),
    );
    let report = Info {
        title: "Holiday Report",
        author: "Alex Example",
        subject: "Trip to Italy",
        created: "D:20240109093000+01'00'",
        pages: 3,
    };
    tree.file("media/Holiday Report 09.01.2024.pdf", pdf(&report));
    tree.file("media/Show.Name.S01E02.1080p.mkv", text("not a video"));
    tree.file("media/[Draft] Notes (v2).txt", text("draft"));

    tree.symlink("links/to file", "../media/IMG_4821.JPG");
    tree.symlink("links/to folder", "../nested");
    tree.symlink("links/dangling", "../missing.txt");

    tree
}

pub(super) fn demo() -> Tree {
    let mut tree = Tree::default();

    // A trip shot on three cameras over four days, and a Christmas folder.
    let trip = BASE + 86_400 * 30;
    for i in 0..12u32 {
        let at = trip + u64::from(i) * 7_919;
        tree.file_at(
            format!("Photos/Italy 2024/IMG_{:04}.JPG", 4821 + i),
            photo(&CANON, at, i),
            at,
        );
    }
    for i in 0..8u32 {
        let at = trip + 3_600 + u64::from(i) * 11_003;
        tree.file_at(
            format!("Photos/Italy 2024/DSC0{:04}.JPG", 1201 + i * 3),
            photo(&SONY, at, i + 2),
            at,
        );
    }
    for i in 0..6u32 {
        let at = trip + 7_200 + u64::from(i) * 13_331;
        let name = Timestamp::from_second(at as i64)
            .expect("valid")
            .strftime("PXL_%Y%m%d_%H%M%S000")
            .to_string();
        tree.file_at(
            format!("Photos/Italy 2024/{name}.jpg"),
            photo(&PIXEL, at, i + 1),
            at,
        );
    }
    let christmas = BASE + 86_400 * 114;
    for i in 0..6u32 {
        let at = christmas + u64::from(i) * 1_800;
        tree.file_at(
            format!("Photos/Christmas/IMG_{:04}.JPG", 5310 + i),
            photo(&CANON, at, i + 3),
            at,
        );
    }
    tree.file(
        "Photos/Christmas/Screenshot 2024-12-24 at 18.03.22.jpg",
        jpeg(32, 32, None),
    );

    let album = [
        "Ingrid",
        "Las Flores",
        "Esa Noche",
        "Pinche Juan",
        "Chilanga Banda",
        "El Aparato",
        "Las Batallas",
    ];
    for (i, title) in album.iter().enumerate() {
        let track = i as u32 + 1;
        let tags = Tags {
            title,
            artist: "Caf\u{e9} Tacvba",
            album_artist: "Caf\u{e9} Tacvba",
            album: "Re",
            track: (track, album.len() as u32),
            disc: (1, 1),
            year: 1994,
            genre: "Rock en espa\u{f1}ol",
        };
        tree.file(
            format!("Music/Re/track{track:02} {title}.flac"),
            flac(&tags),
        );
    }
    let mixed = [
        ("01 - intro.mp3", "Intro", "The Openers"),
        ("Artist_-_Song_(Official Video).mp3", "Song", "Artist"),
        ("bonus track (live).mp3", "Bonus Track", "Live Band"),
        (
            "Sigur R\u{f3}s - Hopp\u{ed}polla.mp3",
            "Hopp\u{ed}polla",
            "Sigur R\u{f3}s",
        ),
    ];
    for (i, (file, title, artist)) in mixed.iter().enumerate() {
        let tags = Tags {
            title,
            artist,
            album_artist: artist,
            album: "Mixtape",
            track: (i as u32 + 1, mixed.len() as u32),
            disc: (1, 1),
            year: 2008 + i as u32,
            genre: "Pop",
        };
        tree.file(format!("Music/Mixed/{file}"), mp3(&tags));
    }

    let scans = [
        ("Scan 09.01.2024.pdf", "Scan", "D:20240109101500+01'00'", 1),
        (
            "Holiday Report 09.01.2024.pdf",
            "Holiday Report",
            "D:20240109093000+01'00'",
            3,
        ),
        (
            "Invoice 2024-03-15.pdf",
            "Invoice 2024-117",
            "D:20240315120000+01'00'",
            2,
        ),
        ("scan0001.pdf", "", "D:20240402080000+02'00'", 1),
        ("scan0002.pdf", "", "D:20240402080100+02'00'", 4),
        (
            "Kontoauszug 31.03.2024.pdf",
            "Kontoauszug M\u{e4}rz",
            "D:20240331235900+02'00'",
            2,
        ),
    ];
    for (file, title, created, pages) in scans {
        tree.file(
            format!("Scans/{file}"),
            pdf(&Info {
                title,
                author: "Scanner",
                subject: "",
                created,
                pages,
            }),
        );
    }

    let downloads = [
        "invoice (1).pdf",
        "invoice (2).pdf",
        "Final_FINAL_v3 (copy).docx",
        "IMG-20240901-WA0003.jpg",
        "setup-v1.2.3-beta.dmg",
        "Report%20Q3%202024.pdf",
        "r\u{e9}sum\u{e9}  draft .txt",
        "archive.tar.gz",
        "Unbenannt.txt",
        "Untitled-1.txt",
    ];
    for file in downloads {
        let bytes = match file.rsplit_once('.').map(|(_, extension)| extension) {
            Some("pdf") => pdf(&Info {
                title: file,
                author: "",
                subject: "",
                created: "D:20240901120000Z",
                pages: 1,
            }),
            Some("jpg") => jpeg(32, 32, None),
            _ => text(file),
        };
        tree.file(format!("Downloads/{file}"), bytes);
    }

    for file in [
        "Show.Name.S01E01.720p.WEB.mkv",
        "Show.Name.S01E02.1080p.mkv",
        "show.name.s01e03.1080p.x265.mkv",
        "Show Name - 1x04 - The Fourth One.mkv",
        "Show.Name.S02E10.2160p.HDR.mkv",
    ] {
        tree.file(format!("TV/Show Name/{file}"), text(file));
    }

    tree
}

/// 100 folders of 10 folders of 100 files. Every tenth file is a JPEG with EXIF.
pub(super) fn capacity() -> Tree {
    let mut tree = Tree::default();
    let cameras = [&CANON, &SONY, &PIXEL];
    for n in 0..100_000u32 {
        let folder = format!("d{:02}/s{}", n / 1000, (n / 100) % 10);
        let at = BASE + u64::from(n) * 37;
        if n % 10 == 0 {
            let camera = cameras[(n / 10) as usize % 3];
            tree.file_at(
                format!("{folder}/IMG_{n:05}.JPG"),
                photo(camera, at, n / 10),
                at,
            );
        } else {
            tree.file_at(
                format!("{folder}/file {n:05} draft.txt"),
                text(&n.to_string()),
                at,
            );
        }
    }
    tree
}
