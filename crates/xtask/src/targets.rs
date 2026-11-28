//! `cargo xtask bench`: measures every target in the technical briefing and prints one row per
//! measure. `--out` writes them as JSON lines, `--compare` reads an earlier file and prints the
//! change, and `--fail-over <percent>` makes the run fail when a measure got that much worse.
//!
//! - Sizes: the DMG and the stripped app binary from `dist/` (run `scripts/bundle.sh` first).
//! - App: cold start to first frame, idle memory and memory with 10k files, from the release
//!   app launched with its own data dir, `NAMECHANGER_TIMING=1` and the control socket.
//! - Engine: the composition rows of [`crate::bench`], the 10k previews against the keystroke
//!   budget.
//! - Import of the 100k capacity set and apply of 10k renames, through `namechanger-fs`.
//!
//! Smaller is better for every measure. Run it on a release build.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use jiff::Timestamp;
use jiff::tz::TimeZone;
use namechanger_core::{Composer, Context, Folders, NoMetadata, Preset, build_plan};
use namechanger_fs::{ApplyOptions, ImportOptions, Journal, import};
use namechanger_meta::CancelToken;
use serde_json::{Value, json};

use crate::app_probe;
use crate::fixtures::{self, Set};

/// One measured value against its briefing target.
#[derive(Debug, Clone)]
pub struct Record {
    pub measure: String,
    pub value: f64,
    pub unit: &'static str,
    /// The briefing's limit in `unit`, when the measure has one.
    pub target: Option<f64>,
    /// How it was measured, in a few words.
    pub note: String,
}

impl Record {
    pub fn new(measure: impl Into<String>, value: f64, unit: &'static str) -> Self {
        Self {
            measure: measure.into(),
            value,
            unit,
            target: None,
            note: String::new(),
        }
    }

    pub fn target(mut self, target: f64) -> Self {
        self.target = Some(target);
        self
    }

    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }

    pub fn pass(&self) -> Option<bool> {
        self.target.map(|target| self.value <= target)
    }
}

/// What `cargo xtask bench` was asked for.
#[derive(Debug, Default)]
pub struct Options {
    pub out: Option<PathBuf>,
    pub compare: Option<PathBuf>,
    pub fail_over: Option<f64>,
    /// The app binary to launch; default the release build next to this binary.
    pub app: Option<PathBuf>,
}

type Result<T> = std::result::Result<T, String>;

/// Runs every group, prints the table and writes the JSON lines. `Ok(false)` means a measure
/// got worse than `--fail-over` allows.
pub fn run(options: &Options) -> Result<bool> {
    if cfg!(debug_assertions) {
        println!(
            "note: debug build, numbers are not representative. Use `cargo run --release -p xtask -- bench`."
        );
    }
    let workspace = workspace();
    let mut records = Vec::new();
    let mut group = |name: &str, measure: &dyn Fn() -> Result<Vec<Record>>| {
        eprintln!("bench: {name}");
        match measure() {
            Ok(mut measured) => records.append(&mut measured),
            Err(error) => eprintln!("bench: skipped {name}: {error}"),
        }
    };
    group("sizes", &|| sizes(&workspace));
    group("app", &|| {
        let app = options.app.clone().map_or_else(default_app, Ok)?;
        app_probe::measure(&app)
    });
    group("engine", &|| Ok(engine()));
    group("import", &import_100k);
    group("apply", &apply_10k);
    print(&records);

    let context = RunContext::now();
    if let Some(out) = &options.out {
        let lines: String = records
            .iter()
            .map(|record| context.json(record).to_string() + "\n")
            .collect();
        std::fs::write(out, lines).map_err(|error| format!("{}: {error}", out.display()))?;
        println!("wrote {} records to {}", records.len(), out.display());
    }
    let Some(baseline) = &options.compare else {
        return Ok(true);
    };
    let baseline = read_baseline(baseline)?;
    Ok(compare(&records, &baseline, options.fail_over))
}

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// The app from the same build as this binary: `cargo run --release -p xtask` sits next to the
/// release `namechanger-app` that `scripts/bundle.sh` builds.
fn default_app() -> Result<PathBuf> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let app = exe.with_file_name("namechanger-app");
    if app.is_file() {
        Ok(app)
    } else {
        Err(format!(
            "no {} (build it with `cargo build --release -p namechanger-app` or pass --app)",
            app.display()
        ))
    }
}

const MB: f64 = 1e6;

fn file_size(path: &Path) -> Result<f64> {
    std::fs::metadata(path)
        .map(|meta| meta.len() as f64 / MB)
        .map_err(|error| format!("{}: {error} (run scripts/bundle.sh first)", path.display()))
}

/// The DMG and the stripped app binary in `dist/`, as `scripts/bundle.sh` leaves them.
#[cfg(target_os = "macos")]
fn sizes(workspace: &Path) -> Result<Vec<Record>> {
    let dist = workspace.join("dist");
    let dmg = newest(&dist, |name| {
        name.starts_with("NameChanger-") && name.ends_with(".dmg")
    })
    .ok_or_else(|| {
        format!(
            "no NameChanger-*.dmg in {} (run scripts/bundle.sh)",
            dist.display()
        )
    })?;
    let binary = dist.join("NameChanger.app/Contents/MacOS/namechanger-app");
    let name = dmg
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    Ok(vec![
        Record::new("dmg_size", file_size(&dmg)?, "MB")
            .target(12.)
            .note(name.unwrap_or_default()),
        Record::new("binary_size", file_size(&binary)?, "MB")
            .target(25.)
            .note("namechanger-app in the bundle, stripped"),
    ])
}

/// The stripped release binary and, when `scripts/package-linux.sh` built it, the AppImage.
#[cfg(not(target_os = "macos"))]
fn sizes(workspace: &Path) -> Result<Vec<Record>> {
    let binary = default_app()?;
    let mut records = vec![
        Record::new("binary_size", file_size(&binary)?, "MB")
            .target(25.)
            .note("release namechanger-app, stripped"),
    ];
    if let Some(image) = newest(&workspace.join("dist"), |name| name.ends_with(".AppImage")) {
        records.push(Record::new("appimage_size", file_size(&image)?, "MB").note("no target"));
    }
    Ok(records)
}

/// The most recently modified file in `dir` whose name passes `keep`.
fn newest(dir: &Path, keep: impl Fn(&str) -> bool) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|entry| keep(&entry.file_name().to_string_lossy()))
        .filter_map(|entry| {
            let modified = entry.metadata().ok()?.modified().ok()?;
            Some((modified, entry.path()))
        })
        .max()
        .map(|(_, path)| path)
}

/// The composition rows; 10k previews against the 16 ms keystroke target, 10k compose of the
/// typical lists against milestone 03's 8 ms budget (the heavy list is there to show the cost).
fn engine() -> Vec<Record> {
    crate::bench::run()
        .into_iter()
        .map(|m| {
            let pass = if m.with_conflicts {
                "preview"
            } else {
                "compose"
            };
            let record = Record::new(
                format!("engine_{}_{}k_{pass}", m.list, m.rows / 1000),
                ms(m.median),
                "ms",
            )
            .note(format!(
                "median of {}, fastest {:.2} ms",
                m.runs,
                ms(m.fastest)
            ));
            match (m.rows, m.with_conflicts) {
                (10_000, true) => record.target(16.),
                (10_000, false) if m.list != "heavy" => {
                    record.target(crate::bench::TARGET_10K.as_secs_f64() * 1e3)
                }
                _ => record,
            }
        })
        .collect()
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1e3
}

pub(crate) fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(f64::NAN)
}

/// Recursive import of the capacity set, written first when it is missing. Median of 5.
fn import_100k() -> Result<Vec<Record>> {
    let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
    let parent = PathBuf::from(home).join(".cache/namechanger-fixtures");
    let root = parent.join(Set::Capacity.name());
    if !root.is_dir() {
        eprintln!("bench: writing the capacity set to {}", parent.display());
        fixtures::generate(Set::Capacity, &parent).map_err(|error| error.to_string())?;
    }
    let options = ImportOptions {
        subfolders: true,
        ..ImportOptions::default()
    };
    let mut totals = Vec::new();
    let mut firsts = Vec::new();
    let mut count = 0;
    for _ in 0..5 {
        let started = Instant::now();
        let mut first = None;
        count = 0;
        let report = import(
            std::slice::from_ref(&root),
            options,
            &mut HashSet::new(),
            &CancelToken::new(),
            |batch| {
                first.get_or_insert_with(|| started.elapsed());
                count += batch.len();
            },
        )
        .map_err(|_| "import was cancelled")?;
        totals.push(ms(started.elapsed()));
        firsts.push(first.map_or(f64::NAN, ms));
        if let Some(error) = report.errors.first() {
            return Err(format!("import error: {error:?}"));
        }
    }
    Ok(vec![
        Record::new("import_100k", median(totals) / 1e3, "s")
            .target(1.5)
            .note(format!(
                "{count} files, median of 5, first batch {:.1} ms, warm page cache",
                median(firsts)
            )),
    ])
}

/// The rename the apply bench makes: `-done` after every stem, one step per file.
const SUFFIX: &str = "schema = 1\n\n[[part]]\nkind = \"original\"\n\n  [[part.change]]\n  kind = \"insert\"\n  text = \"-done\"\n  at = \"end\"\n";

/// 10k renames in a temp dir on the local volume, through import, preview, plan and the
/// journal as the app does them. Only the apply is timed. Median of 3.
fn apply_10k() -> Result<Vec<Record>> {
    let rules = Preset::from_toml(SUFFIX)
        .map_err(|error| error.to_string())?
        .rules;
    let composer = Composer::new(&rules);
    let context = Context::new(Timestamp::now(), TimeZone::system());
    let mut times = Vec::new();
    for _ in 0..3 {
        let files = tempfile::tempdir().map_err(|error| error.to_string())?;
        let data = tempfile::tempdir().map_err(|error| error.to_string())?;
        for n in 0..10_000 {
            let name = format!("file-{n:06}.txt");
            std::fs::write(files.path().join(&name), &name).map_err(|error| error.to_string())?;
        }
        let mut items = Vec::new();
        import(
            &[files.path()],
            ImportOptions::default(),
            &mut HashSet::new(),
            &CancelToken::new(),
            |batch| items.extend(batch),
        )
        .map_err(|_| "import was cancelled")?;
        let mut folders = Folders::new();
        let folder = namechanger_fs::folder(files.path()).map_err(|error| error.to_string())?;
        folders.insert(files.path().to_path_buf(), folder);
        let rows = composer.preview(&items, &NoMetadata, &folders, &context);
        let journal = Journal::open(data.path()).map_err(|error| error.to_string())?;
        let id = journal.new_id();
        let plan = build_plan(&items, &rows, &folders, &id).map_err(|error| error.to_string())?;

        let started = Instant::now();
        let report = journal
            .apply(&id, &items, &plan, SUFFIX, &ApplyOptions::default())
            .map_err(|error| error.to_string())?;
        times.push(ms(started.elapsed()));
        if report.items != 10_000 {
            return Err(format!("applied {} of 10000", report.items));
        }
    }
    Ok(vec![
        Record::new("apply_10k", median(times) / 1e3, "s")
            .target(2.)
            .note("plain renames with the journal, temp dir on the local volume, median of 3"),
    ])
}

fn print(records: &[Record]) {
    println!(
        "{:<34} {:>10} {:<4} {:>8}  {:<6} note",
        "measure", "value", "unit", "target", "pass"
    );
    for record in records {
        let target = record.target.map_or_else(String::new, |t| format!("{t}"));
        let pass = match record.pass() {
            Some(true) => "ok",
            Some(false) => "MISSED",
            None => "",
        };
        println!(
            "{:<34} {:>10.2} {:<4} {target:>8}  {pass:<6} {}",
            record.measure, record.value, record.unit, record.note
        );
    }
}

/// Where and on what the numbers were taken, added to every JSON line.
struct RunContext {
    rev: String,
    machine: String,
    date: String,
}

impl RunContext {
    fn now() -> Self {
        let rev = output("git", &["rev-parse", "--short", "HEAD"]).unwrap_or_default();
        let dirty = output("git", &["status", "--porcelain", "--untracked-files=no"])
            .is_some_and(|status| !status.is_empty());
        Self {
            rev: if dirty { format!("{rev}-dirty") } else { rev },
            machine: machine(),
            date: Timestamp::now().to_string(),
        }
    }

    fn json(&self, record: &Record) -> Value {
        json!({
            "measure": record.measure,
            "value": (record.value * 1000.).round() / 1000.,
            "unit": record.unit,
            "target": record.target,
            "pass": record.pass(),
            "note": record.note,
            "rev": self.rev,
            "os": std::env::consts::OS,
            "machine": self.machine,
            "date": self.date,
        })
    }
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(program)
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

#[cfg(target_os = "macos")]
fn machine() -> String {
    let model = output("sysctl", &["-n", "hw.model"]).unwrap_or_default();
    let chip = output("sysctl", &["-n", "machdep.cpu.brand_string"]).unwrap_or_default();
    let memory = output("sysctl", &["-n", "hw.memsize"])
        .and_then(|bytes| bytes.parse::<u64>().ok())
        .map_or(0, |bytes| bytes >> 30);
    let os = output("sw_vers", &["-productVersion"]).unwrap_or_default();
    format!("{chip} {model} {memory} GB, macOS {os}")
}

#[cfg(not(target_os = "macos"))]
fn machine() -> String {
    let cpu = std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|info| {
            info.lines()
                .find(|line| line.starts_with("model name"))
                .and_then(|line| line.split(':').nth(1))
                .map(|name| name.trim().to_owned())
        })
        .unwrap_or_else(|| std::env::consts::ARCH.to_owned());
    let kernel = output("uname", &["-r"]).unwrap_or_default();
    format!("{cpu}, Linux {kernel}")
}

fn read_baseline(path: &Path) -> Result<HashMap<String, f64>> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut baseline = HashMap::new();
    for (number, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let value: Value = serde_json::from_str(line)
            .map_err(|error| format!("{}:{}: {error}", path.display(), number + 1))?;
        if let (Some(measure), Some(value)) = (value["measure"].as_str(), value["value"].as_f64()) {
            baseline.insert(measure.to_owned(), value);
        }
    }
    Ok(baseline)
}

/// Prints each measure against the baseline. False when one got worse by more than
/// `fail_over` percent.
fn compare(records: &[Record], baseline: &HashMap<String, f64>, fail_over: Option<f64>) -> bool {
    let mut report = String::new();
    let mut worse = Vec::new();
    let _ = writeln!(
        report,
        "\n{:<34} {:>10} {:>10} {:>8}",
        "measure", "baseline", "now", "change"
    );
    for record in records {
        let Some(&before) = baseline.get(&record.measure) else {
            continue;
        };
        let change = if before == 0. {
            0.
        } else {
            (record.value - before) / before * 100.
        };
        let _ = writeln!(
            report,
            "{:<34} {before:>10.2} {:>10.2} {change:>+7.1}%",
            record.measure, record.value
        );
        if fail_over.is_some_and(|limit| change > limit) {
            worse.push(record.measure.as_str());
        }
    }
    print!("{report}");
    if worse.is_empty() {
        return true;
    }
    println!(
        "worse than the baseline by more than {}%: {}",
        fail_over.unwrap_or_default(),
        worse.join(", ")
    );
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_fails_only_past_the_limit() {
        let records = [
            Record::new("a", 110., "ms"),
            Record::new("b", 50., "ms"),
            Record::new("new", 1., "ms"),
        ];
        let baseline: HashMap<String, f64> =
            [("a".to_owned(), 100.), ("b".to_owned(), 100.)].into();
        assert!(compare(&records, &baseline, Some(10.)));
        assert!(!compare(&records, &baseline, Some(5.)));
        assert!(compare(&records, &baseline, None));
    }

    #[test]
    fn json_lines_read_back_as_a_baseline() {
        let context = RunContext {
            rev: "abc".into(),
            machine: "m".into(),
            date: "d".into(),
        };
        let record = Record::new("dmg_size", 11.123_456, "MB").target(12.);
        let line = context.json(&record);
        assert_eq!(line["pass"], json!(true));
        let file = tempfile::NamedTempFile::new().expect("temp file");
        std::fs::write(file.path(), format!("{line}\n")).expect("write");
        let baseline = read_baseline(file.path()).expect("baseline");
        assert_eq!(baseline.get("dmg_size"), Some(&11.123));
    }
}
