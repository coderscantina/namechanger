//! `cargo xtask locales`: checks that the app's English and German catalogs hold the same keys
//! with the same `{placeholders}`. The app build fails on the same drift; this reports all of
//! it at once without building gpui.
//!
//! The catalogs are flat TOML, one `key = "text"` per line, so a line reader is enough.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The catalogs, relative to the workspace root.
pub const DIR: &str = "crates/namechanger-app/locales";

/// Runs the check on the workspace's catalogs and prints the result.
pub fn run() -> std::process::ExitCode {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(DIR);
    match check(&dir) {
        Ok(problems) if problems.is_empty() => {
            println!("locales: en and de have the same keys");
            std::process::ExitCode::SUCCESS
        }
        Ok(problems) => {
            for problem in problems {
                eprintln!("locales: {problem}");
            }
            std::process::ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("locales: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Reads `en.toml` and `de.toml` from `dir` and lists every difference.
pub fn check(dir: &Path) -> Result<Vec<String>, String> {
    let read = |name: &str| {
        let path = dir.join(name);
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))
    };
    Ok(diff(&read("en.toml")?, &read("de.toml")?))
}

/// Every key German lacks or adds, and every key whose placeholders differ.
pub fn diff(en: &str, de: &str) -> Vec<String> {
    let (en, de) = (entries(en), entries(de));
    let mut problems = Vec::new();
    for (key, placeholders) in &en {
        match de.get(key) {
            None => problems.push(format!("de.toml lacks `{key}`")),
            Some(german) if german != placeholders => {
                problems.push(format!("`{key}` has other placeholders in de.toml"));
            }
            Some(_) => {}
        }
    }
    for key in de.keys().filter(|key| !en.contains_key(*key)) {
        problems.push(format!("de.toml has `{key}`, en.toml does not"));
    }
    problems
}

/// Keys and the placeholders of their text.
fn entries(catalog: &str) -> BTreeMap<&str, BTreeSet<&str>> {
    catalog
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(key, text)| (key.trim(), text))
        .filter(|(key, _)| {
            !key.is_empty()
                && key
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        })
        .map(|(key, text)| {
            let placeholders = text
                .split('{')
                .skip(1)
                .filter_map(|rest| rest.split_once('}').map(|(name, _)| name))
                .collect();
            (key, placeholders)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_missing_extra_and_placeholder_drift() {
        let en = "# comment\nopen = \"Open\"\ncount = \"{count} files\"\nclose = \"Close\"\n";
        let de = "open = \"Öffnen\"\ncount = \"{n} Dateien\"\nextra = \"x\"\n";
        assert_eq!(
            diff(en, de),
            [
                "de.toml lacks `close`",
                "`count` has other placeholders in de.toml",
                "de.toml has `extra`, en.toml does not",
            ]
        );
    }

    #[test]
    fn the_app_catalogs_match() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(DIR);
        assert_eq!(check(&dir), Ok(Vec::<String>::new()));
    }
}
