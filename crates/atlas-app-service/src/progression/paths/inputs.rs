//! Input domains are attached to rule roles. A name is presentation only.
use super::*;
mod local;
pub(super) use local::local_key;
const PAGE: usize = 12;
const CLASS: &str = "own-class";
const ACCESS: &str = "ancestry-access";
const OWN: &str = "own-ancestry";
pub(super) const FAITH: &str = "current-deity";

pub(super) struct Question {
    pub key: String,
    label: String,
    limit: usize,
    values: BTreeMap<String, String>,
    origin: Option<String>,
    restriction: Option<local::Restriction>,
}
impl Question {
    pub(super) fn new(key: &str, label: &str, limit: usize) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            limit,
            values: BTreeMap::new(),
            origin: None,
            restriction: None,
        }
    }
    pub(super) fn records(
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
        // An explicit absence is a possible answer, distinct from leaving
        // the field open. Keep it reachable before paging through records.
        values.sort_by_key(|(id, name)| (id.as_str() != "none", name.to_lowercase(), *id));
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
            key: self.key.clone(),
            label: self.label.clone(),
            placeholder: match self.key.as_str() {
                ACCESS => "Any ancestry",
                CLASS => "Any class",
                OWN => "Select an ancestry",
                FAITH => "Select a deity",
                slots::FIRST => "Explore both slots",
                contributions::PRIOR => "Select a cantrip",
                _ => "Select…",
            }
            .into(),
            multiple: self.limit > 1,
            max_selections: (self.limit > 1).then_some(self.limit),
            options,
            selected,
            origin: self.origin.clone(),
            next_offset: (offset + PAGE < values.len()).then_some(offset + PAGE),
        })
    }
}

pub(super) fn selector(domain: &SelectionDomain) -> Option<&'static str> {
    let AccessMechanism::Selectable { selection, .. } = domain.mechanism else {
        return None;
    };
    match selection {
        AccessSelection::OwnClassFeat { .. } => Some(CLASS),
        AccessSelection::ApplicableAncestryFeat { .. } => Some(ACCESS),
        _ => None,
    }
}

pub(super) fn previous(
    choice: BuildChoice,
    mode: Terms,
) -> Option<(&'static str, &'static str, usize)> {
    use BuildChoice::*;
    match (choice, mode) {
        (Ancestry, Terms::Adopted) => Some((OWN, "Your ancestry", 1)),
        (Muse, Terms::AdditionalMuse) => Some(("muses", "Muses you already have", 16)),
        (Order, Terms::AdditionalOrder) => Some(("orders", "Orders you already belong to", 16)),
        (Bloodline, Terms::Borrowed) => Some(("bloodline", "Your bloodline", 1)),
        (Implement, Terms::Another) => Some(("implements", "Earlier implements", 2)),
        (Ikon, Terms::Another) => Some(("ikons", "Earlier ikons", 3)),
        (Blessing, Terms::Another) => Some(("first-blessing", "First blessing", 1)),
        (Gate, Terms::Another) => Some(("elements", "First kinetic element", 1)),
        (Gate, Terms::Standard) => Some(("elements", "Earlier elements", 5)),
        (Deity, Terms::Secondary) => Some((FAITH, "Current deity", 1)),
        (Tactics, Terms::ExpandedTactics | Terms::HigherTactics) => {
            Some(("tactics", "Tactics you already have", 64))
        }
        _ => None,
    }
}

pub(super) fn questions(
    reader: &ChoiceProjection<'_>,
    owner: &RecordKey,
    domains: &[SelectionDomain],
    receipts: &contributions::Receipts,
    path: &Path,
) -> AppServiceResult<Vec<Question>> {
    let mut questions = vec![];
    for domain in domains {
        let Some(key) = selector(domain) else {
            continue;
        };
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
        questions.push(input);
    }
    if let Some(first) = slots::first(domains) {
        let mut question = Question::new(slots::FIRST, "First daily feat", 1);
        question.records(reader, &first.members)?;
        questions.push(question);
    }
    for route in reader.catalog.from_provider(owner) {
        let Some(choice) = route.decision.choice else {
            if matches!(path.target, ProgressionSubject::Record { .. })
                && let Some(question) = local::question(reader, route)?
            {
                questions.push(question);
            }
            continue;
        };
        if let ProgressionSubject::Choice { key } = &path.target
            && choice.id() != key
        {
            continue;
        }
        let conditional = matches!(path.target, ProgressionSubject::Record { .. })
            && choice == BuildChoice::Deity
            && matches!(route.decision.mode, Terms::Champion | Terms::Devotion)
            && owner.pack().as_str() == "feats-srd";
        let Some((key, label, limit)) = previous(choice, route.decision.mode)
            .or_else(|| conditional.then_some((FAITH, "Current deity", 1)))
        else {
            continue;
        };
        if questions.iter().any(|q| q.key == key) {
            continue;
        }
        let limit = if choice == BuildChoice::Gate && route.decision.mode == Terms::Standard {
            // Fork the Path adds one *new* element. An initial dual gate and
            // one previous fork at each earlier threshold bound this input.
            if route.decision.picks != 1 || route.decision.positions != [3] {
                continue;
            }
            match reader.catalog.level(owner) {
                Some(level @ (5 | 9 | 13 | 17)) => usize::from(level / 4 + 1),
                _ => continue,
            }
        } else if choice == BuildChoice::Ikon && route.decision.mode == Terms::Another {
            // The dedication supplies one earlier ikon. The full class
            // supplies three before the fourth slot opens.
            match route.decision.positions.as_slice() {
                [1] => 1,
                [0] => 3,
                _ => continue,
            }
        } else if choice == BuildChoice::Implement && route.decision.mode == Terms::Another {
            // The provider decision already distinguishes the third slot for
            // downstream benefits. Reuse that same checked stage here.
            if super::super::graph::Input::selected(route)
                == Some(super::super::graph::Input::ThirdImplement)
            {
                2
            } else {
                1
            }
        } else {
            limit
        };
        let mut question = Question::new(key, label, limit);
        let set = reader
            .catalog
            .members
            .iter()
            .filter(|(_, m)| m.families.contains(&choice))
            .map(|(k, _)| k.clone())
            .chain(route.candidates.iter().cloned())
            .collect();
        question.records(reader, &set)?;
        if conditional {
            question.values.insert("none".into(), "No deity".into());
        }
        questions.push(question);
    }
    contributions::questions(reader, receipts, &path.answers, &mut questions)?;
    Ok(questions)
}

pub(super) fn validate(questions: &[Question], answers: &Answers) -> AppServiceResult<()> {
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
pub(super) fn apply(
    edit: &ProgressionInputEdit,
    questions: &[Question],
    answers: &mut Answers,
) -> AppServiceResult<()> {
    use ProgressionInputOperation::*;
    let question = questions
        .iter()
        .find(|q| q.key == edit.input)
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
        let now = current.iter().find(|q| q.key == *key);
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
    excluded: &mut BTreeSet<RecordKey>,
) {
    let deity = answers
        .get(FAITH)
        .and_then(|s| s.first())
        .and_then(|s| RecordKey::parse(s).ok());
    let supported = deity.as_ref().map(|deity| {
        reader
            .catalog
            .from_provider(owner)
            .filter(|r| r.decision.choice == Some(BuildChoice::Cause))
            .flat_map(|r| &r.candidates)
            .filter(|k| compatible_cause(&reader.catalog, owner, deity, k))
            .cloned()
            .collect::<BTreeSet<_>>()
    });
    for route in reader
        .catalog
        .routes
        .iter_mut()
        .filter(|r| r.provider == *owner)
    {
        let Some(choice) = route.decision.choice else {
            local::restrict(route, questions, answers, excluded);
            continue;
        };
        let mode = route.decision.mode;
        let inactive = choice == BuildChoice::Deity
            && matches!(mode, Terms::Champion | Terms::Devotion)
            && answers.get(FAITH).is_some_and(|s| !s.contains("none"));
        let compatible = if choice == BuildChoice::Cause {
            supported.as_ref()
        } else {
            None
        };
        let no_existing =
            mode == Terms::ExistingDeity && answers.get(FAITH).is_some_and(|s| s.contains("none"));
        let earlier = previous(choice, mode).and_then(|(name, _, _)| answers.get(name));
        route.candidates.retain(|key| {
            if inactive
                || no_existing
                || compatible.is_some_and(|s| !s.contains(key))
                || earlier.is_some_and(|s| s.contains(&key.to_string()))
            {
                excluded.insert(key.clone());
                return false;
            }
            true
        });
    }
}
