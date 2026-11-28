//! Grapheme-cluster positions. Every length and index in the rule model counts grapheme
//! clusters, never bytes. ASCII text, the common case, skips segmentation.

use unicode_segmentation::UnicodeSegmentation;

/// Number of grapheme clusters.
pub(crate) fn len(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        text.graphemes(true).count()
    }
}

/// Byte offset of the grapheme `index`, clamped to the end of the text.
pub(crate) fn offset(text: &str, index: usize) -> usize {
    if text.is_ascii() {
        index.min(text.len())
    } else {
        text.grapheme_indices(true)
            .nth(index)
            .map_or(text.len(), |(at, _)| at)
    }
}

/// Byte offset of a signed grapheme index: `n >= 0` is after `n` clusters, `n < 0` counts
/// from the end (`-1` is before the last cluster). Clamped to the text.
pub(crate) fn signed_offset(text: &str, index: i64) -> usize {
    if index >= 0 {
        offset(text, usize::try_from(index).unwrap_or(usize::MAX))
    } else {
        let back = usize::try_from(index.unsigned_abs()).unwrap_or(usize::MAX);
        offset(text, len(text).saturating_sub(back))
    }
}

/// The largest grapheme boundary at or before byte `at`.
pub(crate) fn floor_boundary(text: &str, at: usize) -> usize {
    if text.is_ascii() || at >= text.len() {
        return at.min(text.len());
    }
    let mut last = 0;
    for (start, _) in text.grapheme_indices(true) {
        if start > at {
            break;
        }
        last = start;
    }
    last
}

/// The smallest grapheme boundary at or after byte `at`.
pub(crate) fn ceil_boundary(text: &str, at: usize) -> usize {
    if text.is_ascii() || at >= text.len() {
        return at.min(text.len());
    }
    text.grapheme_indices(true)
        .map(|(start, _)| start)
        .find(|&start| start >= at)
        .unwrap_or(text.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_clusters_not_bytes() {
        assert_eq!(len("Cafe\u{301}"), 4);
        assert_eq!(len("\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467} x"), 3);
        assert_eq!(offset("Cafe\u{301}!", 4), 6);
        assert_eq!(signed_offset("Cafe\u{301}!", -1), 6);
        assert_eq!(signed_offset("abc", -10), 0);
        assert_eq!(signed_offset("abc", 10), 3);
    }

    #[test]
    fn snaps_to_cluster_boundaries() {
        let nfd = "Cafe\u{301}s";
        assert_eq!(floor_boundary(nfd, 4), 3);
        assert_eq!(ceil_boundary(nfd, 4), 6);
    }
}
