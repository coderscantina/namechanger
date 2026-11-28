//! Runs the built binary against generated fixture trees. Every run gets its own data dir, so
//! no test touches the real presets or history.

use std::collections::BTreeMap;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use namechanger_core::{Composer, Context, NoMetadata, Preset, build_plan};
use namechanger_fs::{ApplyOptions, ImportOptions, Journal, NamingSettings, folder, import};
use namechanger_meta::CancelToken;
use tempfile::TempDir;
use xtask::fixtures::{Set, generate};

const PHOTO: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/photo-by-date.toml"
);
const SPACES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/spaces.toml");
const PREFIX: &str = r#"schema = 1
name = "Prefix"

[[part]]
kind = "text"
text = "x-"

[[part]]
kind = "original"

[[part]]
kind = "extension"
mode = "keep"
"#;

struct Sandbox {
    /// The generated correctness set.
    tree: PathBuf,
    data: PathBuf,
    _dir: TempDir,
}

impl Sandbox {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        generate(Set::Correctness, dir.path()).unwrap();
        let data = dir.path().join("data");
        Self {
            tree: dir.path().join("correctness"),
            data,
            _dir: dir,
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_namechanger"))
            .args(args)
            .env("NAMECHANGER_DATA_DIR", &self.data)
            .env("TZ", "UTC")
            .env_remove("NO_COLOR")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn dir(&self, name: &str) -> String {
        self.tree.join(name).to_str().unwrap().to_owned()
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

/// Every path under `root` with its contents, to compare a tree before and after.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(path: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                out.insert(path.clone(), Vec::new());
                walk(&path, out);
            } else if meta.is_file() {
                out.insert(path.clone(), fs::read(&path).unwrap());
            } else {
                out.insert(path, Vec::new());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, &mut out);
    out
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// An apply the way the app does it: the library calls, a journal in the shared data dir.
fn app_apply(data: &Path, preset: &str, folder_path: &Path, options: &ApplyOptions) {
    let mut items = Vec::new();
    import(
        &[folder_path],
        ImportOptions::default(),
        &mut HashSet::new(),
        &CancelToken::new(),
        |batch| items.extend(batch),
    )
    .unwrap();
    items.sort_by(|a, b| a.path.cmp(&b.path));
    let preset = Preset::from_toml(preset).unwrap();
    let folders = [(folder_path.to_owned(), folder(folder_path).unwrap())].into();
    let context = Context::new(jiff::Timestamp::now(), jiff::tz::TimeZone::UTC);
    let rows = Composer::new(&preset.rules).preview(&items, &NoMetadata, &folders, &context);
    let journal = Journal::open(data).unwrap();
    let id = journal.new_id();
    let plan = build_plan(&items, &rows, &folders, &id).unwrap();
    // A crash hook ends the apply with an error on purpose.
    let _ = journal.apply(&id, &items, &plan, &preset.to_toml(), options);
}

#[test]
fn preset_file_renames_the_fixture_like_the_contract_example() {
    let sandbox = Sandbox::new();
    let media = sandbox.dir("media");

    let dry = sandbox.run(&["rename", "--preset", PHOTO, "--name", "IMG_", &media]);
    assert_eq!(dry.status.code(), Some(0), "{}", stderr(&dry));
    assert!(stdout(&dry).contains("IMG_4821.JPG -> 2024-09-01 001.jpg"));

    let applied = sandbox.run(&[
        "rename", "--preset", PHOTO, "--name", "IMG_", "--apply", &media,
    ]);
    assert_eq!(applied.status.code(), Some(0), "{}", stderr(&applied));
    let after = names(&sandbox.tree.join("media"));
    assert!(after.contains(&"2024-09-01 001.jpg".to_owned()));
    assert!(!after.contains(&"IMG_4821.JPG".to_owned()));
}

#[test]
fn without_apply_nothing_on_disk_changes() {
    let sandbox = Sandbox::new();
    let before = snapshot(&sandbox.tree);
    let tree = sandbox.tree.to_str().unwrap();
    for preset in [PHOTO, SPACES] {
        sandbox.run(&[
            "rename",
            "-p",
            preset,
            "--recursive",
            "--include-folders",
            tree,
        ]);
    }
    assert_eq!(snapshot(&sandbox.tree), before);
    assert!(!sandbox.data.join("journal").exists());
}

#[test]
fn undo_restores_names_after_a_cli_apply_and_an_app_apply() {
    let sandbox = Sandbox::new();
    let before = snapshot(&sandbox.tree);
    let media = sandbox.dir("media");

    let applied = sandbox.run(&["rename", "-p", PHOTO, "--name", "IMG_", "--apply", &media]);
    assert_eq!(applied.status.code(), Some(0), "{}", stderr(&applied));
    assert_ne!(snapshot(&sandbox.tree), before);
    let history = sandbox.run(&["history"]);
    assert!(stdout(&history).contains("apply") && stdout(&history).contains("can undo"));
    let undo = sandbox.run(&["undo"]);
    assert_eq!(undo.status.code(), Some(0), "{}", stderr(&undo));
    assert_eq!(snapshot(&sandbox.tree), before);
    let redo = sandbox.run(&["redo"]);
    assert_eq!(redo.status.code(), Some(0), "{}", stderr(&redo));
    assert_ne!(snapshot(&sandbox.tree), before);
    assert_eq!(sandbox.run(&["undo"]).status.code(), Some(0));

    app_apply(
        &sandbox.data,
        PREFIX,
        &sandbox.tree.join("swap"),
        &ApplyOptions::default(),
    );
    assert_eq!(names(&sandbox.tree.join("swap")), ["x-a.txt", "x-b.txt"]);
    assert_eq!(sandbox.run(&["undo"]).status.code(), Some(0));
    assert_eq!(snapshot(&sandbox.tree), before);
}

#[test]
fn conflicts_exit_1_and_list_every_conflicting_row() {
    let sandbox = Sandbox::new();
    let before = snapshot(&sandbox.tree);
    let collision = sandbox.dir("collision");

    let dry = sandbox.run(&["rename", "-p", SPACES, &collision]);
    assert_eq!(dry.status.code(), Some(1));
    let text = stdout(&dry);
    let conflicts: Vec<&str> = text.lines().filter(|l| l.starts_with("conflict")).collect();
    assert_eq!(conflicts.len(), 2, "{text}");
    assert!(
        conflicts
            .iter()
            .any(|l| l.contains("report-1.txt -> report 1.txt"))
    );
    assert!(
        conflicts
            .iter()
            .any(|l| l.contains("report_1.txt -> report 1.txt"))
    );
    assert!(text.contains("another file gets the same new name"));
    assert!(text.contains("an entry with that name stays in the folder"));

    let apply = sandbox.run(&["rename", "-p", SPACES, "--apply", &collision]);
    assert_eq!(apply.status.code(), Some(1));
    assert!(stderr(&apply).contains("in conflict"));
    assert_eq!(snapshot(&sandbox.tree), before);
}

#[test]
fn json_prints_one_line_per_row_then_a_summary() {
    let sandbox = Sandbox::new();
    let collision = sandbox.dir("collision");
    let output = sandbox.run(&["rename", "-p", SPACES, "--json", &collision]);
    assert_eq!(output.status.code(), Some(1));
    let lines: Vec<serde_json::Value> = stdout(&output)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 4);
    let statuses: Vec<&str> = lines[..3]
        .iter()
        .map(|l| l["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses.iter().filter(|s| **s == "conflict").count(), 2);
    assert!(
        lines[..3]
            .iter()
            .any(|l| l["conflicts"].as_array().unwrap().len() == 2)
    );
    let summary = &lines[3]["summary"];
    assert_eq!(summary["files"], 3);
    assert_eq!(summary["conflicts"], 2);
    assert_eq!(summary["applied"], false);
}

#[test]
fn an_interrupted_apply_needs_a_recover_choice() {
    let sandbox = Sandbox::new();
    let before = snapshot(&sandbox.tree);
    let swap = sandbox.tree.join("swap");
    let crash = ApplyOptions {
        crash_after: Some(1),
        ..ApplyOptions::default()
    };
    app_apply(&sandbox.data, PREFIX, &swap, &crash);
    assert_ne!(snapshot(&sandbox.tree), before);

    let refused = sandbox.run(&["undo"]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(stderr(&refused).contains("--recover"));
    assert!(
        stderr(&refused).contains("was interrupted after 1 of 2 items"),
        "{}",
        stderr(&refused)
    );

    let recovered = sandbox.run(&["undo", "--recover", "rollback"]);
    assert_eq!(recovered.status.code(), Some(1), "nothing left to undo");
    assert!(stderr(&recovered).contains("Rolled back"));
    assert_eq!(snapshot(&sandbox.tree), before);
}

#[test]
fn presets_import_list_show_export() {
    let sandbox = Sandbox::new();
    assert!(sandbox.run(&["presets", "import", PHOTO]).status.success());
    assert!(stdout(&sandbox.run(&["presets", "list"])).contains("Photo by date"));
    let show = stdout(&sandbox.run(&["presets", "show", "photo by date"]));
    assert_eq!(show, fs::read_to_string(PHOTO).unwrap());
    let exported = sandbox.data.join("out.toml");
    let export = sandbox.run(&[
        "presets",
        "export",
        "Photo by date",
        exported.to_str().unwrap(),
    ]);
    assert!(export.status.success());
    assert_eq!(fs::read_to_string(&exported).unwrap(), show);
    let again = sandbox.run(&["presets", "import", PHOTO]);
    assert_eq!(again.status.code(), Some(1));

    let by_name = sandbox.run(&[
        "rename",
        "-p",
        "Photo by date",
        "--name",
        "IMG_",
        &sandbox.dir("media"),
    ]);
    assert_eq!(by_name.status.code(), Some(0), "{}", stderr(&by_name));
}

#[test]
fn the_double_extensions_of_the_app_settings_apply() {
    let sandbox = Sandbox::new();
    let folder_path = sandbox.data.with_file_name("extensions");
    fs::create_dir_all(&folder_path).unwrap();
    fs::write(folder_path.join("Show.nfo.txt"), "x").unwrap();
    let preset = sandbox.data.with_file_name("upper.toml");
    fs::write(
        &preset,
        "schema = 1\n\n[[part]]\nkind = \"original\"\n\n[[part]]\nkind = \"extension\"\nmode = \"keep\"\n\n[[part.change]]\nkind = \"transform\"\ncase = \"upper\"\n",
    )
    .unwrap();
    let rename = || {
        let output = sandbox.run(&[
            "rename",
            "-p",
            preset.to_str().unwrap(),
            folder_path.to_str().unwrap(),
        ]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        stdout(&output)
    };
    assert!(rename().contains("-> Show.nfo.TXT"));

    // The file the app writes: its own keys next to the shared list.
    fs::create_dir_all(&sandbox.data).unwrap();
    fs::write(
        sandbox.data.join("settings.toml"),
        "theme = \"dark\"\naccent = \"lime\"\ndouble_extensions = [\"nfo.txt\"]\n\n[import]\nhidden = true\n",
    )
    .unwrap();
    let file = folder_path.join("Show.nfo.txt");
    let items = vec![item(&file)];
    let folders = [(folder_path.clone(), folder(&folder_path).unwrap())].into();
    let mut context = Context::new(jiff::Timestamp::now(), jiff::tz::TimeZone::UTC);
    context.extensions.double = NamingSettings::load(&sandbox.data)
        .unwrap()
        .double_extensions;
    let rules = Preset::from_toml(&fs::read_to_string(&preset).unwrap())
        .unwrap()
        .rules;
    let app = Composer::new(&rules).preview(&items, &NoMetadata, &folders, &context);
    assert_eq!(app[0].name(), "Show.NFO.TXT");
    assert!(rename().contains("-> Show.NFO.TXT"));
}

/// One file as the import reads it.
fn item(path: &Path) -> namechanger_core::Item {
    let mut items = Vec::new();
    import(
        &[path],
        ImportOptions::default(),
        &mut HashSet::new(),
        &CancelToken::new(),
        |batch| items.extend(batch),
    )
    .unwrap();
    items.remove(0)
}

#[test]
fn usage_errors_exit_2_and_plain_output_has_no_escapes() {
    let sandbox = Sandbox::new();
    assert_eq!(sandbox.run(&["rename"]).status.code(), Some(2));
    assert_eq!(
        sandbox
            .run(&["rename", "-p", PHOTO, "--min-size", "lots", "."])
            .status
            .code(),
        Some(2)
    );
    let output = sandbox.run(&[
        "rename",
        "-p",
        PHOTO,
        "--name",
        "IMG_",
        &sandbox.dir("media"),
    ]);
    assert!(!stdout(&output).contains('\x1b'));
}

#[test]
fn scan_dates_reports_formats_and_ambiguity() {
    let sandbox = Sandbox::new();
    let output = sandbox.run(&["scan-dates", &sandbox.dir("dates/ambiguous")]);
    assert_eq!(output.status.code(), Some(0));
    assert!(
        stdout(&output).contains("ambiguous: DD.MM.YYYY or MM.DD.YYYY, 2 files"),
        "{}",
        stdout(&output)
    );
}
