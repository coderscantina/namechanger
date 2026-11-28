//! The headless core of NameChanger: rule lists, presets, journal lines and the item and
//! metadata contracts the other crates build on. Pure, no IO.

pub mod item;
pub mod journal;
pub mod metadata;
pub mod preset;
pub mod product;
pub mod rules;

pub use item::{FileId, Item, ItemKind, Platform, VolumeFacts};
pub use metadata::{Field, Metadata, MetadataError, MetadataSource, Value};
pub use preset::{Preset, PresetError};
pub use rules::{Change, ChangeKind, Part, PartKind, RuleList};
