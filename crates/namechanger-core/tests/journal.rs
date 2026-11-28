use namechanger_core::journal::{Header, JournalLine, Step, VERSION};
use namechanger_core::{Platform, Preset};

fn round_trip(line: &JournalLine, json: &str) {
    assert_eq!(line.to_json().expect("serializes"), json);
    assert_eq!(&JournalLine::parse(json).expect("parses"), line);
}

#[test]
fn header_round_trips() {
    let preset = Preset::default().to_toml();
    let header = Header {
        v: VERSION,
        id: "20240901T120300Z-0001".into(),
        created: "2024-09-01T12:03:00Z".parse().expect("timestamp"),
        platform: Platform::Macos,
        preset: preset.clone(),
        items: 3,
        undoes: None,
    };
    let json = format!(
        r#"{{"v":1,"id":"20240901T120300Z-0001","created":"2024-09-01T12:03:00Z","platform":"macos","preset":{},"items":3}}"#,
        serde_json::to_string(&preset).expect("string")
    );
    round_trip(&JournalLine::Header(header.clone()), &json);

    let undo = Header {
        undoes: Some("20240901T120300Z-0001".into()),
        platform: Platform::Linux,
        ..header
    };
    let json = JournalLine::Header(undo.clone())
        .to_json()
        .expect("serializes");
    assert!(
        json.contains(r#""platform":"linux""#)
            && json.ends_with(r#""undoes":"20240901T120300Z-0001"}"#),
        "{json}"
    );
    assert_eq!(
        JournalLine::parse(&json).expect("parses"),
        JournalLine::Header(undo)
    );
}

#[test]
fn plan_done_and_footers_round_trip() {
    let step = Step {
        step: 2,
        from: "/tmp/a/IMG_1.JPG".into(),
        to: "/tmp/a/2024-09-01 001.jpg".into(),
        dev: 16777230,
        ino: 42,
    };
    round_trip(
        &JournalLine::Plan(step),
        r#"{"step":2,"from":"/tmp/a/IMG_1.JPG","to":"/tmp/a/2024-09-01 001.jpg","dev":16777230,"ino":42}"#,
    );
    round_trip(&JournalLine::Done(2), r#"{"done":2}"#);
    round_trip(&JournalLine::Complete, r#"{"complete":true}"#);
    round_trip(
        &JournalLine::Stopped {
            step: 3,
            error: "target appeared".into(),
        },
        r#"{"stopped":3,"error":"target appeared"}"#,
    );
}

#[test]
fn malformed_lines_are_errors() {
    for line in [
        r#"{"complete":false}"#,
        r#"{"step":1}"#,
        r#"{"nothing":1}"#,
        "not json",
        "",
    ] {
        assert!(JournalLine::parse(line).is_err(), "{line}");
    }
}
