use crate::{
    ArtifactInstance, AtlasRetrievalService, JournalPageSearch, RecordScope, RetrievalMode,
    SearchError,
};
use atlas_domain::{QueryPredicate, SearchContentScope, normalize_record_name};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    sync::{Arc, Mutex, OnceLock},
};

use unicode_normalization::char::is_combining_mark;

const MAX_NAMES: u32 = 50_000;
const MAX_QUERY_BYTES: usize = 256;
const MAX_WORDS: usize = 24;
const MAX_ALTERNATIVES: usize = 3;
const MAX_WORD_CANDIDATES: usize = 12;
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
}

#[derive(Default)]
struct Words(BTreeMap<usize, BTreeSet<String>>);

impl Words {
    fn insert(&mut self, word: String) {
        self.0.entry(word.chars().count()).or_default().insert(word);
    }

    fn contains(&self, word: &str) -> bool {
        self.0
            .get(&word.chars().count())
            .is_some_and(|words| words.contains(word))
    }

    fn neighbors<'a>(
        &'a self,
        word: &str,
        min_length: usize,
        max_matches: usize,
        budget: &mut Budget<'_>,
    ) -> Result<Vec<&'a str>, SearchError> {
        let count = word.chars().count();
        let mut matches = Vec::new();
        for candidate in self
            .0
            .range(count.saturating_sub(1).max(min_length)..=count + 1)
            .flat_map(|(_, forms)| forms)
        {
            if !budget.step()? {
                return Ok(vec![]);
            }
            if one_typo(word, candidate) {
                matches.push(candidate.as_str());
                if matches.len() > max_matches {
                    break;
                }
            }
        }
        Ok(matches)
    }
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
    if len.min(other_len) < 4 || len.abs_diff(other_len) > 1 || original == candidate {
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
            vocabulary.insert(word.to_owned());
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
                vocabulary.words.insert(token.clone());
            }
            if !tokens.is_empty() && label.len() <= MAX_QUERY_BYTES {
                vocabulary
                    .names
                    .entry(tokens.len())
                    .or_default()
                    .push(Name {
                        label,
                        normalized,
                        words: tokens,
                    });
            }
        }
        for (identifier, label) in &retrieval.artifact_context().used_trait_labels {
            for token in words(identifier).into_iter().chain(words(label)) {
                vocabulary.words.insert(token.normalized);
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
        let mut queries = Vec::new();
        if let Some(names) = vocabulary.names.get(&tokens.len()) {
            let mut matched_names = BTreeMap::<&str, (usize, &str)>::new();
            for name in names {
                if !budget.step()? {
                    return Ok(None);
                }
                let mut edits = Vec::new();
                for (word, candidate) in tokens.iter().zip(&name.words) {
                    if word.normalized == *candidate {
                        continue;
                    }
                    if known(word, &vocabulary.words, english)
                        || !one_typo(&word.normalized, candidate)
                    {
                        edits.clear();
                        break;
                    }
                    edits.push((word.span.clone(), candidate.as_str()));
                }
                if !edits.is_empty()
                    && normalize_record_name(&substitute(text, &edits)) == name.normalized
                {
                    matched_names.insert(&name.normalized, (edits.len(), &name.label));
                    if matched_names.len() > 16 {
                        return Ok(None);
                    }
                }
            }
            if !matched_names.is_empty() {
                let best = matched_names.values().map(|(count, _)| *count).min();
                for (_, (count, label)) in matched_names {
                    if Some(count) == best
                        && !self.resolve_search_name(label, request.filter)?.is_empty()
                    {
                        queries.push(label.to_owned());
                    }
                    if queries.len() > MAX_ALTERNATIVES {
                        return Ok(None);
                    }
                }
                // A nearby name with no eligible target is not a generic-word typo.
                return Ok((!queries.is_empty()).then_some(SearchRecovery::Spelling(queries)));
            }
        }
        let Some(english) = english else {
            return Ok(None);
        };
        let mut options = Vec::new();
        for word in &tokens {
            if known(word, &vocabulary.words, Some(english)) || word.normalized.chars().count() < 4
            {
                continue;
            }
            let mut candidates = vocabulary.words.neighbors(
                &word.normalized,
                4,
                MAX_WORD_CANDIDATES,
                &mut budget,
            )?;
            if budget.remaining == 0 {
                return Ok(None);
            }
            if candidates.len() > MAX_WORD_CANDIDATES {
                continue;
            }
            if candidates.is_empty() {
                candidates = english.neighbors(&word.normalized, 5, 1, &mut budget)?;
                if budget.remaining == 0 {
                    return Ok(None);
                }
                // Keep English-only guesses to a single close spelling.
                if candidates.len() != 1 {
                    continue;
                }
            } else {
                let supported = candidates.into_iter().filter_map(|candidate| {
                    match self.index.has_literal_search_match(
                        candidate,
                        &eligible,
                        request.content_scope,
                    ) {
                        Ok(true) => Some(Ok(candidate)),
                        Ok(false) => None,
                        Err(error) => Some(Err(error)),
                    }
                });
                candidates = supported.collect::<Result<_, _>>()?;
            }
            if !candidates.is_empty() && candidates.len() <= MAX_ALTERNATIVES {
                options.push((word.span.clone(), candidates));
            }
        }
        let ambiguity = options
            .iter()
            .filter(|(_, choices)| choices.len() > 1)
            .count();
        let count = if ambiguity == 1 {
            options
                .iter()
                .map(|(_, choices)| choices.len())
                .max()
                .unwrap_or(1)
        } else {
            1
        };
        for index in 0..count {
            let edits: Vec<_> = options
                .iter()
                .filter_map(|(span, choices)| {
                    if choices.len() == 1 {
                        Some((span.clone(), choices[0]))
                    } else if ambiguity == 1 {
                        Some((span.clone(), choices[index]))
                    } else {
                        None
                    }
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
                queries.push(corrected);
            }
        }
        Ok((!queries.is_empty()).then_some(SearchRecovery::Spelling(queries)))
    }
}
