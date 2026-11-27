//! Embedded Lucide icon set (ISC license, see assets/LUCIDE-LICENSE).

use std::collections::HashMap;
use std::sync::OnceLock;

static RAW: &str = include_str!("../assets/lucide-icons.tsv");
static ICONS: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();

fn icons() -> &'static HashMap<&'static str, &'static str> {
    ICONS.get_or_init(|| RAW.lines().filter_map(|l| l.split_once('\t')).collect())
}

/// Inner SVG markup of an icon drawn in a 24×24 box.
pub fn get(name: &str) -> Option<&'static str> {
    let key = name.trim().to_ascii_lowercase().replace([' ', '_'], "-");
    icons().get(key.as_str()).copied()
}

pub fn search(query: &str, limit: usize) -> Vec<&'static str> {
    let words: Vec<String> = query
        .to_ascii_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let mut hits: Vec<(usize, &'static str)> = icons()
        .keys()
        .filter_map(|name| {
            let score = words.iter().filter(|w| name.contains(w.as_str())).count();
            // `then`, not `then_some`: the score is only computed for a match (no underflow).
            (score > 0).then(|| (score * 100 - name.len().min(99), *name))
        })
        .collect();
    hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
    hits.into_iter().take(limit).map(|(_, n)| n).collect()
}

pub fn count() -> usize {
    icons().len()
}
