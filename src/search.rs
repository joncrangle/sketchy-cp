//! Fuzzy ranking with `neo_frizbee`, the SIMD Smith-Waterman matcher inside fff (`fff-search`).
//!
//! `fff-search` itself is a filesystem indexer (LMDB frecency, git status, a file watcher) whose
//! public search runs over files on disk, so menu titles go straight to its matcher, set up the
//! way fff sets it up: space-separated parts that must all match, smart case, and capitalisation
//! bonuses only when the query has a capital. Typo tolerance is tighter than fff's file default
//! (`len / 4` clamped to 2..=6) because menu titles are a few words, not long paths: none up to
//! four characters, one up to eight, two beyond.

use neo_frizbee::{Config, Matcher, Pattern, Scoring, SortStrategy};

use crate::model::Entry;

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// Index into the entry list searched.
    pub entry: usize,
    pub score: u16,
    /// Matched byte ranges in the entry's title and context, for highlighting.
    pub title_marks: Vec<(usize, usize)>,
    pub context_marks: Vec<(usize, usize)>,
}

/// Rank `candidates` (indices into `entries`) against `query`, best first; ties keep menu order.
pub fn rank(entries: &[Entry], candidates: &[usize], query: &str) -> Vec<Hit> {
    let query = query.trim();
    if query.is_empty() {
        return candidates.iter().map(|&entry| Hit { entry, score: 0, title_marks: Vec::new(), context_marks: Vec::new() }).collect();
    }
    let has_upper = query.chars().any(char::is_uppercase);
    let patterns: Vec<Pattern> = Pattern::parse_query(query)
        .into_iter()
        .map(|p| {
            // 0 typos up to 4 characters, 1 up to 8, then 2.
            let typos = (p.needle.chars().count().saturating_sub(1) / 4).min(2) as u16;
            p.max_typos(Some(typos))
        })
        .collect();
    let config = Config {
        sort: SortStrategy::Unsorted,
        scoring: Scoring {
            capitalization_bonus: if has_upper { 8 } else { 0 },
            matching_case_bonus: if has_upper { 4 } else { 0 },
            ..Default::default()
        },
        ..Default::default()
    };
    let mut matcher = Matcher::from_patterns(&patterns, &config);
    let hays: Vec<&str> = candidates.iter().map(|&i| entries[i].hay.as_str()).collect();
    let mut hits: Vec<Hit> = matcher
        .match_list_indices(&hays)
        .into_iter()
        .map(|m| {
            let entry = candidates[m.index as usize];
            let e = &entries[entry];
            let (title_marks, context_marks) = split_marks(e, &m.indices);
            Hit { entry, score: m.score, title_marks, context_marks }
        })
        .collect();
    hits.sort_by(|a, b| b.score.cmp(&a.score).then(a.entry.cmp(&b.entry)));
    hits
}

/// Turn the matcher's byte positions in `hay` into merged ranges inside `title` and `context`.
type Marks = Vec<(usize, usize)>;

fn split_marks(e: &Entry, indices: &[u32]) -> (Marks, Marks) {
    let hay = e.hay.as_str();
    let mut positions: Vec<usize> = indices.iter().map(|&i| i as usize).filter(|&i| i < hay.len()).collect();
    positions.sort_unstable();
    positions.dedup();
    let ctx = e.context_start();
    let (mut title, mut context) = (Vec::new(), Vec::new());
    for p in positions {
        if !hay.is_char_boundary(p) {
            continue;
        }
        let end = p + hay[p..].chars().next().map_or(1, char::len_utf8);
        let (list, base) = if p < e.title.len() { (&mut title, 0) } else if p >= ctx { (&mut context, ctx) } else { continue };
        let (s, t) = (p - base, end - base);
        match list.last_mut() {
            Some((_, last_end)) if *last_end == s => *last_end = t,
            _ => list.push((s, t)),
        }
    }
    (title, context)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Action, Entry};

    fn menu(path: &[&str], title: &str) -> Entry {
        let path: Vec<String> = path.iter().map(|s| s.to_string()).collect();
        Entry::menu(&path, title, Action::Press(None))
    }

    #[test]
    fn exact_title_words_beat_scattered_letters() {
        let entries = vec![
            menu(&["File"], "New Window"),
            menu(&["View"], "Show Sidebar"),
            menu(&["Window"], "Minimize"),
            menu(&["File"], "New Private Window"),
        ];
        let all: Vec<usize> = (0..entries.len()).collect();
        let hits = rank(&entries, &all, "new win");
        assert!(rank(&entries, &all, "go fold").is_empty(), "short parts allow no typos");
        let titles: Vec<&str> = hits.iter().map(|h| entries[h.entry].title.as_str()).collect();
        assert_eq!(titles.first(), Some(&"New Window"));
        assert!(titles.contains(&"New Private Window"));
        assert!(!titles.contains(&"Show Sidebar"));
    }

    #[test]
    fn marks_land_on_the_matched_characters_in_title_and_context() {
        let entries = vec![menu(&["File", "Export"], "PDF…")];
        let hits = rank(&entries, &[0], "export pdf");
        let h = &hits[0];
        let e = &entries[0];
        let title: String = h.title_marks.iter().map(|&(s, t)| &e.title[s..t]).collect();
        let ctx: String = h.context_marks.iter().map(|&(s, t)| &e.context[s..t]).collect();
        assert_eq!(title, "PDF");
        assert_eq!(ctx.to_lowercase(), "export");
    }

    #[test]
    fn disabled_items_keep_their_rank() {
        let entries = vec![menu(&["Edit"], "Copy").enabled(false), menu(&["Edit"], "Copy Link")];
        let hits = rank(&entries, &[0, 1], "copy");
        assert_eq!(entries[hits[0].entry].title, "Copy", "the palette dims it and selects past it");
    }
}
