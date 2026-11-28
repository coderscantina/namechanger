//! English wording for the typed reasons core and fs report. The only place with message text.

use std::fmt::Debug;

use namechanger_core::{Conflict, Field, NameError, RuleAt, RuleError, RuleErrorKind, Warning};

pub fn warning(warning: &Warning) -> String {
    match warning {
        Warning::MissingField(field) => format!("no {}, used the fallback", field_name(*field)),
        Warning::Unreadable(error) => format!("metadata could not be read: {error}"),
        Warning::NoMatch => "Smart Extract found no match, used the fallback".into(),
        Warning::NoFolder => "no folder at that level, used the fallback".into(),
        Warning::Hidden => "the new name starts with a dot, the file becomes hidden".into(),
        Warning::LeadingWhitespace => "the new name has leading whitespace".into(),
        Warning::TrailingWhitespace => "the new name has trailing whitespace".into(),
        Warning::TrailingDot => "the new name ends with a dot".into(),
    }
}

pub fn conflict(conflict: &Conflict) -> String {
    match conflict {
        Conflict::InvalidName(error) => name_error(*error).into(),
        Conflict::Duplicate => "another file gets the same new name".into(),
        Conflict::Exists => "an entry with that name stays in the folder".into(),
        Conflict::InvalidRules => "the preset has an invalid rule".into(),
        Conflict::NotUnicode => "the original name is not valid UTF-8".into(),
    }
}

fn name_error(error: NameError) -> &'static str {
    match error {
        NameError::Empty => "the new name is empty",
        NameError::Dots => "the new name is . or ..",
        NameError::Slash => "the new name contains /",
        NameError::Nul => "the new name contains a NUL character",
        NameError::Colon => "the new name contains : (Finder shows it as /)",
        NameError::TooLong => "the new name is longer than 255 bytes",
    }
}

pub fn rule_error(error: &RuleError) -> String {
    let at = match error.at {
        RuleAt::List => "rule list".to_owned(),
        RuleAt::Part(part) => format!("part {}", part + 1),
        RuleAt::PartChange { part, change } => format!("part {}, change {}", part + 1, change + 1),
        RuleAt::Whole(index) => format!("whole name, change {}", index + 1),
    };
    let what = match &error.kind {
        RuleErrorKind::InvalidRegex(message) => format!("invalid regular expression: {message}"),
        RuleErrorKind::Missing(key) => format!("missing `{key}`"),
        RuleErrorKind::ZeroLevel => "Path Component level starts at 1".into(),
        RuleErrorKind::MakeUniqueInPart => "Make unique belongs in the whole name section".into(),
        RuleErrorKind::EmptyStem => "no part produces text".into(),
    };
    format!("{at}: {what}")
}

fn field_name(field: Field) -> String {
    match field {
        Field::Exif(field) => format!("EXIF {}", words(&field)),
        Field::Audio(field) => format!("audio {}", words(&field)),
        Field::Pdf(field) => format!("PDF {}", words(&field)),
        Field::File(field) => format!("file {}", words(&field)),
        Field::Hash(algorithm) => format!("{} hash", words(&algorithm)),
        Field::TypeId => "file type identifier".into(),
    }
}

/// `CameraMake` as `camera make`.
fn words(value: &impl Debug) -> String {
    let mut out = String::new();
    for c in format!("{value:?}").chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push(' ');
        }
        out.extend(c.to_lowercase());
    }
    out
}
