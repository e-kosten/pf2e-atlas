//! Input domains are attached to rule roles. A name is presentation only.
use super::*;
pub(in crate::progression::paths) mod eidolon;
pub(in crate::progression) use eidolon::casting_link;
pub(super) mod learning;
mod local;
pub(in crate::progression) mod spells;
pub(super) use local::local_key;
const PAGE: usize = 40;
use selector::{ACCESS, CLASS};

pub(in crate::progression) struct Question {
    pub key: String,
    pub(super) editable: bool,
    label: String,
    limit: usize,
    pub(in crate::progression) values: BTreeMap<String, String>,
    origin: Option<String>,
    pub(super) spell_input: Option<Box<atlas_app_model::ProgressionSpellInputView>>,
    restriction: Option<local::Restriction>,
    // A member repeated under another source is a different answer.
    bound_to: Option<String>,
}
impl Question {
    pub(in crate::progression) fn new(key: &str, label: &str, limit: usize) -> Self {
        Self {
            key: key.into(),
            editable: true,
            label: label.into(),
            limit,
            values: BTreeMap::new(),
            origin: None,
            spell_input: None,
            restriction: None,
            bound_to: None,
        }
    }
    pub(in crate::progression) fn records(
        &mut self,
        reader: &ChoiceProjection<'_>,
        keys: &BTreeSet<RecordKey>,
    ) -> AppServiceResult<()> {
        let summaries = record_summaries(reader, keys)?;
        for key in keys {
            let record = summaries.get(key).ok_or_else(invalid)?;
            self.values.insert(key.to_string(), record_title(record));
        }
        Ok(())
    }
    pub fn view(
        &self,
        answers: &Answers,
        query: &str,
        offset: usize,
    ) -> AppServiceResult<ProgressionInputView> {
        if !offset.is_multiple_of(PAGE) || offset > u32::MAX as usize - PAGE || query.len() > 512 {
            return Err(invalid());
        }
        let query = query.trim().to_lowercase();
        let mut values = self
            .values
            .iter()
            .filter(|(_, name)| name.to_lowercase().contains(&query))
            .collect::<Vec<_>>();
        if offset > 0 && offset >= values.len() {
            return Err(invalid());
        }
        values.sort_by_key(|(id, name)| (name.to_lowercase(), *id));
        let option = |key: &String, title: &String| ProgressionInputOptionView {
            key: key.clone(),
            title: title.clone(),
        };
        let selected = answers
            .get(&self.key)
            .into_iter()
            .flatten()
            .map(|k| option(k, &self.values[k]))
            .collect();
        let options = values
            .iter()
            .skip(offset)
            .take(PAGE)
            .map(|(k, t)| option(k, t))
            .collect();
        Ok(ProgressionInputView {
            toggle: false,
            groups: false,
            key: self.key.clone(),
            label: self.label.clone(),
            placeholder: match self.key.as_str() {
                ACCESS => "Any ancestry",
                CLASS => "Any class",
                "dedication-mind" => "Any conscious mind",
                _ => "Select…",
            }
            .into(),
            total: values.len(),
            multiple: self.limit > 1,
            max_selections: (self.limit > 1).then_some(self.limit),
            options,
            selected,
            origin: self.origin.clone(),
            next_offset: (offset + PAGE < values.len()).then_some(offset + PAGE),
        })
    }
}

pub(super) fn selector_question(
    reader: &ChoiceProjection<'_>,
    domain: &SelectionDomain,
) -> AppServiceResult<Question> {
    let key = selector::role(&domain.mechanism).ok_or_else(invalid)?;
    let mut input = if key == CLASS {
        Question::new(key, "Your class", 1)
    } else {
        Question::new(key, "Ancestry feat access", 64)
    };
    let mut classes = BTreeSet::new();
    for pool in domain.pools.keys() {
        match pool {
            PoolKey::Class(key) => {
                classes.insert(key.clone());
            }
            PoolKey::Ancestry(t) => {
                let mut label = reader.trait_label(t).unwrap_or(t).to_owned();
                if let Some(initial) = label.get_mut(..1) {
                    initial.make_ascii_uppercase()
                }
                input.values.insert(t.clone(), label);
            }
            _ => {}
        }
    }
    input.records(reader, &classes)?;
    if key == ACCESS {
        let sources = domain
            .providers
            .iter()
            .filter(|(_, pools)| pools.len() > 1)
            .map(|(k, _)| k.clone())
            .collect::<BTreeSet<_>>();
        input.records(reader, &sources)?;
        for source in sources {
            if let Some(label) = input.values.get_mut(&source.to_string()) {
                label.push_str(" (heritage)");
            }
        }
        input.limit = input.values.len().max(2);
    }
    Ok(input)
}

pub(super) fn questions(
    reader: &ChoiceProjection<'_>,
    owner: &RecordKey,
    domains: &[SelectionDomain],
    receipts: &contributions::Receipts,
    path: &Path,
) -> AppServiceResult<Vec<Question>> {
    let mut questions = vec![];
    // Older record visits can carry a previously supplied filter. Check
    // its values here, then expose it only on the named choice.
    for domain in domains {
        if selector::role(&domain.mechanism).is_some_and(|role| path.answers.contains_key(role)) {
            questions.push(selector_question(reader, domain)?);
        }
    }
    if matches!(path.target, ProgressionSubject::Record { .. }) {
        spells::questions(reader, owner, &path.answers, &mut questions)?;
        if let Some(choice) = &reader.skill_choice {
            questions.push(choice.question());
        }
        for route in reader.catalog.from_provider(owner) {
            if route.decision.choice.is_none()
                && let Some(question) = local::question(reader, route)?
            {
                questions.push(question);
            }
        }
    }
    contributions::questions(reader, receipts, &path.answers, &mut questions)?;
    Ok(questions)
}

pub(in crate::progression) fn validate(
    questions: &[Question],
    answers: &Answers,
) -> AppServiceResult<()> {
    for (input, values) in answers {
        let question = questions
            .iter()
            .find(|q| q.key == *input)
            .ok_or_else(invalid)?;
        if values.is_empty()
            || values.len() > question.limit
            || values.iter().any(|key| !question.values.contains_key(key))
        {
            return Err(invalid());
        }
    }
    Ok(())
}
pub(in crate::progression) fn apply(
    edit: &ProgressionInputEdit,
    questions: &[Question],
    answers: &mut Answers,
) -> AppServiceResult<()> {
    use ProgressionInputOperation::*;
    let question = questions
        .iter()
        .find(|q| q.editable && q.key == edit.input)
        .ok_or_else(invalid)?;
    let key = &question.key;
    let value = edit.value.as_ref();
    if value.is_some_and(|v| !question.values.contains_key(v)) {
        return Err(invalid());
    }
    match (edit.operation, value) {
        (Set, Some(v)) if question.limit == 1 => {
            answers.insert(key.clone(), BTreeSet::from([v.clone()]));
        }
        (Add, Some(v)) if question.limit > 1 => {
            let values = answers.entry(key.clone()).or_default();
            if values.len() >= question.limit || !values.insert(v.clone()) {
                return Err(invalid());
            }
        }
        (Remove, Some(v)) if question.limit > 1 => {
            let values = answers.get_mut(key).ok_or_else(invalid)?;
            if !values.remove(v) {
                return Err(invalid());
            }
            if values.is_empty() {
                answers.remove(key);
            }
        }
        (Clear, None) if answers.remove(key).is_some() => {}
        _ => return Err(invalid()),
    }
    Ok(())
}

pub(super) fn reconcile(
    previous: &[Question],
    current: &[Question],
    answers: &mut Answers,
    cleared: &mut Vec<String>,
) {
    answers.retain(|key, values| {
        let binding = previous
            .iter()
            .find(|q| q.key == *key)
            .and_then(|q| q.bound_to.as_ref());
        let now = current
            .iter()
            .find(|q| q.key == *key && q.bound_to.as_ref() == binding);
        // When an earlier answer lowers the permitted count, no subset
        // can be picked on the caller’s behalf.
        let now = now.filter(|q| values.len() <= q.limit);
        values.retain(|v| {
            if now.is_some_and(|q| q.values.contains_key(v)) {
                return true;
            }
            if let Some(title) = previous
                .iter()
                .find(|q| q.key == *key)
                .and_then(|q| q.values.get(v))
            {
                cleared.push(title.clone())
            }
            false
        });
        !values.is_empty()
    });
}

pub(super) fn restrict(
    reader: &mut ChoiceProjection<'_>,
    owner: &RecordKey,
    questions: &[Question],
    answers: &Answers,
    result: &mut Resolution,
) {
    let prior = reader.catalog.spell_dependencies(owner).any(|d| {
        matches!(
            d,
            atlas_record::progression::SpellDependency::PriorSelection { .. }
        )
    });
    for route in reader
        .catalog
        .routes
        .iter_mut()
        .filter(|route| route.provider == *owner && route.decision.choice.is_none())
    {
        if prior && route.decision.mode == Terms::Literal {
            std::sync::Arc::make_mut(route)
                .candidates
                .retain(|key| !result.excluded.contains(key));
            continue;
        }
        if let Some(question) = questions.iter().find(|q| q.key == spells::ATTUNED)
            && route.decision.mode == Terms::Literal
        {
            let route = std::sync::Arc::make_mut(route);
            if let Ok(limit) = u8::try_from(question.limit) {
                route.decision.picks = limit;
            }
            if let Some(picks) = answers.get(spells::ATTUNED) {
                route.candidates.retain(|candidate| {
                    if picks.contains(&candidate.to_string()) {
                        return true;
                    }
                    result.excluded.insert(candidate.clone());
                    false
                });
            }
            continue;
        }
        local::restrict(std::sync::Arc::make_mut(route), questions, answers, result);
    }
}
