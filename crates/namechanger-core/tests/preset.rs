use namechanger_core::preset::SCHEMA;
use namechanger_core::rules::{ExtensionPart, TextPart};
use namechanger_core::{Part, PartKind, Preset, PresetError};

const SCHEMA_1: &str = include_str!("../../../fixtures/presets/schema-1.toml");

fn line_of_error(source: &str) -> usize {
    match Preset::from_toml(source) {
        Err(PresetError::Invalid { line, .. }) => line,
        other => panic!("expected a line-numbered error, got {other:?}"),
    }
}

/// The line number of the first line containing `needle`.
fn line_containing(source: &str, needle: &str) -> usize {
    source
        .lines()
        .position(|line| line.contains(needle))
        .expect("needle in source")
        + 1
}

#[test]
fn schema_1_fixture_round_trips_byte_identical() {
    let preset = Preset::from_toml(SCHEMA_1).expect("fixture loads");
    assert_eq!(preset.to_toml(), SCHEMA_1);
}

#[test]
fn schema_1_fixture_covers_every_kind() {
    let kinds = |header: &str| -> Vec<String> {
        let mut kinds = Vec::new();
        let mut in_header = false;
        for line in SCHEMA_1.lines() {
            if line.starts_with("[[") {
                in_header = line == header;
            } else if in_header && let Some(kind) = line.strip_prefix("kind = ") {
                kinds.push(kind.trim_matches('"').to_owned());
            }
        }
        kinds.sort();
        kinds.dedup();
        kinds
    };
    let parts = [
        "audio",
        "date",
        "exif",
        "extension",
        "file",
        "hash",
        "original",
        "path_component",
        "pdf",
        "serializer",
        "smart_extract",
        "text",
    ];
    let changes = [
        "date",
        "find_replace",
        "insert",
        "move",
        "regex",
        "remove_characters",
        "transform",
        "truncate",
    ];
    assert_eq!(kinds("[[part]]"), parts);
    assert_eq!(kinds("[[part.change]]"), changes);
    assert!(kinds("[[whole]]").contains(&"make_unique".to_owned()));
}

#[test]
fn unknown_key_reports_its_line() {
    let typo = SCHEMA_1.replace("padding = 2", "paddin = 2");
    assert_eq!(line_of_error(&typo), line_containing(&typo, "paddin = 2"));

    let nested = SCHEMA_1.replace("keep = \"last\"", "kep = \"last\"");
    assert_eq!(line_of_error(&nested), line_containing(&nested, "kep = "));

    let top = SCHEMA_1.replace("name = \"Every kind\"", "nmae = \"Every kind\"");
    assert_eq!(line_of_error(&top), 2);

    let original = SCHEMA_1.replace(
        "kind = \"original\"\n",
        "kind = \"original\"\ntext = \"x\"\n",
    );
    assert_eq!(
        line_of_error(&original),
        line_containing(&original, "text = \"x\"")
    );
}

#[test]
fn unknown_kind_and_bad_values_report_their_line() {
    let kind = SCHEMA_1.replace("kind = \"truncate\"", "kind = \"truncat\"");
    assert_eq!(line_of_error(&kind), line_containing(&kind, "truncat\""));

    let value = SCHEMA_1.replace("scope = \"folder\"", "scope = \"everywhere\"");
    assert_eq!(line_of_error(&value), line_containing(&value, "everywhere"));

    let missing = SCHEMA_1.replace("case = \"capitalize\"\n", "");
    let line = line_of_error(&missing);
    assert!(
        missing
            .lines()
            .nth(line - 1)
            .is_some_and(|l| l.starts_with("[[part.change]]") || l.starts_with("kind")),
        "line {line}"
    );
}

#[test]
fn newer_schema_is_refused_naming_both_versions() {
    let newer = SCHEMA_1.replace("schema = 1", "schema = 7");
    let error = Preset::from_toml(&newer).expect_err("newer schema");
    assert_eq!(
        error,
        PresetError::NewerSchema {
            found: 7,
            supported: SCHEMA
        }
    );
    let message = error.to_string();
    assert!(
        message.contains('7') && message.contains(&SCHEMA.to_string()),
        "{message}"
    );
}

#[test]
fn missing_or_invalid_schema_is_an_error() {
    assert_eq!(line_of_error("name = \"x\"\n"), 1);
    assert_eq!(line_of_error("name = \"x\"\nschema = 0\n"), 2);
    assert_eq!(line_of_error("schema = \"1\"\n"), 1);
}

#[test]
fn missing_original_and_extension_are_added_at_their_positions() {
    let preset = Preset::from_toml("schema = 1\n\n[[part]]\nkind = \"text\"\ntext = \"a\"\n")
        .expect("loads");
    let kinds: Vec<_> = preset
        .rules
        .parts
        .into_iter()
        .map(|part| part.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            PartKind::Original,
            PartKind::Text(TextPart { text: "a".into() }),
            PartKind::Extension(ExtensionPart::keep())
        ]
    );
}

#[test]
fn extension_must_be_last_and_parts_unique() {
    let early = "schema = 1\n\n[[part]]\nkind = \"extension\"\nmode = \"keep\"\n\n[[part]]\nkind = \"original\"\n";
    assert_eq!(line_of_error(early), 3);
    let twice = "schema = 1\n\n[[part]]\nkind = \"original\"\n\n[[part]]\nkind = \"original\"\n";
    assert_eq!(line_of_error(twice), 6);
}

#[test]
fn default_rule_list_round_trips() {
    let preset = Preset::default();
    assert_eq!(
        preset.rules.parts,
        [
            Part::new(PartKind::Original),
            Part::new(PartKind::Extension(ExtensionPart::keep()))
        ]
    );
    assert_eq!(Preset::from_toml(&preset.to_toml()), Ok(preset));
}
