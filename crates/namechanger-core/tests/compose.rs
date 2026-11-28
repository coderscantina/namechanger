//! The composition examples of the rule model contract, and table tests per part.

mod common;

use common::{Double, at, compose, context, item, item_of, names, rules};
use namechanger_core::metadata::{AudioField, ExifField, FileField, HashAlgorithm, PdfField};
use namechanger_core::{
    Composer, Conflict, Field, ItemKind, NameError, NoMetadata, Platform, RuleAt, RuleErrorKind,
    Status, Value, Warning, required_fields,
};

fn text(value: &str) -> Value {
    Value::Text(value.into())
}

#[test]
fn contract_composition_examples() {
    let photo = rules(
        r#"
[[part]]
kind = "date"
source = "exif.taken"
format = "YYYY-MM-DD"

[[part]]
kind = "text"
text = " "

[[part]]
kind = "serializer"
padding = 3
scope = "folder"

[[part]]
kind = "original"
enabled = false

[[part]]
kind = "extension"
mode = "keep"

[[part.change]]
kind = "transform"
case = "lower"
"#,
    );
    let exif = Double::default().with(
        "/r/media/IMG_4821.JPG",
        [(
            Field::Exif(ExifField::Taken),
            Value::Timestamp(at("2024-09-01T12:03:00Z")),
        )],
    );
    assert_eq!(
        names(&compose(&photo, &[item("/r/media/IMG_4821.JPG")], &exif)),
        ["2024-09-01 001.jpg"]
    );

    let report = rules(
        r#"
[[part]]
kind = "original"

[[part.change]]
kind = "date"
from = ["DD.MM.YYYY"]
to = "YYYY-MM-DD"
"#,
    );
    assert_eq!(
        names(&compose(
            &report,
            &[item("/r/Holiday Report 09.01.2024.pdf")],
            &NoMetadata
        )),
        ["Holiday Report 2024-01-09.pdf"]
    );

    let draft = rules(
        r#"
[[part]]
kind = "original"

[[part.change]]
kind = "remove_characters"
brackets = true
brackets_content = true
"#,
    );
    assert_eq!(
        names(&compose(
            &draft,
            &[item("/r/[Draft] Notes (v2).txt")],
            &NoMetadata
        )),
        ["Notes.txt"]
    );

    let song = rules(
        r#"
[[part]]
kind = "audio"
field = "artist"

[[part]]
kind = "text"
text = " - "

[[part]]
kind = "audio"
field = "track"
padding = 2

[[part]]
kind = "text"
text = " "

[[part]]
kind = "audio"
field = "title"

[[part]]
kind = "original"
enabled = false

[[whole]]
kind = "remove_characters"
accents = true
"#,
    );
    let tags = Double::default().with(
        "/r/track07 Song Name.flac",
        [
            (Field::Audio(AudioField::Artist), text("Caf\u{e9} Tacvba")),
            (Field::Audio(AudioField::Track), Value::Number(7.0)),
            (Field::Audio(AudioField::Title), text("Song Name")),
        ],
    );
    assert_eq!(
        names(&compose(&song, &[item("/r/track07 Song Name.flac")], &tags)),
        ["Cafe Tacvba - 07 Song Name.flac"]
    );

    let episode = rules(
        r#"
[[part]]
kind = "text"
text = "Show Name "

[[part]]
kind = "smart_extract"
pattern = "episode"
occurrence = "first"

[[part]]
kind = "original"
enabled = false
"#,
    );
    assert_eq!(
        names(&compose(
            &episode,
            &[item("/r/Show.Name.S01E02.1080p.mkv")],
            &NoMetadata
        )),
        ["Show Name S01E02.mkv"]
    );
}

#[test]
fn parts_concatenate_in_list_order_and_changes_stay_in_their_part() {
    let list = rules(
        r#"
[[part]]
kind = "text"
text = "a-"

[[part.change]]
kind = "transform"
case = "upper"

[[part]]
kind = "original"

[[part.change]]
kind = "find_replace"
find = "-"
replace = "_"
occurrence = "all"

[[part]]
kind = "text"
text = "-z"

[[whole]]
kind = "insert"
text = "!"
at = "end"
"#,
    );
    assert_eq!(
        names(&compose(&list, &[item("/r/x-y.txt")], &NoMetadata)),
        ["A-x_y-z!.txt"]
    );
}

#[test]
fn text_and_original_keep_unicode_as_given() {
    let list = rules(
        "[[part]]\nkind = \"text\"\ntext = \"\u{1F389} \"\n\n[[part]]\nkind = \"original\"\n",
    );
    let rows = compose(
        &list,
        &[item("/r/Cafe\u{301}.txt"), item("/r/\u{5199}\u{771F}.txt")],
        &NoMetadata,
    );
    assert_eq!(
        names(&rows),
        [
            "\u{1F389} Cafe\u{301}.txt",
            "\u{1F389} \u{5199}\u{771F}.txt"
        ]
    );
    assert_eq!(rows[0].changed_new(), 0..5);
    assert_eq!(rows[0].changed_old(), 0..0);
}

#[test]
fn date_part_sources() {
    let date = |source: &str, format: &str| {
        rules(&format!(
            "[[part]]\nkind = \"date\"\nsource = \"{source}\"\nformat = \"{format}\"\nfallback = \"undated\"\n\n[[part]]\nkind = \"original\"\nenabled = false\n"
        ))
    };
    let meta = Double::default().with(
        "/r/a.txt",
        [
            (
                Field::File(FileField::Created),
                Value::Timestamp(at("2023-01-02T03:04:05Z")),
            ),
            (
                Field::Exif(ExifField::Taken),
                Value::Timestamp(at("2024-09-01T12:03:00Z")),
            ),
        ],
    );
    let one = |source, format| {
        let rows = compose(&date(source, format), &[item("/r/a.txt")], &meta);
        (rows[0].name().to_owned(), rows[0].warnings().to_vec())
    };
    let table = [
        (
            "created",
            "YYYY-MM-DD HH.mm",
            "2023-01-02 05.04.txt",
            vec![],
        ),
        ("modified", "YYYYMMDD", "20240305.txt", vec![]),
        ("exif.taken", "DD MMM YY", "01 Sep 24.txt", vec![]),
        ("now", "YYYY-'W'WW", "2024-W52.txt", vec![]),
        ("now", "HH:mmZ", "18:00Z.txt", vec![]),
        (
            "added",
            "YYYY",
            "undated.txt",
            vec![Warning::MissingField(Field::File(FileField::Added))],
        ),
    ];
    for (source, format, expected, warnings) in table {
        assert_eq!(
            one(source, format),
            (expected.to_owned(), warnings),
            "{source} {format}"
        );
    }
}

#[test]
fn serializer_numbers_display_order_per_list_or_folder() {
    let serial = |params: &str| {
        rules(&format!(
            "[[part]]\nkind = \"original\"\n\n[[part]]\nkind = \"serializer\"\n{params}\n"
        ))
    };
    let items = [
        item("/r/a/x.txt"),
        item("/r/b/y.txt"),
        item("/r/a/z.txt"),
        item("/r/b/w.txt"),
    ];
    let table = [
        ("scope = \"list\"", ["x1.txt", "y2.txt", "z3.txt", "w4.txt"]),
        (
            "scope = \"folder\"",
            ["x1.txt", "y1.txt", "z2.txt", "w2.txt"],
        ),
        (
            "start = 0\nstep = 5\npadding = 3\nscope = \"list\"",
            ["x000.txt", "y005.txt", "z010.txt", "w015.txt"],
        ),
        (
            "start = 1\nstep = -1\npadding = 2\nscope = \"list\"",
            ["x01.txt", "y00.txt", "z-01.txt", "w-02.txt"],
        ),
    ];
    for (params, expected) in table {
        assert_eq!(
            names(&compose(&serial(params), &items, &NoMetadata)),
            expected,
            "{params}"
        );
    }
    // A filtered-out row is not passed, so it takes no number.
    let shown = [&items[0], &items[2]];
    assert_eq!(
        names(&Composer::new(&serial("scope = \"list\"")).compose(&shown, &NoMetadata, &context())),
        ["x1.txt", "z2.txt"]
    );
}

fn field_part(kind: &str, params: &str) -> namechanger_core::RuleList {
    rules(&format!(
        "[[part]]\nkind = \"{kind}\"\n{params}\nfallback = \"none\"\n\n[[part]]\nkind = \"original\"\nenabled = false\n"
    ))
}

#[test]
fn metadata_parts_format_their_fields() {
    let path = "/r/IMG_4821.JPG";
    let meta = Double::default().with(
        path,
        [
            (
                Field::Exif(ExifField::Taken),
                Value::Timestamp(at("2024-09-01T12:03:00Z")),
            ),
            (Field::Exif(ExifField::CameraModel), text("Canon EOS R6")),
            (Field::Exif(ExifField::Iso), Value::Number(400.0)),
            (Field::Exif(ExifField::Aperture), Value::Number(2.8)),
            (Field::Exif(ExifField::Shutter), Value::Number(0.004)),
            (Field::Exif(ExifField::FocalLength), Value::Number(35.0)),
            (Field::Exif(ExifField::Width), Value::Number(64.0)),
            (Field::Audio(AudioField::Track), Value::Number(7.0)),
            (Field::Audio(AudioField::Disc), Value::Number(1.0)),
            (Field::Audio(AudioField::Year), Value::Number(1994.0)),
            (Field::Audio(AudioField::Album), text("R\u{e9}")),
            (Field::Pdf(PdfField::Title), text("Holiday Report")),
            (
                Field::Pdf(PdfField::Created),
                Value::Timestamp(at("2024-01-09T08:30:00Z")),
            ),
            (Field::Pdf(PdfField::Pages), Value::Number(3.0)),
            (Field::File(FileField::Kind), text("JPEG image")),
            (Field::Hash(HashAlgorithm::Sha256), text("AbCdEf0123")),
        ],
    );
    let table = [
        ("exif", "field = \"taken\"", "2024-09-01"),
        (
            "exif",
            "field = \"taken\"\nformat = \"YYYYMMDD-HHmmss\"",
            "20240901-140300",
        ),
        ("exif", "field = \"camera_model\"", "Canon EOS R6"),
        ("exif", "field = \"iso\"", "400"),
        ("exif", "field = \"aperture\"", "f2.8"),
        ("exif", "field = \"shutter\"", "1-250"),
        ("exif", "field = \"focal_length\"", "35mm"),
        ("exif", "field = \"width\"", "64"),
        ("exif", "field = \"lens_model\"", "none"),
        ("audio", "field = \"track\"\npadding = 2", "07"),
        ("audio", "field = \"disc\"", "1"),
        ("audio", "field = \"year\"", "1994"),
        ("audio", "field = \"album\"", "R\u{e9}"),
        ("pdf", "field = \"title\"", "Holiday Report"),
        (
            "pdf",
            "field = \"created\"\nformat = \"DD.MM.YYYY\"",
            "09.01.2024",
        ),
        ("pdf", "field = \"pages\"", "3"),
        ("file", "field = \"size\"", "1.2 MB"),
        ("file", "field = \"size\"\nsize_unit = \"KB\"", "1234.6 KB"),
        ("file", "field = \"kind\"", "JPEG image"),
        (
            "file",
            "field = \"modified\"\nformat = \"YYYY-MM-DD\"",
            "2024-03-05",
        ),
        ("file", "field = \"created\"", "none"),
        (
            "hash",
            "algorithm = \"sha256\"\ncase = \"lower\"",
            "abcdef0123",
        ),
        (
            "hash",
            "algorithm = \"sha256\"\nlength = 4\ncase = \"upper\"",
            "ABCD",
        ),
        ("hash", "algorithm = \"md5\"\ncase = \"lower\"", "none"),
    ];
    for (kind, params, expected) in table {
        let rows = compose(&field_part(kind, params), &[item(path)], &meta);
        assert_eq!(rows[0].name(), format!("{expected}.JPG"), "{kind} {params}");
        assert_eq!(
            rows[0].status() == Status::Warning,
            expected == "none",
            "{kind} {params}"
        );
    }
}

#[test]
fn folders_take_the_size_and_hash_fallback() {
    let folder = item_of("/r/Photos", ItemKind::Folder);
    for (kind, params, field) in [
        ("file", "field = \"size\"", Field::File(FileField::Size)),
        (
            "hash",
            "algorithm = \"crc32\"\ncase = \"lower\"",
            Field::Hash(HashAlgorithm::Crc32),
        ),
    ] {
        let rows = compose(
            &field_part(kind, params),
            std::slice::from_ref(&folder),
            &Double::default(),
        );
        assert_eq!(rows[0].name(), "none");
        assert_eq!(rows[0].warnings(), [Warning::MissingField(field)]);
    }
}

#[test]
fn unreadable_metadata_warns_once() {
    let list = rules(
        "[[part]]\nkind = \"exif\"\nfield = \"iso\"\n\n[[part]]\nkind = \"exif\"\nfield = \"aperture\"\n",
    );
    let source = Double {
        unreadable: vec!["/r/a.jpg".into()],
        ..Double::default()
    };
    let rows = compose(&list, &[item("/r/a.jpg")], &source);
    assert_eq!(rows[0].name(), "a.jpg");
    assert_eq!(
        rows[0].warnings(),
        [Warning::Unreadable(namechanger_core::MetadataError(
            "permission denied".into()
        ))]
    );
}

#[test]
fn only_required_fields_are_fetched() {
    let list = rules(
        r#"
[[part]]
kind = "date"
source = "exif.taken"
format = "YYYY"

[[part]]
kind = "audio"
field = "title"

[[part]]
kind = "file"
field = "size"

[[part]]
kind = "date"
source = "modified"
format = "YYYY"

[[part]]
kind = "hash"
algorithm = "crc32"
case = "lower"

[[part]]
kind = "pdf"
field = "pages"
enabled = false
"#,
    );
    let expected = vec![
        Field::Exif(ExifField::Taken),
        Field::Audio(AudioField::Title),
        Field::Hash(HashAlgorithm::Crc32),
    ];
    assert_eq!(required_fields(&list), expected);
    let source = Double::default();
    compose(&list, &[item("/r/a"), item("/r/b")], &source);
    assert_eq!(
        *source.fetches.lock().expect("lock"),
        [expected.clone(), expected]
    );

    let name_only = rules("[[part]]\nkind = \"original\"\n");
    assert!(required_fields(&name_only).is_empty());
    compose(&name_only, &[item("/r/a")], &source);
    assert_eq!(source.fetches.lock().expect("lock").len(), 2);
}

#[test]
fn smart_extract_part() {
    let smart = |params: &str| field_part("smart_extract", params);
    let table = [
        (
            "pattern = \"counter\"\noccurrence = \"first\"",
            "/r/IMG_1234.JPG",
            "1234.JPG",
        ),
        (
            "pattern = \"year\"\noccurrence = \"last\"",
            "/r/1997 to 2001 Live.mp3",
            "2001.mp3",
        ),
        (
            "pattern = \"resolution\"\noccurrence = \"first\"",
            "/r/Movie.2160p.mkv",
            "2160p.mkv",
        ),
        (
            "pattern = \"date\"\noccurrence = \"first\"",
            "/r/Scan 9 Okt 2024.pdf",
            "9 Okt 2024.pdf",
        ),
        (
            "pattern = \"custom\"\nregex = '\\p{L}+(\\d)'\noccurrence = \"first\"",
            "/r/Caf\u{e9}7 x.txt",
            "7.txt",
        ),
        (
            "pattern = \"episode\"\noccurrence = \"first\"",
            "/r/No episode.mkv",
            "none.mkv",
        ),
    ];
    for (params, path, expected) in table {
        let rows = compose(&smart(params), &[item(path)], &NoMetadata);
        assert_eq!(rows[0].name(), expected, "{params}");
    }
    let rows = compose(
        &smart("pattern = \"episode\"\noccurrence = \"first\""),
        &[item("/r/x.mkv")],
        &NoMetadata,
    );
    assert_eq!(rows[0].warnings(), [Warning::NoMatch]);
}

#[test]
fn path_component_part() {
    let path = |params: &str| field_part("path_component", params);
    let deep = item("/r/Photos/Italy 2024/IMG_1.JPG");
    let top = item("/r/IMG_2.JPG");
    let table = [
        ("level = 1", &deep, "Italy 2024.JPG"),
        ("level = 2", &deep, "Photos.JPG"),
        ("level = 3", &deep, "r.JPG"),
        ("level = 9", &deep, "none.JPG"),
        ("relative = true", &deep, "Photos - Italy 2024.JPG"),
        (
            "relative = true\nseparator = \"_\"",
            &deep,
            "Photos_Italy 2024.JPG",
        ),
        ("relative = true", &top, "none.JPG"),
    ];
    for (params, item, expected) in table {
        let rows = compose(&path(params), std::slice::from_ref(item), &NoMetadata);
        assert_eq!(rows[0].name(), expected, "{params}");
    }
    let rows = compose(&path("level = 9"), &[deep], &NoMetadata);
    assert_eq!(rows[0].warnings(), [Warning::NoFolder]);
}

#[test]
fn extension_part_modes_and_double_extensions() {
    let ext = |params: &str, change: &str| {
        rules(&format!(
            "[[part]]\nkind = \"original\"\n\n[[part]]\nkind = \"extension\"\n{params}\n{change}"
        ))
    };
    let upper = "\n[[part.change]]\nkind = \"transform\"\ncase = \"upper\"\n";
    let table = [
        (ext("mode = \"keep\"", ""), "/r/a.b.txt", "a.b.txt"),
        (
            ext("mode = \"keep\"", upper),
            "/r/caf\u{e9}.t\u{e9}xt",
            "caf\u{e9}.T\u{c9}XT",
        ),
        (
            ext("mode = \"keep\"", upper),
            "/r/archive.tar.gz",
            "archive.TAR.GZ",
        ),
        (
            ext("mode = \"set\"\ntext = \"jpeg\"", ""),
            "/r/IMG.JPG",
            "IMG.jpeg",
        ),
        (ext("mode = \"remove\"", ""), "/r/IMG.JPG", "IMG"),
        (ext("mode = \"keep\"", upper), "/r/.zshrc", ".zshrc"),
        (
            ext("mode = \"keep\"", ""),
            "/r/trailing dot.",
            "trailing dot.",
        ),
        (
            ext("mode = \"remove\"\nenabled = false", upper),
            "/r/IMG.jpg",
            "IMG.jpg",
        ),
    ];
    for (list, path, expected) in table {
        assert_eq!(
            names(&compose(&list, &[item(path)], &NoMetadata)),
            [expected],
            "{path}"
        );
    }
    let package = item_of("/r/Holiday.photoslibrary", ItemKind::Package);
    let folder = item_of("/r/plain folder.app.backup", ItemKind::Folder);
    let list = ext("mode = \"keep\"", upper);
    assert_eq!(
        names(&compose(&list, &[package, folder], &NoMetadata)),
        ["Holiday.PHOTOSLIBRARY", "plain folder.app.backup"]
    );
}

#[test]
fn whole_name_sees_the_composed_stem_not_the_extension() {
    let list = rules(
        "[[part]]\nkind = \"original\"\n\n[[part]]\nkind = \"text\"\ntext = \" final\"\n\n[[whole]]\nkind = \"transform\"\ncase = \"capitalize\"\n",
    );
    assert_eq!(
        names(&compose(&list, &[item("/r/my report.TXT")], &NoMetadata)),
        ["My Report Final.TXT"]
    );
}

#[test]
fn invalid_rules_block_every_row() {
    let list = rules(
        r#"
[[part]]
kind = "original"

[[part.change]]
kind = "regex"
pattern = "(unclosed"
replace = ""

[[part.change]]
kind = "insert"
text = "x"
at = "index"

[[part.change]]
kind = "regex"
pattern = "("
replace = ""
enabled = false

[[whole]]
kind = "make_unique"

[[whole]]
kind = "move"
select = "range"
to = "start"
"#,
    );
    let composer = Composer::new(&list);
    let errors: Vec<_> = composer
        .errors()
        .iter()
        .map(|e| (e.at, e.kind.clone()))
        .collect();
    assert_eq!(errors.len(), 3);
    assert!(
        matches!(&errors[0], (RuleAt::PartChange { part: 0, change: 0 }, RuleErrorKind::InvalidRegex(m)) if m.contains("unclosed"))
    );
    assert_eq!(
        errors[1],
        (
            RuleAt::PartChange { part: 0, change: 1 },
            RuleErrorKind::Missing("index")
        )
    );
    assert_eq!(
        errors[2],
        (RuleAt::Whole(1), RuleErrorKind::Missing("length"))
    );
    assert!(composer.makes_unique());
    let rows = composer.compose(&[item("/r/a.txt")], &NoMetadata, &context());
    assert_eq!(rows[0].name(), "a.txt");
    assert_eq!(rows[0].conflicts(), [Conflict::InvalidRules]);

    let empty = rules("[[part]]\nkind = \"original\"\nenabled = false\n");
    assert_eq!(
        Composer::new(&empty).errors()[0].kind,
        RuleErrorKind::EmptyStem
    );
    let nested =
        rules("[[part]]\nkind = \"original\"\n\n[[part.change]]\nkind = \"make_unique\"\n");
    assert_eq!(
        Composer::new(&nested).errors()[0].kind,
        RuleErrorKind::MakeUniqueInPart
    );
}

#[test]
fn new_names_are_validated_per_platform() {
    let list = rules(
        "[[part]]\nkind = \"original\"\n\n[[part.change]]\nkind = \"find_replace\"\nfind = \"-\"\nreplace = \":\"\noccurrence = \"all\"\n",
    );
    let items = [item("/r/a-b.txt"), item("/r/plain.txt")];
    let composer = Composer::new(&list);
    let mut context = context();
    let rows = composer.compose(&items, &NoMetadata, &context);
    assert_eq!(
        rows[0].conflicts(),
        [Conflict::InvalidName(NameError::Colon)]
    );
    assert_eq!(rows[1].status(), Status::Unchanged);
    context.platform = Platform::Linux;
    let rows = composer.compose(&items, &NoMetadata, &context);
    assert_eq!(
        (rows[0].name(), rows[0].status()),
        ("a:b.txt", Status::Renamed)
    );

    let hide = rules("[[part]]\nkind = \"text\"\ntext = \".\"\n\n[[part]]\nkind = \"original\"\n");
    let rows = compose(&hide, &[item("/r/env")], &NoMetadata);
    assert_eq!(
        (rows[0].name(), rows[0].warnings()),
        (".env", &[Warning::Hidden][..])
    );
}

#[test]
fn status_and_changed_ranges() {
    let list = rules(
        "[[part]]\nkind = \"original\"\n\n[[part.change]]\nkind = \"remove_characters\"\naccents = true\n",
    );
    let rows = compose(
        &list,
        &[item("/r/Cafe\u{301} Bar.txt"), item("/r/Plain.txt")],
        &NoMetadata,
    );
    assert_eq!(rows[0].name(), "Cafe Bar.txt");
    assert_eq!(rows[0].stem(), "Cafe Bar");
    assert_eq!((rows[0].changed_old(), rows[0].changed_new()), (3..6, 3..4));
    assert_eq!(rows[0].status(), Status::Renamed);
    assert_eq!(rows[1].status(), Status::Unchanged);
    assert!(!rows[1].is_renamed());
}
