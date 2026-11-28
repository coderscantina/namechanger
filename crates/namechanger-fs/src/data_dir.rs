//! Where presets, the journal and settings live. The app and the CLI share it.

use std::ffi::OsString;
use std::path::PathBuf;

use namechanger_core::product;

/// Overrides the data dir, for tests and scripted runs.
pub const DATA_DIR_ENV: &str = "NAMECHANGER_DATA_DIR";

/// `$NAMECHANGER_DATA_DIR` if set, else `~/Library/Application Support/<bundle id>` on macOS
/// and `$XDG_DATA_HOME/namechanger` (default `~/.local/share/namechanger`) on Linux. `None`
/// when neither the override nor `$HOME` is set.
pub fn data_dir() -> Option<PathBuf> {
    resolve(|key| std::env::var_os(key))
}

fn resolve(env: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let set = |key| {
        env(key)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    if let Some(dir) = set(DATA_DIR_ENV) {
        return Some(dir);
    }
    if cfg!(target_os = "macos") {
        return set("HOME").map(|home| {
            home.join("Library/Application Support")
                .join(product::BUNDLE_ID)
        });
    }
    // The XDG spec ignores a relative XDG_DATA_HOME.
    set("XDG_DATA_HOME")
        .filter(|dir| dir.is_absolute())
        .or_else(|| set("HOME").map(|home| home.join(".local/share")))
        .map(|dir| dir.join(product::CLI))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(pairs: &[(&str, &str)]) -> Option<PathBuf> {
        resolve(|key| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| OsString::from(v))
        })
    }

    #[test]
    fn the_override_wins_and_home_is_the_fallback() {
        assert_eq!(
            with(&[(DATA_DIR_ENV, "/tmp/nc"), ("HOME", "/Users/me")]),
            Some(PathBuf::from("/tmp/nc"))
        );
        assert_eq!(with(&[]), None);
        let home = with(&[("HOME", "/home/me"), ("XDG_DATA_HOME", "relative")]);
        if cfg!(target_os = "macos") {
            assert_eq!(
                home,
                Some(PathBuf::from(
                    "/home/me/Library/Application Support/com.coderscantina.namechanger"
                ))
            );
        } else {
            assert_eq!(
                home,
                Some(PathBuf::from("/home/me/.local/share/namechanger"))
            );
            assert_eq!(
                with(&[("HOME", "/home/me"), ("XDG_DATA_HOME", "/data")]),
                Some(PathBuf::from("/data/namechanger"))
            );
        }
    }
}
