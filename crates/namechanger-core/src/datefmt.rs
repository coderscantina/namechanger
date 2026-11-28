//! The date format token language of the rule model: `YYYY-MM-DD`, not strftime.
//!
//! Tokens: `YYYY`, `YY`, `MMMM`, `MMM`, `MM`, `M`, `DD`, `D`, `HH`, `mm`, `ss`, `WW` (ISO week).
//! The longest token wins at each position. Text in single quotes is literal (`''` is a quote),
//! every other character is literal too. An unquoted `Z` at the very end means the time is
//! shown in UTC instead of the local zone; the `Z` itself is printed.

use std::fmt::Write;

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;

/// The language of month names in formatted dates. Parsing accepts English and German always.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Locale {
    #[default]
    En,
    De,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Token {
    Year4,
    Year2,
    MonthLong,
    MonthShort,
    Month2,
    Month1,
    Day2,
    Day1,
    Hour,
    Minute,
    Second,
    Week,
}

/// Longest first, so `MMMM` is never read as `MM` twice.
const TOKENS: [(&str, Token); 12] = [
    ("YYYY", Token::Year4),
    ("MMMM", Token::MonthLong),
    ("MMM", Token::MonthShort),
    ("YY", Token::Year2),
    ("MM", Token::Month2),
    ("DD", Token::Day2),
    ("HH", Token::Hour),
    ("mm", Token::Minute),
    ("ss", Token::Second),
    ("WW", Token::Week),
    ("M", Token::Month1),
    ("D", Token::Day1),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Piece {
    Token(Token),
    Literal(String),
}

/// A parsed date format. Parsing never fails: what is not a token is literal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateFormat {
    pieces: Vec<Piece>,
    utc: bool,
}

impl DateFormat {
    pub fn parse(format: &str) -> Self {
        let mut pieces = Vec::new();
        let mut literal = String::new();
        let mut rest = format;
        let mut ends_in_z = false;
        while let Some(c) = rest.chars().next() {
            ends_in_z = false;
            if c == '\'' {
                rest = quoted(&rest[1..], &mut literal);
                continue;
            }
            if let Some((text, token)) = TOKENS.iter().find(|(text, _)| rest.starts_with(text)) {
                if !literal.is_empty() {
                    pieces.push(Piece::Literal(std::mem::take(&mut literal)));
                }
                pieces.push(Piece::Token(*token));
                rest = &rest[text.len()..];
                continue;
            }
            literal.push(c);
            ends_in_z = c == 'Z';
            rest = &rest[c.len_utf8()..];
        }
        if !literal.is_empty() {
            pieces.push(Piece::Literal(literal));
        }
        Self {
            pieces,
            utc: ends_in_z,
        }
    }

    pub(crate) fn pieces(&self) -> &[Piece] {
        &self.pieces
    }

    /// Appends the timestamp in `zone`, or in UTC when the format ends in `Z`.
    pub fn format_timestamp(
        &self,
        timestamp: Timestamp,
        zone: &TimeZone,
        locale: Locale,
        out: &mut String,
    ) {
        let datetime = if self.utc {
            TimeZone::UTC.to_datetime(timestamp)
        } else {
            zone.to_datetime(timestamp)
        };
        self.format(datetime, locale, out);
    }

    /// Appends a civil date and time.
    pub fn format(&self, datetime: DateTime, locale: Locale, out: &mut String) {
        for piece in &self.pieces {
            let token = match piece {
                Piece::Literal(text) => {
                    out.push_str(text);
                    continue;
                }
                Piece::Token(token) => *token,
            };
            // Writing into a String cannot fail.
            let _ = match token {
                Token::Year4 => write!(out, "{:04}", datetime.year()),
                Token::Year2 => write!(out, "{:02}", datetime.year().rem_euclid(100)),
                Token::MonthLong => {
                    out.push_str(month_name(locale, datetime.month(), true));
                    Ok(())
                }
                Token::MonthShort => {
                    out.push_str(month_name(locale, datetime.month(), false));
                    Ok(())
                }
                Token::Month2 => write!(out, "{:02}", datetime.month()),
                Token::Month1 => write!(out, "{}", datetime.month()),
                Token::Day2 => write!(out, "{:02}", datetime.day()),
                Token::Day1 => write!(out, "{}", datetime.day()),
                Token::Hour => write!(out, "{:02}", datetime.hour()),
                Token::Minute => write!(out, "{:02}", datetime.minute()),
                Token::Second => write!(out, "{:02}", datetime.second()),
                Token::Week => write!(out, "{:02}", datetime.date().iso_week_date().week()),
            };
        }
    }
}

/// Reads quoted text after the opening quote into `literal` and returns what follows the
/// closing quote. `''` is a quote, both on its own and inside quoted text.
fn quoted<'f>(body: &'f str, literal: &mut String) -> &'f str {
    if let Some(after) = body.strip_prefix('\'') {
        literal.push('\'');
        return after;
    }
    let mut rest = body;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        if c != '\'' {
            literal.push(c);
        } else if let Some(after) = rest.strip_prefix('\'') {
            literal.push('\'');
            rest = after;
        } else {
            return rest;
        }
    }
    rest
}

const MONTHS_EN: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const MONTHS_EN_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const MONTHS_DE: [&str; 12] = [
    "Januar",
    "Februar",
    "M\u{e4}rz",
    "April",
    "Mai",
    "Juni",
    "Juli",
    "August",
    "September",
    "Oktober",
    "November",
    "Dezember",
];
const MONTHS_DE_SHORT: [&str; 12] = [
    "Jan", "Feb", "M\u{e4}r", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez",
];
/// Short spellings in use besides the table ones.
const MONTHS_EXTRA_SHORT: [(&str, i8); 2] = [("Sept", 9), ("Mrz", 3)];

fn month_name(locale: Locale, month: i8, long: bool) -> &'static str {
    let index = usize::try_from(month - 1).unwrap_or(0).min(11);
    match (locale, long) {
        (Locale::En, true) => MONTHS_EN[index],
        (Locale::En, false) => MONTHS_EN_SHORT[index],
        (Locale::De, true) => MONTHS_DE[index],
        (Locale::De, false) => MONTHS_DE_SHORT[index],
    }
}

/// Every accepted name for `long` or short months, longest first so a regex alternation
/// prefers `Sept` over `Sep`.
pub(crate) fn month_names(long: bool) -> Vec<(&'static str, i8)> {
    let mut names: Vec<(&str, i8)> = Vec::new();
    let tables: [&[&'static str; 12]; 2] = if long {
        [&MONTHS_EN, &MONTHS_DE]
    } else {
        [&MONTHS_EN_SHORT, &MONTHS_DE_SHORT]
    };
    for table in tables {
        for (index, name) in table.iter().enumerate() {
            names.push((name, index as i8 + 1));
        }
    }
    if !long {
        names.extend(MONTHS_EXTRA_SHORT);
    }
    names.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.0.cmp(b.0)));
    names.dedup_by(|a, b| a.0 == b.0);
    names
}

/// The month a name stands for, ignoring case.
pub(crate) fn month_from_name(name: &str, long: bool) -> Option<i8> {
    month_names(long)
        .into_iter()
        .find(|(known, _)| known.to_lowercase() == name.to_lowercase())
        .map(|(_, month)| month)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use jiff::tz::Offset;

    fn fmt(format: &str, locale: Locale) -> String {
        let mut out = String::new();
        DateFormat::parse(format).format(date(2024, 9, 1).at(14, 3, 7, 0), locale, &mut out);
        out
    }

    #[test]
    fn tokens_and_literals() {
        let table = [
            ("YYYY-MM-DD", "2024-09-01"),
            ("YY.M.D", "24.9.1"),
            ("DD MMM YYYY", "01 Sep 2024"),
            ("MMMM D, YYYY", "September 1, 2024"),
            ("HH.mm.ss", "14.03.07"),
            ("YYYY-'W'WW", "2024-W35"),
            ("'Day' D", "Day 1"),
            ("D 'o''clock'", "1 o'clock"),
            ("it''s D", "it's 1"),
            ("YYYYMMDD_HHmm", "20240901_1403"),
        ];
        for (format, expected) in table {
            assert_eq!(fmt(format, Locale::En), expected, "{format}");
        }
        assert_eq!(fmt("D. MMMM YYYY", Locale::De), "1. September 2024");
        assert_eq!(fmt("MMM", Locale::De), "Sep");
    }

    #[test]
    fn local_unless_the_format_ends_in_z() {
        let taken: Timestamp = "2024-09-01T12:03:00Z".parse().expect("timestamp");
        let zone = TimeZone::fixed(Offset::constant(2));
        let mut out = String::new();
        DateFormat::parse("HH:mm").format_timestamp(taken, &zone, Locale::En, &mut out);
        out.push(' ');
        DateFormat::parse("HH:mmZ").format_timestamp(taken, &zone, Locale::En, &mut out);
        out.push(' ');
        DateFormat::parse("HH:mm'Z'").format_timestamp(taken, &zone, Locale::En, &mut out);
        assert_eq!(out, "14:03 12:03Z 14:03Z");
    }

    #[test]
    fn month_names_in_both_languages() {
        assert_eq!(month_from_name("okt", false), Some(10));
        assert_eq!(month_from_name("SEPT", false), Some(9));
        assert_eq!(month_from_name("m\u{e4}rz", true), Some(3));
        assert_eq!(month_from_name("Dezember", true), Some(12));
        assert_eq!(month_from_name("Smarch", true), None);
    }
}
