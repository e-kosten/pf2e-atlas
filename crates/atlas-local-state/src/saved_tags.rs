use std::collections::BTreeSet;

/// Normalize labels attached to a single saved list or encounter.
pub fn normalize_saved_tags(tags: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut normalized = Vec::new();
    for tag in tags {
        let tag = tag.trim();
        if tag.is_empty() {
            continue;
        }
        let key = tag.to_lowercase();
        if seen.insert(key) {
            normalized.push(tag.to_string());
        }
    }
    normalized.sort_by_key(|tag| tag.to_lowercase());
    normalized
}
