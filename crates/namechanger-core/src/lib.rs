//! The headless core of NameChanger: rule lists, composition, the Reformat Date scan, Smart
//! Extract, name validation, conflicts and the rename plan, presets, journal lines and the item
//! and metadata contracts the other crates build on. Pure, no IO.

mod changes;
pub mod compose;
pub mod datefmt;
pub mod dates;
pub mod item;
pub mod journal;
pub mod metadata;
pub mod names;
pub mod plan;
pub mod preset;
pub mod product;
pub mod row;
pub mod rules;
pub mod smart;
mod text;

pub use compose::{
    Composer, Context, NoMetadata, RuleAt, RuleError, RuleErrorKind, required_fields,
};
pub use datefmt::{DateFormat, Locale};
pub use dates::{Scan, scan};
pub use item::{FileId, Item, ItemKind, Platform, VolumeFacts};
pub use metadata::{Field, Metadata, MetadataError, MetadataSource, Value};
pub use names::{Extensions, validate_name};
pub use plan::{Folder, Folders, PlanError, PlanStep, build_plan, check_conflicts};
pub use preset::{Preset, PresetError};
pub use row::{Conflict, NameError, RowResult, Status, Warning};
pub use rules::{Change, ChangeKind, Part, PartKind, RuleList};
pub use smart::{Extractor, infer_pattern};
