//! Fuzzy command matching powered by `nucleo` (`docs/02-architecture.md` §2).

use nucleo::pattern::{CaseMatching, Normalization, Pattern};
use nucleo::{Config, Matcher, Utf32Str};

/// A scored fuzzy match with character indices for highlighting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuzzyMatch {
    pub index: usize,
    pub score: u32,
    pub matched_indices: Vec<u32>,
}

/// Filter and rank `(haystack_title, keywords)` candidates against `query`.
///
/// When `query` is empty or whitespace, returns all candidates in original order
/// with empty highlight indices.
pub fn fuzzy_filter_candidates<'a, I>(query: &str, candidates: I) -> Vec<FuzzyMatch>
where
    I: IntoIterator<Item = (&'a str, &'a [&'a str])>,
{
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return candidates
            .into_iter()
            .enumerate()
            .map(|(index, _)| FuzzyMatch {
                index,
                score: 0,
                matched_indices: Vec::new(),
            })
            .collect();
    }

    let pattern = Pattern::parse(trimmed, CaseMatching::Smart, Normalization::Smart);
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut title_buf = Vec::new();
    let mut kw_buf = Vec::new();
    let mut matches = Vec::new();

    for (index, (title, keywords)) in candidates.into_iter().enumerate() {
        title_buf.clear();
        let mut indices = Vec::new();
        let title_utf32 = Utf32Str::new(title, &mut title_buf);
        let title_score = pattern.indices(title_utf32, &mut matcher, &mut indices);

        let best_score = if let Some(score) = title_score {
            indices.sort_unstable();
            indices.dedup();
            Some(score.saturating_add(20))
        } else {
            let combined = format!("{title} {}", keywords.join(" "));
            kw_buf.clear();
            let combined_utf32 = Utf32Str::new(&combined, &mut kw_buf);
            pattern.score(combined_utf32, &mut matcher)
        };

        if let Some(score) = best_score {
            matches.push(FuzzyMatch {
                index,
                score,
                matched_indices: indices,
            });
        }
    }

    matches.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.index.cmp(&b.index)));
    matches
}

/// Filter and rank arbitrary `items` against `query` using a key extractor.
pub fn fuzzy_filter<T, S, F>(query: &str, items: &[T], key_fn: F) -> Vec<FuzzyMatch>
where
    S: AsRef<str>,
    F: Fn(&T) -> S,
{
    let keys: Vec<S> = items.iter().map(key_fn).collect();
    let empty_kw: &[&str] = &[];
    fuzzy_filter_candidates(query, keys.iter().map(|k| (k.as_ref(), empty_kw)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_title_matches_and_matches_keywords() {
        let items: &[(&str, &[&str])] = &[
            ("Open Appearance Settings", &["theme", "preferences"]),
            ("Show Keyboard Shortcuts", &["keymap", "help"]),
            ("Switch to Changes Workspace", &["staging", "commit"]),
        ];

        let res = fuzzy_filter_candidates("oas", items.iter().copied());
        assert!(!res.is_empty());
        assert_eq!(res[0].index, 0);

        let kw = fuzzy_filter_candidates("keymap", items.iter().copied());
        assert_eq!(kw.len(), 1);
        assert_eq!(kw[0].index, 1);
    }
}
