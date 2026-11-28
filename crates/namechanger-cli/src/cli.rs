//! Command line definitions. Parse errors from here exit with code 2.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use jiff::Timestamp;
use jiff::civil;
use jiff::tz::TimeZone;
use namechanger_fs::{Condition, ImportOptions, Kind, SortBy};
use regex::Regex;

use crate::recover::Recover;

#[derive(Parser)]
#[command(
    name = "namechanger",
    version,
    about = "Batch rename files with a preset"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Show what a preset would rename, or rename with --apply
    Rename(RenameArgs),
    /// Manage the presets in the data dir
    #[command(subcommand)]
    Presets(PresetsCommand),
    /// List applies, undos and redos
    History,
    /// Reverse the newest apply, or the entry with this id
    Undo(UndoArgs),
    /// Reverse the newest undo
    Redo(RecoverArgs),
    /// Report the date formats found in file names
    ScanDates(ScanArgs),
}

#[derive(Subcommand)]
pub enum PresetsCommand {
    /// List the saved presets
    List,
    /// Print a preset as TOML
    Show { name: String },
    /// Write a preset to a file
    Export {
        name: String,
        file: PathBuf,
        /// Replace the file if it exists
        #[arg(long)]
        force: bool,
    },
    /// Save a preset file into the data dir
    Import {
        file: PathBuf,
        /// Replace a preset with the same name
        #[arg(long)]
        force: bool,
    },
}

#[derive(Args)]
pub struct RenameArgs {
    /// A saved preset by name, or the path of a preset file
    #[arg(short, long)]
    pub preset: String,
    /// Rename. Without it nothing changes
    #[arg(long)]
    pub apply: bool,
    /// Print one JSON object per row, then a summary object
    #[arg(long)]
    pub json: bool,
    /// Also list rows that keep their name
    #[arg(long)]
    pub all: bool,
    /// Sort order, which decides Serializer numbers
    #[arg(long, value_enum, default_value_t)]
    pub sort: SortArg,
    #[command(flatten)]
    pub import: ImportArgs,
    #[command(flatten)]
    pub filters: FilterArgs,
    #[command(flatten)]
    pub recover: RecoverArgs,
    /// Files and folders. A folder brings in what it contains
    #[arg(required = true)]
    pub paths: Vec<PathBuf>,
}

#[derive(Args)]
pub struct ScanArgs {
    #[command(flatten)]
    pub import: ImportArgs,
    #[arg(required = true)]
    pub paths: Vec<PathBuf>,
}

#[derive(Args)]
pub struct UndoArgs {
    /// A history id, see `namechanger history`
    pub id: Option<String>,
    #[command(flatten)]
    pub recover: RecoverArgs,
}

#[derive(Args)]
pub struct RecoverArgs {
    /// What to do with an interrupted apply found in the journal. Asked on a terminal when
    /// not given
    #[arg(long, value_enum)]
    pub recover: Option<Recover>,
}

#[derive(Args)]
pub struct ImportArgs {
    /// Go into every subfolder
    #[arg(long)]
    pub recursive: bool,
    /// Include hidden entries
    #[arg(long)]
    pub hidden: bool,
    /// Rename folders found inside folders too
    #[arg(long)]
    pub include_folders: bool,
}

impl ImportArgs {
    pub fn options(&self) -> ImportOptions {
        ImportOptions {
            subfolders: self.recursive,
            include_folders: self.include_folders,
            hidden: self.hidden,
            ..ImportOptions::default()
        }
    }
}

#[derive(Args)]
pub struct FilterArgs {
    /// Keep only these kinds
    #[arg(long, value_enum, value_delimiter = ',')]
    pub kind: Vec<KindArg>,
    /// Keep names containing this text, ignoring case
    #[arg(long)]
    pub name: Option<String>,
    /// Keep names this regular expression matches somewhere
    #[arg(long, value_parser = parse_regex)]
    pub regex: Option<Regex>,
    /// Smallest size, such as 500, 10KB or 1.5MB (decimal units)
    #[arg(long, value_parser = parse_size)]
    pub min_size: Option<u64>,
    /// Largest size
    #[arg(long, value_parser = parse_size)]
    pub max_size: Option<u64>,
    /// EXIF date taken from this time on: 2024-09-01 or an RFC 3339 timestamp
    #[arg(long, value_parser = parse_time)]
    pub taken_from: Option<Timestamp>,
    /// EXIF date taken before this time
    #[arg(long, value_parser = parse_time)]
    pub taken_until: Option<Timestamp>,
}

impl FilterArgs {
    pub fn conditions(&self) -> Vec<Condition> {
        let mut conditions = Vec::new();
        if !self.kind.is_empty() {
            conditions.push(Condition::Kind(self.kind.iter().map(|k| k.0).collect()));
        }
        if let Some(name) = &self.name {
            conditions.push(Condition::NameContains(name.clone()));
        }
        if let Some(pattern) = &self.regex {
            conditions.push(Condition::Regex(pattern.clone()));
        }
        if self.min_size.is_some() || self.max_size.is_some() {
            conditions.push(Condition::Size {
                min: self.min_size,
                max: self.max_size,
            });
        }
        if self.taken_from.is_some() || self.taken_until.is_some() {
            conditions.push(Condition::Taken {
                from: self.taken_from,
                until: self.taken_until,
            });
        }
        conditions
    }
}

#[derive(Clone, Copy, Debug, Default, ValueEnum)]
pub enum SortArg {
    #[default]
    Name,
    Modified,
    Size,
    Kind,
}

impl From<SortArg> for SortBy {
    fn from(sort: SortArg) -> Self {
        match sort {
            SortArg::Name => Self::Name,
            SortArg::Modified => Self::Modified,
            SortArg::Size => Self::Size,
            SortArg::Kind => Self::Kind,
        }
    }
}

/// `Kind` lives in another crate, so clap gets its own spelling of it.
#[derive(Clone, Copy, Debug)]
pub struct KindArg(Kind);

impl ValueEnum for KindArg {
    fn value_variants<'a>() -> &'a [Self] {
        &[
            Self(Kind::Image),
            Self(Kind::Audio),
            Self(Kind::Video),
            Self(Kind::Document),
            Self(Kind::Folder),
            Self(Kind::Other),
        ]
    }

    fn to_possible_value(&self) -> Option<clap::builder::PossibleValue> {
        let name = match self.0 {
            Kind::Image => "image",
            Kind::Audio => "audio",
            Kind::Video => "video",
            Kind::Document => "document",
            Kind::Folder => "folder",
            Kind::Other => "other",
        };
        Some(clap::builder::PossibleValue::new(name))
    }
}

fn parse_regex(text: &str) -> Result<Regex, String> {
    Regex::new(text).map_err(|error| error.to_string())
}

fn parse_size(text: &str) -> Result<u64, String> {
    let text = text.trim();
    let split = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    let number: f64 = number
        .parse()
        .map_err(|_| format!("`{text}` is not a size, try 500, 10KB or 1.5MB"))?;
    let factor = match unit.trim().to_ascii_uppercase().as_str() {
        "" | "B" => 1.0,
        "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        other => return Err(format!("unknown size unit `{other}`, use B, KB, MB or GB")),
    };
    Ok((number * factor).round() as u64)
}

/// An RFC 3339 timestamp, or a local date or date and time.
fn parse_time(text: &str) -> Result<Timestamp, String> {
    if let Ok(timestamp) = text.parse::<Timestamp>() {
        return Ok(timestamp);
    }
    let datetime = text
        .parse::<civil::DateTime>()
        .or_else(|_| {
            text.parse::<civil::Date>()
                .map(|date| date.to_datetime(civil::Time::midnight()))
        })
        .map_err(|_| format!("`{text}` is not a date, try 2024-09-01 or 2024-09-01T14:03:00"))?;
    TimeZone::system()
        .to_timestamp(datetime)
        .map_err(|error| error.to_string())
}
