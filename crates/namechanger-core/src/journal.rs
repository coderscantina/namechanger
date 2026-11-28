//! Journal lines from the rename plan contract. One JSON object per line, in the order
//! header, plan steps, done steps, footer. `namechanger-fs` writes and fsyncs them.

use std::path::PathBuf;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::item::Platform;

/// The journal format version written in every header.
pub const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Wire", into = "Wire")]
pub enum JournalLine {
    Header(Header),
    /// A planned step, written before any rename runs.
    Plan(Step),
    /// Step `n` completed.
    Done(u64),
    /// Footer of an apply that ran every step.
    Complete,
    /// Footer of an apply that stopped before step `step`.
    Stopped {
        step: u64,
        error: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Header {
    /// Always [`VERSION`] when written by this build.
    pub v: u32,
    /// Sortable timestamp id, also the file name `<id>.jsonl`.
    pub id: String,
    pub created: Timestamp,
    pub platform: Platform,
    /// The rule list in the preset format, so undo can restore the rules.
    pub preset: String,
    pub items: u64,
    /// The id of the entry this undo or redo reverses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undoes: Option<String>,
}

/// One `rename(from, to)` within a folder. `dev` and `ino` identify the source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub step: u64,
    pub from: PathBuf,
    pub to: PathBuf,
    pub dev: u64,
    pub ino: u64,
}

#[derive(Debug, thiserror::Error)]
#[error("journal line: {0}")]
pub struct JournalError(#[from] serde_json::Error);

impl JournalLine {
    /// The line as compact JSON, without the trailing newline.
    pub fn to_json(&self) -> Result<String, JournalError> {
        Ok(serde_json::to_string(self)?)
    }

    pub fn parse(line: &str) -> Result<Self, JournalError> {
        Ok(serde_json::from_str(line)?)
    }
}

/// The JSON shapes. Each has a key no other has, so untagged matching is unambiguous.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Wire {
    Header(Header),
    Plan(Step),
    Done { done: u64 },
    Complete { complete: bool },
    Stopped { stopped: u64, error: String },
}

impl TryFrom<Wire> for JournalLine {
    type Error = &'static str;

    fn try_from(wire: Wire) -> Result<Self, Self::Error> {
        Ok(match wire {
            Wire::Header(header) => Self::Header(header),
            Wire::Plan(step) => Self::Plan(step),
            Wire::Done { done } => Self::Done(done),
            Wire::Complete { complete: true } => Self::Complete,
            Wire::Complete { complete: false } => return Err("`complete` is always true"),
            Wire::Stopped { stopped, error } => Self::Stopped {
                step: stopped,
                error,
            },
        })
    }
}

impl From<JournalLine> for Wire {
    fn from(line: JournalLine) -> Self {
        match line {
            JournalLine::Header(header) => Self::Header(header),
            JournalLine::Plan(step) => Self::Plan(step),
            JournalLine::Done(done) => Self::Done { done },
            JournalLine::Complete => Self::Complete { complete: true },
            JournalLine::Stopped { step, error } => Self::Stopped {
                stopped: step,
                error,
            },
        }
    }
}
