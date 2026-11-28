//! Items, a metadata double and a context shared by the integration tests.

#![allow(dead_code)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use jiff::Timestamp;
use jiff::tz::{Offset, TimeZone};
use namechanger_core::{
    Composer, Context, Field, FileId, Item, ItemKind, Metadata, MetadataError, MetadataSource,
    Platform, Preset, RowResult, RuleList,
};

pub fn at(rfc3339: &str) -> Timestamp {
    rfc3339.parse().expect("timestamp")
}

/// Every item lives under the import root `/r`.
pub fn item(path: &str) -> Item {
    item_of(path, ItemKind::File)
}

pub fn item_of(path: &str, kind: ItemKind) -> Item {
    let path = PathBuf::from(path);
    let ino = path.as_os_str().len() as u64 * 1000 + path.components().count() as u64;
    Item {
        path,
        id: FileId { dev: 1, ino },
        size: 1_234_567,
        modified: at("2024-03-05T10:20:30Z"),
        root: Arc::from(Path::new("/r")),
        kind,
    }
}

/// Times in UTC+2, the zone of the EXIF example, on macOS rules.
pub fn context() -> Context {
    let mut context = Context::new(
        at("2024-12-24T18:00:00Z"),
        TimeZone::fixed(Offset::constant(2)),
    );
    context.platform = Platform::Macos;
    context
}

/// Metadata by path. Records every fetch so tests can check which fields were asked for.
#[derive(Default)]
pub struct Double {
    pub values: HashMap<PathBuf, Metadata>,
    pub unreadable: Vec<PathBuf>,
    pub fetches: Mutex<Vec<Vec<Field>>>,
}

impl Double {
    pub fn with(
        mut self,
        path: &str,
        values: impl IntoIterator<Item = (Field, namechanger_core::Value)>,
    ) -> Self {
        self.values
            .insert(PathBuf::from(path), values.into_iter().collect());
        self
    }
}

impl MetadataSource for Double {
    fn fetch(&self, item: &Item, fields: &[Field]) -> Result<Metadata, MetadataError> {
        self.fetches
            .lock()
            .expect("not poisoned")
            .push(fields.to_vec());
        if self.unreadable.contains(&item.path) {
            return Err(MetadataError("permission denied".into()));
        }
        let all = self.values.get(&item.path).cloned().unwrap_or_default();
        Ok(all
            .iter()
            .filter(|(f, _)| fields.contains(f))
            .map(|(f, v)| (f, v.clone()))
            .collect())
    }
}

/// A rule list from preset rows, with `schema = 1` in front.
pub fn rules(rows: &str) -> RuleList {
    Preset::from_toml(&format!("schema = 1\n\n{rows}"))
        .expect("valid preset")
        .rules
}

pub fn compose(rules: &RuleList, items: &[Item], source: &dyn MetadataSource) -> Vec<RowResult> {
    Composer::new(rules).compose(items, source, &context())
}

pub fn names(rows: &[RowResult]) -> Vec<&str> {
    rows.iter().map(RowResult::name).collect()
}
