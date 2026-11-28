//! Smart Extract: built-in token patterns and pick-by-example inference.

use std::ops::Range;
use std::sync::OnceLock;

use regex::Regex;

use crate::dates::scan_matcher;
use crate::rules::{Edge, SmartPattern};

/// A compiled Smart Extract pattern. Cheap to clone.
#[derive(Clone, Debug)]
pub struct Extractor(Kind);

#[derive(Clone, Debug)]
enum Kind {
    Date,
    /// The token is capture group 1 when the regex has one, else the whole match.
    Regex {
        regex: Regex,
        bound: Bound,
        /// Skip matches that are dates Reformat Date recognizes (`09.01.2024` is no version),
        /// unless they start with `v`.
        not_dates: bool,
    },
}

/// What may not touch a built-in match on either side, so `S01E02` is not found inside
/// `XS01E02` and `2024` not inside `120245`.
#[derive(Clone, Copy, Debug)]
enum Bound {
    None,
    Digit,
    Alnum,
}

impl Extractor {
    /// A built-in pattern. `None` for [`SmartPattern::Custom`], which needs [`Extractor::custom`].
    pub fn builtin(pattern: SmartPattern) -> Option<Self> {
        static EPISODE: OnceLock<Regex> = OnceLock::new();
        static TRACK: OnceLock<Regex> = OnceLock::new();
        static VERSION: OnceLock<Regex> = OnceLock::new();
        static RESOLUTION: OnceLock<Regex> = OnceLock::new();
        static COUNTER: OnceLock<Regex> = OnceLock::new();
        static YEAR: OnceLock<Regex> = OnceLock::new();
        let make = |cell: &'static OnceLock<Regex>, source: &str, bound| {
            let regex = cell
                .get_or_init(|| Regex::new(source).expect("built-in patterns compile"))
                .clone();
            let not_dates = pattern == SmartPattern::Version;
            Some(Self(Kind::Regex {
                regex,
                bound,
                not_dates,
            }))
        };
        match pattern {
            SmartPattern::Date => Some(Self(Kind::Date)),
            SmartPattern::Episode => make(
                &EPISODE,
                r"(?i)s[0-9]{1,2}e[0-9]{1,3}|[0-9]{1,2}x[0-9]{2,3}",
                Bound::Alnum,
            ),
            SmartPattern::Track => make(&TRACK, r"^(?i:track)?[ _-]?([0-9]{1,3})", Bound::Digit),
            SmartPattern::Version => make(
                &VERSION,
                r"v?[0-9]+\.[0-9]+(?:\.[0-9]+)*(?:-[0-9A-Za-z]+(?:\.[0-9A-Za-z]+)*)?",
                Bound::Alnum,
            ),
            SmartPattern::Resolution => make(&RESOLUTION, r"(?i)[0-9]{3,4}p|[48]k", Bound::Alnum),
            SmartPattern::Counter => make(
                &COUNTER,
                r"(?i)(?:IMG|DSCN|DSCF|DSC|PXL|MVI|VID|GOPR|DJI)[_-]?([0-9]{3,})",
                Bound::Alnum,
            ),
            SmartPattern::Year => make(&YEAR, r"(?:19|20)[0-9]{2}", Bound::Digit),
            SmartPattern::Custom => None,
        }
    }

    /// A user pattern in `regex` crate syntax.
    pub fn custom(source: &str) -> Result<Self, regex::Error> {
        Ok(Self(Kind::Regex {
            regex: Regex::new(source)?,
            bound: Bound::None,
            not_dates: false,
        }))
    }

    /// The first or last token in `text`.
    pub fn extract<'t>(&self, text: &'t str, occurrence: Edge) -> Option<&'t str> {
        match &self.0 {
            Kind::Date => {
                let found = scan_matcher().find(text);
                let pick = match occurrence {
                    Edge::First => found.first(),
                    Edge::Last => found.last(),
                };
                pick.map(|m| &text[m.range.clone()])
            }
            Kind::Regex {
                regex,
                bound,
                not_dates,
            } => {
                let dates = if *not_dates {
                    scan_matcher().find(text)
                } else {
                    Vec::new()
                };
                let mut tokens = tokens(regex, *bound, text).filter(|range| {
                    text[range.clone()].starts_with(['v', 'V'])
                        || !dates.iter().any(|date| {
                            date.range.start < range.end && range.start < date.range.end
                        })
                });
                match occurrence {
                    Edge::First => tokens.next(),
                    Edge::Last => tokens.last(),
                }
                .map(|range| &text[range])
            }
        }
    }
}

/// Token ranges of every bounded match, scanning on after a rejected one.
fn tokens<'r, 't>(
    regex: &'r Regex,
    bound: Bound,
    text: &'t str,
) -> impl Iterator<Item = Range<usize>> + use<'r, 't> {
    let mut at = 0;
    std::iter::from_fn(move || {
        while at <= text.len() {
            let caps = regex.captures_at(text, at)?;
            let whole = caps.get(0)?.range();
            let token = caps.get(1).map_or(whole.clone(), |m| m.range());
            if bounded(text, &whole, bound) {
                at = if whole.is_empty() {
                    next_char(text, whole.end)
                } else {
                    whole.end
                };
                return Some(token);
            }
            at = next_char(text, whole.start);
        }
        None
    })
}

fn next_char(text: &str, at: usize) -> usize {
    at + text[at..].chars().next().map_or(1, char::len_utf8)
}

fn bounded(text: &str, range: &Range<usize>, bound: Bound) -> bool {
    let blocked = |c: Option<char>| match (bound, c) {
        (_, None) | (Bound::None, _) => false,
        (Bound::Digit, Some(c)) => c.is_ascii_digit(),
        (Bound::Alnum, Some(c)) => c.is_alphanumeric(),
    };
    !blocked(text[..range.start].chars().next_back()) && !blocked(text[range.end..].chars().next())
}

/// Infers a custom Smart Extract regex from a selection in one of the sample names.
///
/// `selection` is a byte range in `samples[sample]`. Inside the selection, digit runs become
/// `\d{n}`, or `\d+` when the other samples have other widths, letter runs stay literal, or
/// become `\p{L}+` when the other samples differ there, and other characters stay literal.
/// The character next to the selection on each side anchors the match (`^` and `$` at the
/// ends). The selection becomes capture group 1. Of the candidates, from most to least
/// specific, the first that matches every sample wins, else the one matching the most.
/// Returns `None` for an empty selection or one not on character boundaries.
pub fn infer_pattern(samples: &[&str], sample: usize, selection: Range<usize>) -> Option<String> {
    let name = *samples.get(sample)?;
    if selection.is_empty()
        || selection.end > name.len()
        || !name.is_char_boundary(selection.start)
        || !name.is_char_boundary(selection.end)
    {
        return None;
    }
    let left = match name[..selection.start].chars().next_back() {
        None => "^".to_owned(),
        Some(c) => regex::escape(c.encode_utf8(&mut [0; 4])),
    };
    let right = match name[selection.end..].chars().next() {
        None => "$".to_owned(),
        Some(c) => regex::escape(c.encode_utf8(&mut [0; 4])),
    };
    let runs = runs(&name[selection]);
    let candidates = [(true, true), (true, false), (false, true), (false, false)].map(
        |(literal_letters, fixed_digits)| {
            let mut pattern = format!("{left}(");
            for run in &runs {
                match run {
                    Run::Digits(n) if fixed_digits => pattern.push_str(&format!(r"\d{{{n}}}")),
                    Run::Digits(_) => pattern.push_str(r"\d+"),
                    Run::Letters(text) if literal_letters => pattern.push_str(&regex::escape(text)),
                    Run::Letters(_) => pattern.push_str(r"\p{L}+"),
                    Run::Other(c) => pattern.push_str(&regex::escape(c.encode_utf8(&mut [0; 4]))),
                }
            }
            pattern.push(')');
            pattern.push_str(&right);
            pattern
        },
    );
    let mut best: Option<(usize, String)> = None;
    for candidate in candidates {
        let Ok(regex) = Regex::new(&candidate) else {
            continue;
        };
        let hits = samples.iter().filter(|s| regex.is_match(s)).count();
        if hits == samples.len() {
            return Some(candidate);
        }
        if best.as_ref().is_none_or(|(most, _)| hits > *most) {
            best = Some((hits, candidate));
        }
    }
    best.map(|(_, pattern)| pattern)
}

enum Run<'a> {
    Digits(usize),
    Letters(&'a str),
    Other(char),
}

fn runs(text: &str) -> Vec<Run<'_>> {
    let mut runs = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        let same: fn(char) -> bool = if c.is_ascii_digit() {
            |c| c.is_ascii_digit()
        } else if c.is_alphabetic() {
            char::is_alphabetic
        } else {
            runs.push(Run::Other(c));
            continue;
        };
        let mut end = start + c.len_utf8();
        while let Some(&(at, next)) = chars.peek() {
            if !same(next) {
                break;
            }
            end = at + next.len_utf8();
            chars.next();
        }
        runs.push(if c.is_ascii_digit() {
            Run::Digits(end - start)
        } else {
            Run::Letters(&text[start..end])
        });
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extract(pattern: SmartPattern, text: &str, occurrence: Edge) -> Option<&str> {
        Extractor::builtin(pattern)
            .expect("built-in")
            .extract(text, occurrence)
    }

    #[test]
    fn builtin_patterns() {
        use Edge::{First, Last};
        use SmartPattern::*;
        let table: &[(SmartPattern, &str, Edge, Option<&str>)] = &[
            (Date, "Report 2024-09-01", First, Some("2024-09-01")),
            (Date, "Scan 09.01.2024", First, Some("09.01.2024")),
            (Date, "2024-01-02 to 2024-03-04", Last, Some("2024-03-04")),
            (Date, "Not a date 31.02.2024", First, None),
            (Episode, "Show.Name.S01E02.1080p", First, Some("S01E02")),
            (Episode, "show s1e2 final", First, Some("s1e2")),
            (Episode, "Show 1x04", First, Some("1x04")),
            (Episode, "XS01E02", First, None),
            (Track, "07 - Song", First, Some("07")),
            (Track, "track07 Song Name", First, Some("07")),
            (Track, "1997 Song", First, None),
            (Version, "app v1.2.3 build", First, Some("v1.2.3")),
            (Version, "lib 1.2", First, Some("1.2")),
            (Version, "tool 1.2.3-beta", First, Some("1.2.3-beta")),
            (Version, "Scan 09.01.2024", First, None),
            (Version, "Minutes 12.31.2024 and 01.02.24", Last, None),
            (Version, "Notes 09.01.2024 v1.2", First, Some("v1.2")),
            (Version, "Release v2024.09.01", First, Some("v2024.09.01")),
            (Version, "Build 1.31.2024", First, Some("1.31.2024")),
            (Resolution, "Show.S01E02.1080p.mkv", First, Some("1080p")),
            (Resolution, "Movie 4K HDR", First, Some("4K")),
            (Resolution, "Movie 2160p", First, Some("2160p")),
            (Resolution, "x4k", First, None),
            (Counter, "IMG_1234", First, Some("1234")),
            (Counter, "DSC01234", First, Some("01234")),
            (Counter, "PXL_20240902_101500000", First, Some("20240902")),
            (Year, "Live 1997 remaster", First, Some("1997")),
            (Year, "1997 and 2001", Last, Some("2001")),
            (Year, "Track 120245", First, None),
            (Year, "Caf\u{e9} 2024", First, Some("2024")),
        ];
        for (pattern, text, occurrence, expected) in table {
            assert_eq!(
                extract(*pattern, text, *occurrence),
                *expected,
                "{pattern:?} {text}"
            );
        }
    }

    #[test]
    fn custom_uses_group_one() {
        let e = Extractor::custom(r"_(\d+)").expect("valid");
        assert_eq!(e.extract("IMG_42_7", Edge::Last), Some("7"));
        assert!(Extractor::custom("(").is_err());
    }

    #[test]
    fn pick_by_example() {
        let span = |name: &str, token: &str| {
            let start = name.find(token).expect("token in name");
            start..start + token.len()
        };
        let table: &[(&[&str], &str, &str)] = &[
            (&["IMG_1234", "IMG_0042", "IMG_9999"], "1234", r"_(\d{4})$"),
            (&["IMG_1234 copy", "IMG_77 copy"], "1234", r"_(\d+) "),
            (
                &["Show.Name.S01E02.1080p", "Show.Name.S01E10.720p"],
                "S01E02",
                r"\.(S\d{2}E\d{2})\.",
            ),
            (&["photo-abc-01", "photo-xyz-02"], "abc", r"\-(\p{L}+)\-"),
            (&["Report Q3 2024", "Report Q4 2023"], "Q3", r" (Q\d{1}) "),
            (&["2024-09-01 Meeting"], "2024", r"^(\d{4})\-"),
            (&["Caf\u{e9} 12"], "12", r" (\d{2})$"),
        ];
        for (samples, token, expected) in table {
            let selection = span(samples[0], token);
            assert_eq!(
                infer_pattern(samples, 0, selection).as_deref(),
                Some(*expected),
                "{samples:?}"
            );
            let regex = Regex::new(expected).expect("valid");
            assert_eq!(&regex.captures(samples[0]).expect("matches")[1], *token);
        }
        assert_eq!(infer_pattern(&["abc"], 0, 1..1), None);
        assert_eq!(infer_pattern(&["\u{e9}"], 0, 0..1), None);
    }
}
