use crate::{
    ArtifactInstance, AtlasRetrievalService, JournalPageSearch, RecordScope, RetrievalMode,
    SearchError,
};
use atlas_domain::{QueryPredicate, SearchContentScope, normalize_record_name};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::{Bound, Range},
    sync::{Arc, Mutex, OnceLock},
};

use unicode_normalization::char::is_combining_mark;

mod phrases;

const MAX_NAMES: u32 = 50_000;
const MAX_QUERY_BYTES: usize = 256;
const MAX_WORDS: usize = 24;
const MAX_ALTERNATIVES: usize = 3;
const MAX_WORD_CANDIDATES: usize = 12;
const MAX_TITLE_ELIGIBILITY_CHECKS: usize = 16;
const MAX_COMPARISONS: usize = 160_000;

pub struct SearchRecoveryRequest<'a> {
    pub text: &'a str,
    pub filter: Option<&'a QueryPredicate>,
    pub mode: RetrievalMode,
    pub content_scope: SearchContentScope,
    pub journal_pages: JournalPageSearch,
}

pub enum SearchRecovery {
    ClearFilters,
    Spelling(Vec<String>),
}

/// Shared by requests to one service. No SQLite reader is retained here.
#[derive(Default)]
pub struct SearchRecoveryVocabulary(Mutex<Option<(ArtifactInstance, Arc<Vocabulary>)>>);

struct Vocabulary {
    names: BTreeMap<usize, Vec<Name>>,
    words: Words,
}

struct Name {
    label: String,
    normalized: String,
    words: Vec<String>,
    letters: usize,
}

#[derive(Default)]
struct Words {
    by_length: BTreeMap<usize, BTreeSet<Arc<str>>>,
    by_suffix: BTreeMap<(usize, [char; 2]), Vec<Arc<str>>>,
}

impl Words {
    fn insert(&mut self, word: &str) {
        let length = word.chars().count();
        let forms = self.by_length.entry(length).or_default();
        if forms.contains(word) {
            return;
        }
        let form = Arc::<str>::from(word);
        forms.insert(form.clone());
        if let Some(suffix) = last_two(word) {
            self.by_suffix
                .entry((length, suffix))
                .or_default()
                .push(form);
        }
    }

    fn contains(&self, word: &str) -> bool {
        self.by_length
            .get(&word.chars().count())
            .is_some_and(|words| words.contains(word))
    }

    fn nearby<'a>(&'a self, word: &str) -> impl Iterator<Item = &'a str> {
        let length = word.chars().count();
        let prefix_end = word.char_indices().nth(2).map_or(word.len(), |(i, _)| i);
        let prefix = &word[..prefix_end];
        let suffix = last_two(word);
        self.by_length
            .range(length.saturating_sub(1).max(4)..=length + 1)
            .flat_map(move |(&size, forms)| {
                // At length five or above, one edit must preserve the first
                // two or the last two characters. Shorter words can change both.
                let use_edges = size.min(length) >= 5;
                let start = if use_edges { prefix } else { "" };
                let prefix_matches = forms
                    .range::<str, _>((Bound::Included(start), Bound::Unbounded))
                    .map(Arc::as_ref)
                    .take_while(move |form| form.starts_with(start));
                let suffix_matches = suffix
                    .filter(|_| use_edges)
                    .and_then(|suffix| self.by_suffix.get(&(size, suffix)))
                    .into_iter()
                    .flatten()
                    .map(Arc::as_ref)
                    .filter(move |form| !form.starts_with(start));
                prefix_matches.chain(suffix_matches)
            })
    }
}

fn last_two(word: &str) -> Option<[char; 2]> {
    let mut letters = word.chars().rev();
    let last = letters.next()?;
    Some([letters.next()?, last])
}

#[derive(Default)]
struct WordSources {
    english: bool,
    atlas: bool,
}

fn word_candidates<'a>(
    original: &str,
    atlas: &'a Words,
    english: &'a Words,
    budget: &mut Budget<'_>,
) -> Result<BTreeMap<&'a str, WordSources>, SearchError> {
    let mut candidates = BTreeMap::<&str, WordSources>::new();
    // Each spelling shared by both vocabularies is verified only once.
    for form in english.nearby(original) {
        if !budget.step()? {
            break;
        }
        if one_typo(original, form) {
            candidates.insert(
                form,
                WordSources {
                    english: true,
                    atlas: atlas.contains(form),
                },
            );
            if candidates.len() > MAX_WORD_CANDIDATES {
                return Ok(candidates);
            }
        }
    }
    for form in atlas
        .nearby(original)
        .filter(|form| !english.contains(form))
    {
        if !budget.step()? {
            break;
        }
        if one_typo(original, form) {
            candidates.insert(
                form,
                WordSources {
                    english: false,
                    atlas: true,
                },
            );
            if candidates.len() > MAX_WORD_CANDIDATES {
                break;
            }
        }
    }
    Ok(candidates)
}

fn english_typo(original: &str, candidate: &str) -> bool {
    if adjacent_swap(original, candidate) {
        return true;
    }
    if let Some(rest) = candidate.strip_prefix(original) {
        // Appending a different final letter also looks like completing shorthand.
        return rest.chars().next_back() == original.chars().next_back();
    }
    let length = original.chars().count();
    let candidate_length = candidate.chars().count();
    if length.min(candidate_length) >= 5 {
        return true;
    }
    if length == candidate_length {
        return false;
    }
    let (longer, shorter) = if length > candidate_length {
        (original, candidate)
    } else {
        (candidate, original)
    };
    if let Some(extra) = longer.strip_prefix(shorter) {
        extra.chars().next() == shorter.chars().next_back()
    } else if let Some(extra) = longer.strip_suffix(shorter) {
        extra.chars().next() == shorter.chars().next()
    } else {
        true
    }
}

fn adjacent_swap(original: &str, candidate: &str) -> bool {
    let mut pairs = original.chars().zip(candidate.chars());
    let Some((first, swapped)) = pairs.find(|(left, right)| left != right) else {
        return false;
    };
    first.is_alphabetic()
        && swapped.is_alphabetic()
        && !is_combining_mark(first)
        && !is_combining_mark(swapped)
        && pairs.next() == Some((swapped, first))
        && pairs.all(|(left, right)| left == right)
        && original.chars().count() == candidate.chars().count()
}

#[derive(Debug, Eq, Ord, PartialEq, PartialOrd)]
enum TypoShape {
    SwapOrRepeatedLetter,
    InsertionOrDeletion,
    Substitution,
}

// Candidates have already passed the single-edit check.
fn typo_shape(original: &str, candidate: &str) -> TypoShape {
    use std::cmp::Ordering;
    let (longer, shorter) = match original.chars().count().cmp(&candidate.chars().count()) {
        Ordering::Equal => {
            return if adjacent_swap(original, candidate) {
                TypoShape::SwapOrRepeatedLetter
            } else {
                TypoShape::Substitution
            };
        }
        Ordering::Greater => (original, candidate),
        Ordering::Less => (candidate, original),
    };
    let mut letters = shorter.chars();
    if let Some((offset, extra)) = longer
        .char_indices()
        .find(|&(_, letter)| letters.next() != Some(letter))
        && (longer[..offset].ends_with(extra)
            || longer[offset + extra.len_utf8()..].starts_with(extra))
    {
        return TypoShape::SwapOrRepeatedLetter;
    }
    TypoShape::InsertionOrDeletion
}

struct Budget<'a> {
    remaining: usize,
    cancelled: &'a dyn Fn() -> bool,
}

impl Budget<'_> {
    fn step(&mut self) -> Result<bool, SearchError> {
        if self.remaining.is_multiple_of(256) && (self.cancelled)() {
            return Err(SearchError::operation_cancelled());
        }
        if self.remaining == 0 {
            return Ok(false);
        }
        self.remaining -= 1;
        Ok(true)
    }
}

#[derive(Debug)]
struct Word {
    span: Range<usize>,
    normalized: String,
    protected: bool,
}

fn word_character(c: char) -> bool {
    c.is_alphanumeric() || is_combining_mark(c) || matches!(c, '\'' | '’' | '-')
}

fn words(text: &str) -> Vec<Word> {
    let mut result = Vec::new();
    let mut start = None;
    let mut quoted = false;
    for (end, c) in text.char_indices().chain([(text.len(), ' ')]) {
        if word_character(c) {
            start.get_or_insert(end);
        } else if let Some(begin) = start.take() {
            let token = &text[begin..end];
            result.push(Word {
                span: begin..end,
                normalized: normalize_record_name(token),
                protected: quoted
                    || !token.starts_with(char::is_alphabetic)
                    || !token
                        .chars()
                        .all(|c| c.is_alphabetic() || is_combining_mark(c)),
            });
        }
        match c {
            '"' => quoted = !quoted,
            '“' => quoted = true,
            '”' => quoted = false,
            _ => {}
        }
    }
    result
}

fn one_typo(original: &str, candidate: &str) -> bool {
    let len = original.chars().count();
    let other_len = candidate.chars().count();
    if len.abs_diff(other_len) > 1 || original == candidate {
        return false;
    }
    if len.min(other_len) >= 5 {
        // One edit cannot change both ends of words of this length.
        let prefix = original
            .char_indices()
            .nth(2)
            .map_or(original.len(), |(i, _)| i);
        let suffix = original.char_indices().rev().nth(1).map_or(0, |(i, _)| i);
        if !candidate.starts_with(&original[..prefix]) && !candidate.ends_with(&original[suffix..])
        {
            return false;
        }
    }
    strsim::osa_distance(original, candidate) == 1
}

fn english_words() -> &'static Words {
    static ENGLISH: OnceLock<Words> = OnceLock::new();
    ENGLISH.get_or_init(|| {
        let mut vocabulary = Words::default();
        for word in include_str!("../english-word-list/words.txt").lines() {
            vocabulary.insert(word);
        }
        vocabulary
    })
}

impl SearchRecoveryVocabulary {
    fn get(
        &self,
        retrieval: &AtlasRetrievalService,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<Arc<Vocabulary>>, SearchError> {
        let instance = retrieval.artifact_instance();
        if let Some(vocabulary) = self.0.lock().ok().and_then(|current| {
            current
                .as_ref()
                .filter(|(key, _)| key == instance)
                .map(|(_, v)| v.clone())
        }) {
            return Ok(Some(vocabulary));
        }
        let labels = retrieval.index.search_spelling_names(MAX_NAMES + 1)?;
        if labels.len() > MAX_NAMES as usize {
            return Ok(None);
        }
        let mut vocabulary = Vocabulary {
            names: BTreeMap::new(),
            words: Words::default(),
        };
        for (index, label) in labels.into_iter().enumerate() {
            if index.is_multiple_of(256) && cancelled() {
                return Err(SearchError::operation_cancelled());
            }
            let normalized = normalize_record_name(&label);
            let tokens: Vec<_> = words(&label)
                .into_iter()
                .map(|word| word.normalized)
                .collect();
            for token in &tokens {
                vocabulary.words.insert(token);
            }
            if !tokens.is_empty() && label.len() <= MAX_QUERY_BYTES {
                vocabulary
                    .names
                    .entry(tokens.len())
                    .or_default()
                    .push(Name {
                        label,
                        letters: letter_count(&normalized),
                        normalized,
                        words: tokens,
                    });
            }
        }
        for (identifier, label) in &retrieval.artifact_context().used_trait_labels {
            for token in words(identifier).into_iter().chain(words(label)) {
                vocabulary.words.insert(&token.normalized);
            }
        }
        let vocabulary = Arc::new(vocabulary);
        if let Ok(mut slot) = self.0.lock()
            && slot.as_ref().is_none_or(|(key, _)| {
                key.workspace_key() != instance.workspace_key()
                    || key.reference_revision() <= instance.reference_revision()
            })
        {
            *slot = Some((instance.clone(), vocabulary.clone()));
        }
        Ok(Some(vocabulary))
    }
}

fn substitute(text: &str, edits: &[(Range<usize>, &str)]) -> String {
    let mut edited = String::with_capacity(text.len());
    let mut from = 0;
    for (span, replacement) in edits {
        edited.push_str(&text[from..span.start]);
        edited.push_str(replacement);
        from = span.end;
    }
    edited.push_str(&text[from..]);
    edited
}

fn known(word: &Word, vocabulary: &Words, english: Option<&Words>) -> bool {
    word.protected
        || vocabulary.contains(&word.normalized)
        || english.is_some_and(|dictionary| dictionary.contains(&word.normalized))
}

fn letter_count(text: &str) -> usize {
    text.chars().filter(|c| c.is_alphabetic()).count()
}

fn title_edits(
    text: &str,
    tokens: &[Word],
    recognized: &[bool],
    name: &Name,
    limit: usize,
) -> Option<usize> {
    if limit == 0 {
        return None;
    }
    let mut edits = Vec::new();
    for ((word, recognized), candidate) in tokens.iter().zip(recognized).zip(&name.words) {
        if word.normalized == *candidate {
            continue;
        }
        if edits.len() == limit
            || word.protected
            || !candidate
                .chars()
                .all(|c| c.is_alphabetic() || is_combining_mark(c))
            || if *recognized {
                !adjacent_swap(&word.normalized, candidate)
            } else {
                !one_typo(&word.normalized, candidate)
            }
        {
            return None;
        }
        edits.push((word.span.clone(), candidate.as_str()));
    }
    (!edits.is_empty() && normalize_record_name(&substitute(text, &edits)) == name.normalized)
        .then_some(edits.len())
}

impl AtlasRetrievalService {
    pub fn search_recovery(
        &self,
        request: SearchRecoveryRequest<'_>,
        cache: &SearchRecoveryVocabulary,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<SearchRecovery>, SearchError> {
        let text = request.text.trim();
        if text.is_empty()
            || text.len() > MAX_QUERY_BYTES
            || (!text.contains(char::is_whitespace)
                && text
                    .split_once(':')
                    .is_some_and(|(pack, id)| !pack.is_empty() && !id.is_empty()))
        {
            return Ok(None);
        }
        let eligible = self.predicate(request.filter)?;
        let journal_pages =
            if request.mode.uses_fts() && request.content_scope == SearchContentScope::All {
                request.journal_pages
            } else {
                JournalPageSearch::Disabled
            };
        if !self.resolve_search_name(text, request.filter)?.is_empty()
            || !self
                .journal_search_hits(journal_pages, text, &eligible, RecordScope::All)?
                .is_empty()
        {
            return Ok(None);
        }
        if request.filter.is_some() && !self.resolve_search_name(text, None)?.is_empty() {
            return Ok(Some(SearchRecovery::ClearFilters));
        }
        let tokens = words(text);
        if tokens.is_empty() || tokens.len() > MAX_WORDS || cancelled() {
            return Ok(None);
        }
        let Some(vocabulary) = cache.get(self, cancelled)? else {
            return Ok(None);
        };
        let locale = &self.artifact_context().indexing_locale;
        let english = (locale == "en" || locale.starts_with("en-")).then(english_words);
        let mut budget = Budget {
            remaining: MAX_COMPARISONS,
            cancelled,
        };
        let recognized: Vec<_> = tokens
            .iter()
            .map(|word| known(word, &vocabulary.words, english))
            .collect();
        if let Some(names) = vocabulary.names.get(&tokens.len()) {
            let query_letters = letter_count(&normalize_record_name(text));
            let mut nearest = BTreeMap::<&str, &str>::new();
            let mut fewest_edits = tokens.len();
            for name in names {
                if !budget.step()? {
                    return Ok(None);
                }
                let edit_limit = (query_letters.min(name.letters) / 4).min(fewest_edits);
                if let Some(edits) = title_edits(text, &tokens, &recognized, name, edit_limit) {
                    if edits < fewest_edits {
                        nearest.clear();
                        fewest_edits = edits;
                    }
                    nearest.entry(&name.normalized).or_insert(&name.label);
                }
            }
            if !nearest.is_empty() {
                // Exact eligibility checks are database reads, separate from text comparisons.
                if nearest.len() > MAX_TITLE_ELIGIBILITY_CHECKS {
                    return Ok(None);
                }
                let mut queries = Vec::new();
                for label in nearest.into_values() {
                    if !budget.step()? {
                        return Ok(None);
                    }
                    if !self.resolve_search_name(label, request.filter)?.is_empty() {
                        queries.push(label.to_owned());
                        if queries.len() > MAX_ALTERNATIVES {
                            return Ok(None);
                        }
                    }
                }
                // An excluded nearest title can still be what the user meant.
                return Ok((!queries.is_empty()).then_some(SearchRecovery::Spelling(queries)));
            }
        }
        let Some(english) = english else {
            return Ok(None);
        };
        let mut options = Vec::new();
        for (word_index, (word, &recognized)) in tokens.iter().zip(&recognized).enumerate() {
            if recognized || word.normalized.chars().count() < 4 {
                continue;
            }
            let candidates =
                word_candidates(&word.normalized, &vocabulary.words, english, &mut budget)?;
            if budget.remaining == 0 {
                return Ok(None);
            }
            if candidates.len() > MAX_WORD_CANDIDATES {
                continue;
            }
            let mut choices = Vec::new();
            for (candidate, sources) in candidates {
                if (sources.english && english_typo(&word.normalized, candidate))
                    || (sources.atlas
                        && self.index.has_literal_search_match(
                            candidate,
                            &eligible,
                            request.content_scope,
                        )?)
                {
                    choices.push(candidate);
                }
            }
            if !choices.is_empty() && choices.len() <= MAX_ALTERNATIVES {
                options.push((word_index, choices));
            }
        }
        let mut ambiguous_words = options.iter().filter(|(_, choices)| choices.len() > 1);
        let ambiguous = ambiguous_words
            .next()
            .filter(|_| ambiguous_words.next().is_none());
        let count = ambiguous.map_or(1, |(_, choices)| choices.len());
        let mut queries = Vec::with_capacity(count);
        for index in 0..count {
            let edits: Vec<_> = options
                .iter()
                .filter_map(|(word_index, choices)| {
                    let choice = if choices.len() == 1 {
                        choices[0]
                    } else if ambiguous.is_some() {
                        choices[index]
                    } else {
                        return None;
                    };
                    Some((tokens[*word_index].span.clone(), choice))
                })
                .collect();
            if edits.is_empty() {
                continue;
            }
            let corrected = substitute(text, &edits);
            if request.mode != RetrievalMode::Fts
                || self.index.has_literal_search_match(
                    &corrected,
                    &eligible,
                    request.content_scope,
                )?
                || !self
                    .journal_search_hits(journal_pages, &corrected, &eligible, RecordScope::All)?
                    .is_empty()
            {
                queries.push((index, corrected));
            }
        }
        if queries.len() > 1
            && let Some((word_index, choices)) = ambiguous
        {
            let word_index = *word_index;
            let word = &tokens[word_index];
            let original = &word.normalized;
            queries.sort_by_key(|(index, _)| typo_shape(original, choices[*index]));
            let trusted_neighbor = |index: usize| {
                let neighbor = tokens.get(index)?;
                let between = if index < word_index {
                    neighbor.span.end..word.span.start
                } else {
                    word.span.end..neighbor.span.start
                };
                if neighbor.protected || !text[between].chars().all(char::is_whitespace) {
                    return None;
                }
                if recognized[index] {
                    return Some(neighbor.normalized.as_str());
                }
                options.iter().find_map(|(position, choices)| {
                    if *position == index
                        && let [only] = choices[..]
                    {
                        Some(only)
                    } else {
                        None
                    }
                })
            };
            let previous = word_index.checked_sub(1).and_then(trusted_neighbor);
            let next = trusted_neighbor(word_index + 1);
            if previous.is_some() || next.is_some() {
                let spellings: Vec<_> = queries.iter().map(|(index, _)| choices[*index]).collect();
                if let Some(winner) = phrases::preferred_spelling(&spellings, previous, next) {
                    queries[..=winner].rotate_right(1);
                }
            }
        }
        let queries: Vec<_> = queries.into_iter().map(|(_, query)| query).collect();
        Ok((!queries.is_empty()).then_some(SearchRecovery::Spelling(queries)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_letters_and_swaps_rank_before_other_edits() {
        let repeat_or_swap = TypoShape::SwapOrRepeatedLetter;
        assert_eq!(typo_shape("prety", "pretty"), repeat_or_swap);
        assert_eq!(typo_shape("prettty", "pretty"), repeat_or_swap);
        assert_eq!(typo_shape("prety", "perty"), repeat_or_swap);
        assert!(typo_shape("prety", "prey") < typo_shape("prety", "piety"));
    }

    #[test]
    fn whole_titles_get_one_edit_per_four_letters() {
        for (query, target, expected) in [
            ("Fye", "Fey", None),
            ("Faer", "Fear", Some(1)),
            ("Hnut Pey", "Hunt Epy", None),
            ("Hnut Pery", "Hunt Pry", None),
            ("Hnut Pery", "Hunt Prey", Some(2)),
            ("Hnut-Prey", "Hunt-Prey", None),
            ("“Faer”", "Fear", None),
        ] {
            let normalized = normalize_record_name(target);
            let name = Name {
                label: target.to_owned(),
                letters: letter_count(&normalized),
                normalized,
                words: words(target)
                    .into_iter()
                    .map(|word| word.normalized)
                    .collect(),
            };
            let tokens = words(query);
            let limit = letter_count(&normalize_record_name(query)).min(name.letters) / 4;
            assert_eq!(
                title_edits(query, &tokens, &vec![false; tokens.len()], &name, limit),
                expected,
                "{query} → {target}",
            );
        }
    }

    #[test]
    fn recognized_title_words_can_only_swap_adjacent_letters() {
        assert!(adjacent_swap("blot", "bolt"));
        assert!(!adjacent_swap("ball", "bolt"));
        assert!(!adjacent_swap("aq\u{301}vex", "aqv\u{301}ex"));
        assert!(!adjacent_swap("aq\u{345}vex", "aqv\u{345}ex"));
    }
}
