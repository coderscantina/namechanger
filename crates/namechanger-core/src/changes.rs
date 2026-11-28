//! Changes compiled once per rule list and applied to a part's text, the stem or the
//! extension. Lengths and indices count grapheme clusters.

use std::borrow::Cow;

use regex::{NoExpand, Regex, RegexBuilder};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use unicode_segmentation::UnicodeSegmentation;

use crate::datefmt::{DateFormat, Locale};
use crate::dates::DateMatcher;
use crate::rules::{
    ChangeKind, Edge, InsertAt, MoveSelect, MoveTo, Occurrence, RemoveCharacters, TextCase,
};
use crate::text;

/// Why a change cannot be compiled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Invalid {
    Regex(String),
    /// A parameter its mode needs is missing, by preset key.
    Missing(&'static str),
}

#[derive(Clone, Debug)]
pub(crate) enum Op {
    Find {
        find: String,
        replace: String,
        occurrence: Occurrence,
        /// Set for case-insensitive search.
        regex: Option<Regex>,
    },
    Regex {
        regex: Regex,
        replace: String,
    },
    Insert {
        text: String,
        at: InsertAt,
        index: i64,
        anchor: String,
    },
    Move {
        select: Selection,
        to: MoveTo,
        index: i64,
    },
    Transform(TextCase),
    Truncate {
        keep: Edge,
        length: usize,
    },
    Remove(RemoveCharacters),
    Date {
        matcher: DateMatcher,
        to: DateFormat,
    },
}

#[derive(Clone, Debug)]
pub(crate) enum Selection {
    Range { from: i64, length: usize },
    Match(String),
    Regex(Regex),
}

impl Op {
    /// `None` for Make unique, which runs over the batch instead.
    pub(crate) fn compile(kind: &ChangeKind) -> Result<Option<Self>, Invalid> {
        let regex = |pattern: &str, case_sensitive: bool| {
            RegexBuilder::new(pattern)
                .case_insensitive(!case_sensitive)
                .build()
                .map_err(|error| Invalid::Regex(error.to_string()))
        };
        Ok(Some(match kind {
            ChangeKind::FindReplace(c) => Op::Find {
                find: c.find.clone(),
                replace: c.replace.clone(),
                occurrence: c.occurrence,
                regex: if c.case_sensitive || c.find.is_empty() {
                    None
                } else {
                    Some(regex(&regex::escape(&c.find), false)?)
                },
            },
            ChangeKind::Regex(c) => Op::Regex {
                regex: regex(&c.pattern, c.case_sensitive)?,
                replace: c.replace.clone(),
            },
            ChangeKind::Insert(c) => Op::Insert {
                text: c.text.clone(),
                at: c.at,
                index: match c.at {
                    InsertAt::Index => c.index.ok_or(Invalid::Missing("index"))?,
                    _ => 0,
                },
                anchor: match c.at {
                    InsertAt::Before | InsertAt::After => {
                        c.match_text.clone().ok_or(Invalid::Missing("match"))?
                    }
                    _ => String::new(),
                },
            },
            ChangeKind::Move(c) => Op::Move {
                select: match c.select {
                    MoveSelect::Range => Selection::Range {
                        from: c.from.unwrap_or(0),
                        length: c.length.ok_or(Invalid::Missing("length"))? as usize,
                    },
                    MoveSelect::Match => {
                        Selection::Match(c.match_text.clone().ok_or(Invalid::Missing("match"))?)
                    }
                    MoveSelect::Regex => Selection::Regex(regex(
                        c.pattern.as_deref().ok_or(Invalid::Missing("pattern"))?,
                        true,
                    )?),
                },
                to: c.to,
                index: match c.to {
                    MoveTo::Index => c.index.ok_or(Invalid::Missing("index"))?,
                    _ => 0,
                },
            },
            ChangeKind::Transform(c) => Op::Transform(c.case),
            ChangeKind::Truncate(c) => Op::Truncate {
                keep: c.keep,
                length: c.length as usize,
            },
            ChangeKind::RemoveCharacters(c) => Op::Remove(c.clone()),
            ChangeKind::Date(c) => {
                let from: Vec<DateFormat> = c.from.iter().map(|f| DateFormat::parse(f)).collect();
                Op::Date {
                    matcher: DateMatcher::new(&from),
                    to: DateFormat::parse(&c.to),
                }
            }
            ChangeKind::MakeUnique => return Ok(None),
        }))
    }

    pub(crate) fn apply<'t>(&self, text: &'t str, locale: Locale) -> Cow<'t, str> {
        match self {
            Op::Find {
                find,
                replace,
                occurrence,
                regex,
            } => find_replace(text, find, replace, *occurrence, regex.as_ref()),
            Op::Regex { regex, replace } => regex.replace_all(text, replace.as_str()),
            Op::Insert {
                text: insert,
                at,
                index,
                anchor,
            } => {
                let at = match at {
                    InsertAt::Start => Some(0),
                    InsertAt::End => Some(text.len()),
                    InsertAt::Index => Some(text::signed_offset(text, *index)),
                    InsertAt::Before => text.find(anchor.as_str()),
                    InsertAt::After => text.find(anchor.as_str()).map(|at| at + anchor.len()),
                };
                match at {
                    Some(at) if !insert.is_empty() => {
                        Cow::Owned([&text[..at], insert, &text[at..]].concat())
                    }
                    _ => Cow::Borrowed(text),
                }
            }
            Op::Move { select, to, index } => move_span(text, select, *to, *index),
            Op::Transform(case) => transform(text, *case),
            Op::Truncate { keep, length } => {
                let total = text::len(text);
                if total <= *length {
                    return Cow::Borrowed(text);
                }
                Cow::Borrowed(match keep {
                    Edge::First => &text[..text::offset(text, *length)],
                    Edge::Last => &text[text::offset(text, total - length)..],
                })
            }
            Op::Remove(switches) => Cow::Owned(remove_characters(text, switches)),
            Op::Date { matcher, to } => {
                let found = matcher.find(text);
                if found.is_empty() {
                    return Cow::Borrowed(text);
                }
                let mut out = String::with_capacity(text.len() + 8);
                let mut last = 0;
                for date in found {
                    out.push_str(&text[last..date.range.start]);
                    to.format(date.date, locale, &mut out);
                    last = date.range.end;
                }
                out.push_str(&text[last..]);
                Cow::Owned(out)
            }
        }
    }
}

fn find_replace<'t>(
    text: &'t str,
    find: &str,
    replace: &str,
    occurrence: Occurrence,
    regex: Option<&Regex>,
) -> Cow<'t, str> {
    if find.is_empty() {
        return Cow::Borrowed(text);
    }
    let span = match (regex, occurrence) {
        (Some(regex), Occurrence::All) => return regex.replace_all(text, NoExpand(replace)),
        (None, Occurrence::All) if text.contains(find) => {
            return Cow::Owned(text.replace(find, replace));
        }
        (None, Occurrence::All) => None,
        (Some(regex), Occurrence::First) => regex.find(text).map(|m| m.range()),
        (Some(regex), Occurrence::Last) => regex.find_iter(text).last().map(|m| m.range()),
        (None, Occurrence::First) => text.find(find).map(|at| at..at + find.len()),
        (None, Occurrence::Last) => text.rfind(find).map(|at| at..at + find.len()),
    };
    match span {
        Some(span) => Cow::Owned([&text[..span.start], replace, &text[span.end..]].concat()),
        None => Cow::Borrowed(text),
    }
}

fn move_span<'t>(text: &'t str, select: &Selection, to: MoveTo, index: i64) -> Cow<'t, str> {
    let span = match select {
        Selection::Range { from, length } => {
            let start = text::signed_offset(text, *from);
            let end = start + text::offset(&text[start..], *length);
            Some(start..end)
        }
        Selection::Match(needle) if !needle.is_empty() => {
            text.find(needle.as_str()).map(|at| at..at + needle.len())
        }
        Selection::Match(_) => None,
        Selection::Regex(regex) => regex.find(text).map(|m| m.range()),
    };
    let Some(span) = span.filter(|span| !span.is_empty()) else {
        return Cow::Borrowed(text);
    };
    let piece = &text[span.clone()];
    let mut rest = String::with_capacity(text.len());
    rest.push_str(&text[..span.start]);
    rest.push_str(&text[span.end..]);
    let at = match to {
        MoveTo::Start => 0,
        MoveTo::End => rest.len(),
        MoveTo::Index => text::signed_offset(&rest, index),
    };
    rest.insert_str(at, piece);
    Cow::Owned(rest)
}

fn transform(text: &str, case: TextCase) -> Cow<'_, str> {
    match case {
        TextCase::Upper if !text.chars().any(char::is_lowercase) => Cow::Borrowed(text),
        TextCase::Lower if !text.chars().any(char::is_uppercase) => Cow::Borrowed(text),
        TextCase::Upper => Cow::Owned(text.to_uppercase()),
        TextCase::Lower => Cow::Owned(text.to_lowercase()),
        TextCase::Capitalize => {
            let mut out = String::with_capacity(text.len());
            for word in text.split_word_bounds() {
                let mut chars = word.chars();
                match chars.next() {
                    Some(first) if first.is_alphanumeric() => {
                        out.extend(first.to_uppercase());
                        if word.is_ascii() {
                            out.extend(chars.map(|c| c.to_ascii_lowercase()));
                        } else {
                            out.push_str(&chars.as_str().to_lowercase());
                        }
                    }
                    _ => out.push_str(word),
                }
            }
            Cow::Owned(out)
        }
    }
}

const OPENING: [char; 4] = ['(', '[', '{', '<'];
const CLOSING: [char; 4] = [')', ']', '}', '>'];

/// Ligatures and letters without a decomposition that `accents` folds.
const FOLDS: [(char, &str); 12] = [
    ('\u{df}', "ss"),
    ('\u{1e9e}', "SS"),
    ('\u{e6}', "ae"),
    ('\u{c6}', "AE"),
    ('\u{153}', "oe"),
    ('\u{152}', "OE"),
    ('\u{f8}', "o"),
    ('\u{d8}', "O"),
    ('\u{142}', "l"),
    ('\u{141}', "L"),
    ('\u{111}', "d"),
    ('\u{110}', "D"),
];

/// Applies the switches in the order accents, brackets, punctuation, spaces. Whitespace runs
/// then collapse to one space and the ends are trimmed.
fn remove_characters(text: &str, switches: &RemoveCharacters) -> String {
    let mut current = Cow::Borrowed(text);
    if switches.accents && !current.is_ascii() {
        let mut out = String::with_capacity(current.len());
        for c in current.nfd().filter(|c| !is_combining_mark(*c)) {
            match FOLDS.iter().find(|(from, _)| *from == c) {
                Some((_, to)) => out.push_str(to),
                None => out.push(c),
            }
        }
        current = Cow::Owned(out.nfc().collect());
    }
    if switches.brackets {
        current = Cow::Owned(remove_brackets(&current, switches.brackets_content));
    }
    if switches.punctuation || switches.spaces {
        current = Cow::Owned(
            current
                .chars()
                .filter(|&c| {
                    !(switches.spaces && c.is_whitespace()
                        || switches.punctuation && is_punctuation(c))
                })
                .collect(),
        );
    }
    let mut out = String::with_capacity(current.len());
    for word in current.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// Unicode general category P, as the regex crate knows it.
fn is_punctuation(c: char) -> bool {
    use std::sync::OnceLock;
    static PUNCTUATION: OnceLock<Regex> = OnceLock::new();
    if c.is_ascii() {
        return c.is_ascii_punctuation()
            && !matches!(c, '$' | '+' | '<' | '=' | '>' | '^' | '`' | '|' | '~');
    }
    let regex = PUNCTUATION.get_or_init(|| Regex::new(r"^\p{P}$").expect("valid"));
    regex.is_match(c.encode_utf8(&mut [0; 4]))
}

/// Removes bracket characters, or with `content` each matched pair with what it encloses.
/// An unmatched bracket is removed on its own.
fn remove_brackets(text: &str, content: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        if let Some(kind) = OPENING.iter().position(|&o| o == c) {
            if content && let Some(end) = matching_close(after, kind) {
                rest = &after[end + 1..];
                continue;
            }
            rest = after;
            continue;
        }
        if !CLOSING.contains(&c) {
            out.push(c);
        }
        rest = after;
    }
    out
}

/// Byte offset of the bracket that closes an opening bracket of `kind`, nesting included.
fn matching_close(text: &str, kind: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (at, c) in text.char_indices() {
        if c == OPENING[kind] {
            depth += 1;
        } else if c == CLOSING[kind] {
            if depth == 0 {
                return Some(at);
            }
            depth -= 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::*;

    fn run(kind: ChangeKind, text: &str) -> String {
        Op::compile(&kind)
            .expect("compiles")
            .expect("not make unique")
            .apply(text, Locale::En)
            .into_owned()
    }

    fn find(find: &str, replace: &str, occurrence: Occurrence, cs: bool) -> ChangeKind {
        ChangeKind::FindReplace(FindReplace {
            find: find.into(),
            replace: replace.into(),
            occurrence,
            case_sensitive: cs,
        })
    }

    const NFD: &str = "Cafe\u{301} cre\u{300}me";
    const FAMILY: &str = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";

    #[test]
    fn find_replace() {
        use Occurrence::*;
        let table = [
            (find("a", "o", All, false), "Banana", "Bonono"),
            (find("A", "o", First, false), "Banana", "Bonana"),
            (find("a", "o", Last, false), "Banana", "Banano"),
            (find("A", "o", All, true), "Banana", "Banana"),
            (find("b", "$1", All, false), "Banana", "$1anana"),
            (find("", "x", All, false), "abc", "abc"),
            (find("e\u{301}", "e", All, true), NFD, "Cafe cre\u{300}me"),
            (
                find("\u{1F389}", "party", First, true),
                "\u{1F389} x",
                "party x",
            ),
            (
                find("CAF\u{c9}", "cafe", All, false),
                "Caf\u{e9} Bar",
                "cafe Bar",
            ),
        ];
        for (kind, input, expected) in table {
            assert_eq!(run(kind.clone(), input), expected, "{kind:?}");
        }
    }

    #[test]
    fn regex_replace() {
        let re = |pattern: &str, replace: &str, cs: bool| {
            ChangeKind::Regex(RegexReplace {
                pattern: pattern.into(),
                replace: replace.into(),
                case_sensitive: cs,
            })
        };
        let table = [
            (
                re(r"(\d+)-(\d+)", "$2-$1", true),
                "a 1-2 b 3-4",
                "a 2-1 b 4-3",
            ),
            (re(r"(?P<y>\d{4})", "[${y}]", true), "x 2024", "x [2024]"),
            (re("img", "pic", false), "IMG_1 img", "pic_1 pic"),
            (re("img", "pic", true), "IMG_1", "IMG_1"),
            (re(r"\p{M}", "", true), NFD, "Cafe creme"),
            (re("\u{1F389}+", "!", true), "a\u{1F389}\u{1F389}b", "a!b"),
        ];
        for (kind, input, expected) in table {
            assert_eq!(run(kind.clone(), input), expected, "{kind:?}");
        }
        let invalid = Op::compile(&re("(", "", true)).expect_err("invalid");
        assert!(matches!(invalid, Invalid::Regex(message) if message.contains("unclosed")));
    }

    #[test]
    fn insert() {
        let ins = |at, index: Option<i64>, anchor: Option<&str>| {
            ChangeKind::Insert(Insert {
                text: "-".into(),
                at,
                index,
                match_text: anchor.map(Into::into),
            })
        };
        use InsertAt::*;
        let table = [
            (ins(Start, None, None), "abc", "-abc"),
            (ins(End, None, None), "abc", "abc-"),
            (ins(Index, Some(1), None), "abc", "a-bc"),
            (ins(Index, Some(-1), None), "abc", "ab-c"),
            (ins(Index, Some(99), None), "abc", "abc-"),
            (ins(Index, Some(-99), None), "abc", "-abc"),
            (ins(Before, None, Some("b")), "abcb", "a-bcb"),
            (ins(After, None, Some("b")), "abcb", "ab-cb"),
            (ins(After, None, Some("z")), "abc", "abc"),
            (ins(Index, Some(4), None), NFD, "Cafe\u{301}- cre\u{300}me"),
            (
                ins(Index, Some(1), None),
                "\u{1F389}\u{1F38A}",
                "\u{1F389}-\u{1F38A}",
            ),
            (
                ins(Index, Some(-1), None),
                &format!("a{FAMILY}"),
                &format!("a-{FAMILY}"),
            ),
        ];
        for (kind, input, expected) in table {
            assert_eq!(run(kind.clone(), input), expected, "{kind:?}");
        }
        assert_eq!(
            Op::compile(&ins(Index, None, None)).expect_err("missing"),
            Invalid::Missing("index")
        );
    }

    #[test]
    fn move_span() {
        let mv = |select, from: Option<i64>, length: Option<u32>, text: Option<&str>, to, index| {
            ChangeKind::Move(Move {
                select,
                from,
                length,
                match_text: (select == MoveSelect::Match).then(|| text.unwrap_or("").into()),
                pattern: (select == MoveSelect::Regex).then(|| text.unwrap_or("").into()),
                to,
                index,
            })
        };
        use MoveSelect::{Match, Range, Regex};
        use MoveTo::{End, Index, Start};
        let table = [
            (
                mv(Range, Some(0), Some(4), None, End, None),
                "2024 Trip",
                " Trip2024",
            ),
            (
                mv(Range, Some(-4), Some(4), None, Start, None),
                "Trip 2024",
                "2024Trip ",
            ),
            (
                mv(Match, None, None, Some("Final "), End, None),
                "Final Report",
                "ReportFinal ",
            ),
            (
                mv(Regex, None, None, Some(r"\d{4}"), Start, None),
                "Trip 2024",
                "2024Trip ",
            ),
            (
                mv(Regex, None, None, Some(r"\d{4}"), Index, Some(1)),
                "ab 2024",
                "a2024b ",
            ),
            (
                mv(Match, None, None, Some("zzz"), Start, None),
                "abc",
                "abc",
            ),
            (mv(Range, Some(2), Some(0), None, Start, None), "abc", "abc"),
            (
                mv(Range, Some(0), Some(1), None, End, None),
                NFD,
                "afe\u{301} cre\u{300}meC",
            ),
            (
                mv(Range, Some(3), Some(1), None, Start, None),
                NFD,
                "e\u{301}Caf cre\u{300}me",
            ),
            (
                mv(Range, Some(0), Some(1), None, End, None),
                &format!("{FAMILY}x"),
                &format!("x{FAMILY}"),
            ),
        ];
        for (kind, input, expected) in table {
            assert_eq!(run(kind.clone(), input), expected, "{kind:?}");
        }
    }

    #[test]
    fn transform() {
        let t = |case| ChangeKind::Transform(Transform { case });
        use TextCase::*;
        let table = [
            (t(Upper), "abc D\u{e9}f", "ABC D\u{c9}F"),
            (t(Lower), "ABC D\u{c9}F", "abc d\u{e9}f"),
            (t(Upper), NFD, "CAFE\u{301} CRE\u{300}ME"),
            (t(Upper), "stra\u{df}e", "STRASSE"),
            (
                t(Capitalize),
                "hELLO wORLD-wide web",
                "Hello World-Wide Web",
            ),
            (
                t(Capitalize),
                "\u{e9}cole \u{e9}t\u{e9}",
                "\u{c9}cole \u{c9}t\u{e9}",
            ),
            (t(Capitalize), "e\u{301}cole", "E\u{301}cole"),
            (
                t(Capitalize),
                "\u{1F389} party time",
                "\u{1F389} Party Time",
            ),
            (t(Capitalize), "IMG_4821 copy", "Img_4821 Copy"),
            (t(Lower), "JPG", "jpg"),
        ];
        for (kind, input, expected) in table {
            assert_eq!(run(kind.clone(), input), expected, "{kind:?}");
        }
    }

    #[test]
    fn truncate() {
        let t = |keep, length| ChangeKind::Truncate(Truncate { keep, length });
        use Edge::*;
        let table = [
            (t(First, 3), "abcdef", "abc"),
            (t(Last, 3), "abcdef", "def"),
            (t(First, 10), "abc", "abc"),
            (t(First, 0), "abc", ""),
            (t(First, 4), NFD, "Cafe\u{301}"),
            (t(Last, 3), NFD, "e\u{300}me"),
            (t(First, 1), &format!("{FAMILY} x"), FAMILY),
        ];
        for (kind, input, expected) in table {
            assert_eq!(run(kind.clone(), input), expected, "{kind:?}");
        }
    }

    #[test]
    fn remove_characters() {
        let r = |accents, punctuation, brackets, spaces, brackets_content| {
            ChangeKind::RemoveCharacters(RemoveCharacters {
                accents,
                punctuation,
                brackets,
                spaces,
                brackets_content,
            })
        };
        let table = [
            (
                r(true, false, false, false, false),
                "Caf\u{e9} Tacvba",
                "Cafe Tacvba",
            ),
            (r(true, false, false, false, false), NFD, "Cafe creme"),
            (
                r(true, false, false, false, false),
                "Gr\u{f6}\u{df}e \u{c6}sop \u{152}uvre",
                "Grosse AEsop OEuvre",
            ),
            (
                r(true, false, false, false, false),
                "\u{d55c}\u{ae00} \u{1F389}",
                "\u{d55c}\u{ae00} \u{1F389}",
            ),
            (
                r(false, true, false, false, false),
                "a - b, c! (d)",
                "a b c d",
            ),
            (
                r(false, true, false, false, false),
                "\u{bf}Qu\u{e9}? \u{ab}x\u{bb}",
                "Qu\u{e9} x",
            ),
            (
                r(false, false, true, false, false),
                "[Draft] Notes (v2)",
                "Draft Notes v2",
            ),
            (
                r(false, false, true, false, true),
                "[Draft] Notes (v2)",
                "Notes",
            ),
            (r(false, false, true, false, true), "a (b (c) d) e", "a e"),
            (r(false, false, true, false, true), "a (b e", "a b e"),
            (r(false, false, true, false, true), "<x> {y} z", "z"),
            (r(false, false, false, true, false), " a b\tc ", "abc"),
            (r(false, false, false, false, false), "  a   b  ", "a b"),
            (
                r(false, false, true, false, true),
                "\u{1F389} (party)",
                "\u{1F389}",
            ),
        ];
        for (kind, input, expected) in table {
            assert_eq!(run(kind.clone(), input), expected, "{kind:?}");
        }
    }

    #[test]
    fn reformat_date() {
        let d = |from: &[&str], to: &str| {
            ChangeKind::Date(ReformatDate {
                from: from.iter().map(|f| f.to_string()).collect(),
                to: to.into(),
            })
        };
        let table = [
            (
                d(&["DD.MM.YYYY"], "YYYY-MM-DD"),
                "Report 09.01.2024",
                "Report 2024-01-09",
            ),
            (
                d(&["MM.DD.YYYY"], "YYYY-MM-DD"),
                "Report 09.01.2024",
                "Report 2024-09-01",
            ),
            (
                d(&["DD.MM.YYYY"], "YYYY-MM-DD"),
                "a 01.02.2024 b 03.04.2025",
                "a 2024-02-01 b 2025-04-03",
            ),
            (
                d(&["DD.MM.YYYY"], "YYYY-MM-DD"),
                "Bad 31.02.2024",
                "Bad 31.02.2024",
            ),
            (
                d(&["D MMM YYYY", "MMM D, YYYY"], "YYYY-MM-DD"),
                "Party Sep 1, 2024",
                "Party 2024-09-01",
            ),
            (
                d(&["D MMMM YYYY"], "D. MMMM YYYY"),
                "Fest 24 Dezember 2024",
                "Fest 24. December 2024",
            ),
            (
                d(&["YYYY-MM"], "MM-YYYY"),
                "Budget 2024-09",
                "Budget 09-2024",
            ),
            (
                d(&["YYYYMMDD"], "YYYY-MM-DD"),
                "Caf\u{e9} 20240901",
                "Caf\u{e9} 2024-09-01",
            ),
        ];
        for (kind, input, expected) in table {
            assert_eq!(run(kind.clone(), input), expected, "{kind:?}");
        }
    }
}
