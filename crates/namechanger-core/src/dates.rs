//! Finding dates in names: the matcher behind Reformat Date and the `date` Smart Extract
//! pattern, and the batch scan that reports which formats a batch uses.

use std::ops::Range;
use std::sync::OnceLock;

use jiff::civil::DateTime;
use regex::Regex;

use crate::datefmt::{DateFormat, Piece, Token, month_from_name, month_names};

/// One date found in a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateMatch {
    /// Byte range in the text.
    pub range: Range<usize>,
    /// Index of the format that read it, in the order given to [`DateMatcher::new`].
    pub format: usize,
    /// Missing parts default to the first day of the month and midnight.
    pub date: DateTime,
}

/// Finds dates written in any of a list of formats.
#[derive(Clone, Debug)]
pub struct DateMatcher {
    formats: Vec<Compiled>,
}

#[derive(Clone, Debug)]
struct Compiled {
    regex: Regex,
    /// The token behind each capture group, in group order.
    tokens: Vec<Token>,
}

impl DateMatcher {
    pub fn new(formats: &[DateFormat]) -> Self {
        Self {
            formats: formats.iter().map(compile).collect(),
        }
    }

    /// Dates in `text`, leftmost first and longest across formats, never overlapping. Only
    /// valid calendar dates count, and a match never starts or ends inside a run of digits or
    /// letters.
    pub fn find(&self, text: &str) -> Vec<DateMatch> {
        let mut all = self.find_every(text);
        let mut chosen = Vec::new();
        let mut end = 0;
        all.sort_by(|a, b| {
            a.range
                .start
                .cmp(&b.range.start)
                .then(b.range.end.cmp(&a.range.end))
                .then(a.format.cmp(&b.format))
        });
        for found in all {
            if found.range.start >= end {
                end = found.range.end;
                chosen.push(found);
            }
        }
        chosen
    }

    /// Every valid match of every format, overlapping across formats.
    fn find_every(&self, text: &str) -> Vec<DateMatch> {
        let mut found = Vec::new();
        for (format, compiled) in self.formats.iter().enumerate() {
            let mut at = 0;
            while at <= text.len() {
                let Some(caps) = compiled.regex.captures_at(text, at) else {
                    break;
                };
                let whole = caps.get(0).map_or(0..0, |m| m.range());
                let date = bounded(text, &whole)
                    .then(|| read_date(&caps, &compiled.tokens))
                    .flatten();
                match date {
                    Some(date) => {
                        at = whole.end.max(whole.start + 1);
                        found.push(DateMatch {
                            range: whole,
                            format,
                            date,
                        });
                    }
                    None => at = next_char(text, whole.start),
                }
            }
        }
        found
    }
}

fn next_char(text: &str, at: usize) -> usize {
    at + text[at..].chars().next().map_or(1, char::len_utf8)
}

/// A match must not cut a run of digits or of letters.
fn bounded(text: &str, range: &Range<usize>) -> bool {
    let same_run = |a: char, b: char| {
        (a.is_ascii_digit() && b.is_ascii_digit()) || (a.is_alphabetic() && b.is_alphabetic())
    };
    let inner_first = text[range.clone()].chars().next();
    let inner_last = text[range.clone()].chars().next_back();
    let before = text[..range.start].chars().next_back();
    let after = text[range.end..].chars().next();
    let cuts_start = matches!((before, inner_first), (Some(b), Some(f)) if same_run(b, f));
    let cuts_end = matches!((inner_last, after), (Some(l), Some(a)) if same_run(l, a));
    !cuts_start && !cuts_end
}

fn compile(format: &DateFormat) -> Compiled {
    let mut pattern = String::new();
    let mut tokens = Vec::new();
    for piece in format.pieces() {
        match piece {
            Piece::Literal(text) => pattern.push_str(&regex::escape(text)),
            Piece::Token(token) => {
                tokens.push(*token);
                pattern.push('(');
                match token {
                    Token::Year4 => pattern.push_str("[0-9]{4}"),
                    Token::Year2
                    | Token::Month2
                    | Token::Day2
                    | Token::Hour
                    | Token::Minute
                    | Token::Second
                    | Token::Week => pattern.push_str("[0-9]{2}"),
                    Token::Month1 | Token::Day1 => pattern.push_str("[0-9]{1,2}"),
                    Token::MonthShort | Token::MonthLong => {
                        pattern.push_str("(?i:");
                        let names = month_names(*token == Token::MonthLong);
                        for (index, (name, _)) in names.iter().enumerate() {
                            if index > 0 {
                                pattern.push('|');
                            }
                            pattern.push_str(&regex::escape(name));
                        }
                        pattern.push(')');
                    }
                }
                pattern.push(')');
            }
        }
    }
    let regex = Regex::new(&pattern).expect("escaped literals and fixed groups always compile");
    Compiled { regex, tokens }
}

fn read_date(caps: &regex::Captures<'_>, tokens: &[Token]) -> Option<DateTime> {
    let (mut year, mut month, mut day) = (None, None, 1i8);
    let (mut hour, mut minute, mut second) = (0i8, 0i8, 0i8);
    for (index, token) in tokens.iter().enumerate() {
        let text = caps.get(index + 1)?.as_str();
        let number = || text.parse::<i16>().ok();
        match token {
            Token::Year4 => year = Some(number()?),
            Token::Year2 => {
                let short = number()?;
                year = Some(if short < 70 {
                    2000 + short
                } else {
                    1900 + short
                });
            }
            Token::Month2 | Token::Month1 => month = Some(i8::try_from(number()?).ok()?),
            Token::MonthShort => month = Some(month_from_name(text, false)?),
            Token::MonthLong => month = Some(month_from_name(text, true)?),
            Token::Day2 | Token::Day1 => day = i8::try_from(number()?).ok()?,
            Token::Hour => hour = i8::try_from(number()?).ok()?,
            Token::Minute => minute = i8::try_from(number()?).ok()?,
            Token::Second => second = i8::try_from(number()?).ok()?,
            Token::Week => {}
        }
    }
    DateTime::new(year?, month?, day, hour, minute, second, 0).ok()
}

/// The formats the scan checks, in report order. Day-first and month-first spellings of the
/// same shape sit next to each other, see [`AMBIGUOUS_PAIRS`].
pub const SCAN_FORMATS: [&str; 16] = [
    "YYYY-MM-DD",
    "YYYY_MM_DD",
    "YYYYMMDD",
    "DD.MM.YYYY",
    "MM.DD.YYYY",
    "DD.MM.YY",
    "MM.DD.YY",
    "DD-MM-YYYY",
    "MM-DD-YYYY",
    "DD/MM/YYYY",
    "MM/DD/YYYY",
    "YYYY-MM",
    "D MMM YYYY",
    "MMM D, YYYY",
    "D MMMM YYYY",
    "MMMM D, YYYY",
];

/// Indices into [`SCAN_FORMATS`] of (day first, month first) pairs that read the same digits.
const AMBIGUOUS_PAIRS: [(usize, usize); 4] = [(3, 4), (5, 6), (7, 8), (9, 10)];

/// The matcher over every scan format, built once.
pub(crate) fn scan_matcher() -> &'static DateMatcher {
    static MATCHER: OnceLock<DateMatcher> = OnceLock::new();
    MATCHER.get_or_init(|| {
        let formats: Vec<DateFormat> = SCAN_FORMATS.iter().map(|f| DateFormat::parse(f)).collect();
        DateMatcher::new(&formats)
    })
}

/// What a scan found in a batch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    /// Formats with the number of names that use them, most used first. A name counts once
    /// per format however many dates it holds.
    pub found: Vec<Found>,
    /// Shapes the batch could not decide between day first and month first. The user picks.
    pub ambiguous: Vec<Ambiguous>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub format: &'static str,
    pub files: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ambiguous {
    pub day_first: &'static str,
    pub month_first: &'static str,
    /// Names whose dates read both ways.
    pub files: usize,
}

/// Scans the original stems of a batch for dates.
///
/// A date that only one format reads counts for that format. A date that reads both day first
/// and month first (`09.01.2024`) is settled by the batch: if any name of that shape has a
/// first number above 12 the group is day first, if any has a second number above 12 it is
/// month first. With no evidence, or evidence both ways, the group is reported as ambiguous.
pub fn scan<'a>(stems: impl IntoIterator<Item = &'a str>) -> Scan {
    let matcher = scan_matcher();
    let mut definite = [0usize; SCAN_FORMATS.len()];
    let mut undecided = [0usize; AMBIGUOUS_PAIRS.len()];
    for stem in stems {
        let mut all = matcher.find_every(stem);
        all.sort_by(|a, b| {
            a.range
                .start
                .cmp(&b.range.start)
                .then(b.range.end.cmp(&a.range.end))
        });
        let mut formats = [false; SCAN_FORMATS.len()];
        let mut pairs = [false; AMBIGUOUS_PAIRS.len()];
        let mut end = 0;
        let mut index = 0;
        while index < all.len() {
            let range = all[index].range.clone();
            let same: Vec<usize> = all[index..]
                .iter()
                .take_while(|m| m.range == range)
                .map(|m| m.format)
                .collect();
            index += same.len();
            if range.start < end {
                continue;
            }
            end = range.end;
            let pair = AMBIGUOUS_PAIRS
                .iter()
                .position(|(d, m)| same.contains(d) && same.contains(m));
            match pair {
                Some(pair) => pairs[pair] = true,
                None => same.iter().for_each(|&f| formats[f] = true),
            }
        }
        for (count, hit) in definite.iter_mut().zip(formats) {
            *count += usize::from(hit);
        }
        for (count, hit) in undecided.iter_mut().zip(pairs) {
            *count += usize::from(hit);
        }
    }

    let mut report = Scan::default();
    let mut totals = definite;
    for (pair, &(day_first, month_first)) in AMBIGUOUS_PAIRS.iter().enumerate() {
        let files = undecided[pair];
        if files == 0 {
            continue;
        }
        match (definite[day_first] > 0, definite[month_first] > 0) {
            (true, false) => totals[day_first] += files,
            (false, true) => totals[month_first] += files,
            _ => report.ambiguous.push(Ambiguous {
                day_first: SCAN_FORMATS[day_first],
                month_first: SCAN_FORMATS[month_first],
                files,
            }),
        }
    }
    report.found = SCAN_FORMATS
        .iter()
        .zip(totals)
        .filter(|(_, files)| *files > 0)
        .map(|(format, files)| Found { format, files })
        .collect();
    report
        .found
        .sort_by_key(|found| std::cmp::Reverse(found.files));
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    fn matcher(formats: &[&str]) -> DateMatcher {
        let formats: Vec<DateFormat> = formats.iter().map(|f| DateFormat::parse(f)).collect();
        DateMatcher::new(&formats)
    }

    #[test]
    fn finds_valid_dates_leftmost_longest() {
        let m = matcher(&["YYYY-MM", "YYYY-MM-DD"]);
        let found = m.find("2024-09-01 and 2024-10");
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].range.clone(), found[0].format), (0..10, 1));
        assert_eq!(found[0].date, date(2024, 9, 1).at(0, 0, 0, 0));
        assert_eq!((found[1].range.clone(), found[1].format), (15..22, 0));

        assert!(matcher(&["DD.MM.YYYY"]).find("31.02.2024").is_empty());
        assert!(matcher(&["YYYYMMDD"]).find("120240901").is_empty());
        let m = matcher(&["D MMM YYYY"]);
        assert_eq!(m.find("Feier 3 Okt 2024")[0].date.month(), 10);
        assert!(m.find("3 Oktx 2024").is_empty());
    }
}
