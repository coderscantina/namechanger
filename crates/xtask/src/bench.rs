//! `cargo xtask bench`: composes 10k and 100k names in memory for name-only rule lists and
//! reports the median and fastest of several runs. The names follow the capacity fixture set,
//! so no files are needed.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use jiff::Timestamp;
use jiff::tz::TimeZone;
use namechanger_core::item::{FileId, Item, ItemKind, VolumeFacts};
use namechanger_core::{Composer, Context, Folder, Folders, NoMetadata, Preset, RuleList};

/// The preview budget for 10k name-only rows on the floor machine, half a 60 Hz frame.
pub const TARGET_10K: Duration = Duration::from_millis(8);

/// Name-only lists from a plain rename to a long one.
const LISTS: [(&str, &str); 3] = [
    ("original", "[[part]]\nkind = \"original\"\n"),
    (
        "typical",
        r#"
[[part]]
kind = "original"

[[part.change]]
kind = "find_replace"
find = " DRAFT"
replace = ""
occurrence = "all"

[[part]]
kind = "text"
text = " "

[[part]]
kind = "serializer"
padding = 5
scope = "list"

[[part]]
kind = "extension"
mode = "keep"

[[part.change]]
kind = "transform"
case = "lower"
"#,
    ),
    (
        "heavy",
        r##"
[[part]]
kind = "path_component"
level = 1

[[part]]
kind = "text"
text = " "

[[part]]
kind = "original"

[[part.change]]
kind = "regex"
pattern = '(\d+)'
replace = "#$1"

[[part.change]]
kind = "remove_characters"
accents = true
punctuation = true

[[part.change]]
kind = "transform"
case = "capitalize"

[[part]]
kind = "serializer"
padding = 3
scope = "folder"

[[whole]]
kind = "date"
from = ["YYYY-MM-DD"]
to = "DD.MM.YYYY"

[[whole]]
kind = "truncate"
keep = "first"
length = 60
"##,
    ),
];

/// One measured case.
#[derive(Debug)]
pub struct Measure {
    pub list: &'static str,
    pub rows: usize,
    /// `compose` only, or `preview` with conflicts against the folders.
    pub with_conflicts: bool,
    pub median: Duration,
    pub fastest: Duration,
    pub runs: usize,
}

/// The capacity set's names: every tenth `IMG_NNNNN.JPG`, the rest `file NNNNN draft.txt`,
/// 100 per folder.
pub fn items(count: usize) -> Vec<Item> {
    let root: Arc<Path> = Arc::from(Path::new("/bench"));
    (0..count)
        .map(|n| {
            let folder = format!("/bench/d{:02}/s{}", n / 1000, (n / 100) % 10);
            let name = if n % 10 == 0 {
                format!("IMG_{n:05}.JPG")
            } else {
                format!("file {n:05} draft.txt")
            };
            Item {
                path: PathBuf::from(folder).join(name),
                id: FileId {
                    dev: 1,
                    ino: n as u64,
                },
                size: 4096,
                modified: Timestamp::UNIX_EPOCH,
                root: root.clone(),
                kind: ItemKind::File,
            }
        })
        .collect()
}

/// Every folder of `items` on an APFS-like volume, listing exactly the items.
pub fn folders(items: &[Item]) -> Folders {
    let facts = VolumeFacts {
        case_sensitive: false,
        normalization_insensitive: true,
    };
    let mut names: std::collections::HashMap<PathBuf, Vec<&std::ffi::OsStr>> = Default::default();
    for item in items {
        if let (Some(parent), Some(name)) = (item.path.parent(), item.path.file_name()) {
            names.entry(parent.to_path_buf()).or_default().push(name);
        }
    }
    names
        .into_iter()
        .map(|(parent, names)| (parent, Folder::new(facts, names)))
        .collect()
}

fn list(source: &str) -> RuleList {
    Preset::from_toml(&format!("schema = 1\n{source}"))
        .expect("bench lists are valid presets")
        .rules
}

/// Runs every list on 10k and 100k rows, compose alone and the full preview.
pub fn run() -> Vec<Measure> {
    let context = Context::new(Timestamp::UNIX_EPOCH, TimeZone::UTC);
    let mut measures = Vec::new();
    for rows in [10_000, 100_000] {
        let items = items(rows);
        let folders = folders(&items);
        let runs = if rows == 10_000 { 51 } else { 11 };
        for (name, source) in LISTS {
            let composer = Composer::new(&list(source));
            for with_conflicts in [false, true] {
                let mut times: Vec<Duration> = (0..runs)
                    .map(|_| {
                        let started = Instant::now();
                        let result = if with_conflicts {
                            composer.preview(&items, &NoMetadata, &folders, &context)
                        } else {
                            composer.compose(&items, &NoMetadata, &context)
                        };
                        let elapsed = started.elapsed();
                        std::hint::black_box(result);
                        elapsed
                    })
                    .collect();
                times.sort();
                measures.push(Measure {
                    list: name,
                    rows,
                    with_conflicts,
                    median: times[runs / 2],
                    fastest: times[0],
                    runs,
                });
            }
        }
    }
    measures
}

/// Prints the measures as a table, marking 10k compose rows against [`TARGET_10K`].
pub fn print(measures: &[Measure]) {
    if cfg!(debug_assertions) {
        println!(
            "note: debug build, numbers are not representative. Use `cargo run --release -p xtask -- bench`."
        );
    }
    println!(
        "{:<9} {:>7}  {:<8} {:>10} {:>10}  {:>4}  target",
        "list", "rows", "pass", "median", "fastest", "runs"
    );
    for m in measures {
        let target = match (m.rows, m.with_conflicts) {
            (10_000, false) if m.median <= TARGET_10K => "<= 8 ms ok",
            (10_000, false) => "<= 8 ms MISSED",
            _ => "",
        };
        println!(
            "{:<9} {:>7}  {:<8} {:>7.2} ms {:>7.2} ms  {:>4}  {target}",
            m.list,
            m.rows,
            if m.with_conflicts {
                "preview"
            } else {
                "compose"
            },
            m.median.as_secs_f64() * 1000.0,
            m.fastest.as_secs_f64() * 1000.0,
            m.runs,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bench_lists_compose_without_conflicts() {
        let items = items(300);
        let folders = folders(&items);
        let context = Context::new(Timestamp::UNIX_EPOCH, TimeZone::UTC);
        for (name, source) in LISTS {
            let composer = Composer::new(&list(source));
            assert!(composer.errors().is_empty(), "{name}");
            let rows = composer.preview(&items, &NoMetadata, &folders, &context);
            assert!(rows.iter().all(|row| row.conflicts().is_empty()), "{name}");
        }
        let rows = Composer::new(&list(LISTS[1].1)).compose(&items[..2], &NoMetadata, &context);
        assert_eq!(rows[0].name(), "IMG_00000 00001.jpg");
        assert_eq!(rows[1].name(), "file 00001 00002.txt");
    }
}
