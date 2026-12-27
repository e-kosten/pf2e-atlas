//! Combined selectors own one decision. The checked occurrence identifies
//! the decision, the answers narrow its members, and a trace explains a
//! member without treating the navigation as an award.
use super::super::{
    LIST_PAGE_SIZE, access, display_level, graph, navigation, occurrence, page, record_identity,
    steps,
};
use super::*;
use atlas_domain::{ResultSort, SortDirection, SortField};
use atlas_record::progression::access::selectable::Pool;

pub(super) const CLASS: &str = "own-class";
pub(super) const ACCESS: &str = "ancestry-access";

struct Definition {
    slot: Pool,
    input: &'static str,
    title: &'static str,
}

fn definition(mechanism: &AccessMechanism) -> Option<Definition> {
    let AccessMechanism::Selectable {
        selection, pool, ..
    } = mechanism
    else {
        return None;
    };
    let (input, title) = match (pool, selection) {
        (Pool::NaturalAmbition, AccessSelection::OwnClassFeat { .. }) => {
            (CLASS, "Choose a class feat")
        }
        (Pool::AncestralParagon, AccessSelection::ApplicableAncestryFeat { .. }) => {
            (ACCESS, "Choose an ancestry feat")
        }
        _ => return None,
    };
    Some(Definition {
        slot: *pool,
        input,
        title,
    })
}

pub(in crate::progression) fn role(mechanism: &AccessMechanism) -> Option<&'static str> {
    definition(mechanism).map(|d| d.input)
}

const KEY: &str = "selector:";
const MEMBER: &str = "selector-member:";

pub(in crate::progression) fn is_key(key: &str) -> bool {
    key.starts_with(KEY)
}

fn encode(prefix: &str, data: impl Serialize) -> AppServiceResult<String> {
    let raw = serde_json::to_string(&data).map_err(|_| invalid())?;
    if prefix.len() + raw.len() > LIMIT {
        return Err(invalid());
    }
    Ok(format!("{prefix}{raw}"))
}

struct Selector {
    domain: SelectionDomain,
    target: ProgressionSubject,
    definition: Definition,
}

impl Selector {
    fn load(reader: &ChoiceProjection<'_>, owner: &RecordKey) -> AppServiceResult<Option<Self>> {
        let mut domains = reader
            .selection_domains(owner)?
            .into_iter()
            .filter_map(|d| Some((definition(&d.mechanism)?, d)));
        let Some((definition, domain)) = domains.next() else {
            return Ok(None);
        };
        // Both reviewed selectors have a single slot. Never infer one by order.
        if domains.next().is_some() || domain.source.record != *owner {
            return Err(invalid());
        }
        let key = encode(KEY, (owner, definition.slot, &domain.source.field))?;
        Ok(Some(Self {
            domain,
            target: ProgressionSubject::Choice { key },
            definition,
        }))
    }

    fn resolve(reader: &ChoiceProjection<'_>, key: &str) -> AppServiceResult<Self> {
        if key.len() > LIMIT {
            return Err(invalid());
        }
        let (owner, _, _): (RecordKey, Pool, String) =
            serde_json::from_str(key.strip_prefix(KEY).ok_or_else(invalid)?)
                .map_err(|_| invalid())?;
        let selector = Self::load(reader, &owner)?.ok_or_else(invalid)?;
        if id(&selector.target) != key {
            return Err(invalid());
        }
        Ok(selector)
    }

    fn validate(&self, reader: &ChoiceProjection<'_>, answers: &Answers) -> AppServiceResult<()> {
        if !answers.is_empty() {
            inputs::validate(&[inputs::selector_question(reader, &self.domain)?], answers)?;
        }
        Ok(())
    }

    fn members(&self, answers: &Answers) -> BTreeSet<RecordKey> {
        if answers.is_empty() {
            return self.domain.members.clone();
        }
        let mut resolution = Resolution::default();
        resolution.select(std::slice::from_ref(&self.domain), answers);
        resolution
            .allowed
            .unwrap_or_else(|| self.domain.members.clone())
    }

    fn link(
        &self,
        path: &Path,
        members: &BTreeSet<RecordKey>,
    ) -> AppServiceResult<ProgressionLinkView> {
        let step = steps::selector(
            &self.domain.source.record,
            self.definition.input,
            &path.answers,
            members,
        )?;
        Ok(ProgressionLinkView {
            proposition: None,
            offer_maximum: None,
            witness: step.offer.clone(),
            step: Some(step),
            role: ProgressionLinkRole::Decision,
            subject: self.target.clone(),
            title: self.definition.title.into(),
            visit_scope: path.encode()?,
            option_count: (!members.is_empty()).then_some(members.len()),
            qualifications: access::access_notes(&self.domain.mechanism),
        })
    }

    fn offer(
        &self,
        reader: &ChoiceProjection<'_>,
        answers: Answers,
        member: Option<&RecordKey>,
    ) -> AppServiceResult<Option<ProgressionLinkView>> {
        self.validate(reader, &answers)?;
        let members = self.members(&answers);
        if member.is_some_and(|m| !members.contains(m)) {
            return Ok(None);
        }
        let mut link = self.link(&self.address(answers, member)?, &members)?;
        if let Some(key) = member {
            link.witness =
                occurrence::selection(&self.domain.source, &self.domain.mechanism, key, None)?
                    .ok_or_else(invalid)?
                    .id;
        }
        Ok(Some(link))
    }

    fn address(&self, answers: Answers, member: Option<&RecordKey>) -> AppServiceResult<Path> {
        let base = member
            .map(|key| encode("trace:", (id(&self.target), key)))
            .transpose()?;
        Ok(Path {
            target: self.target.clone(),
            base,
            answers,
            trace: Answers::new(),
            origin: None,
        })
    }

    fn trace(
        &self,
        path: &Path,
        members: &BTreeSet<RecordKey>,
    ) -> AppServiceResult<Option<RecordKey>> {
        if !path.trace.is_empty() || path.origin.is_some() {
            return Err(invalid());
        }
        let Some(raw) = &path.base else {
            return Ok(None);
        };
        let (_, key): (String, RecordKey) =
            serde_json::from_str(raw.strip_prefix("trace:").ok_or_else(invalid)?)
                .map_err(|_| invalid())?;
        if !members.contains(&key) || self.address(Answers::new(), Some(&key))?.base != path.base {
            return Err(invalid());
        }
        Ok(Some(key))
    }

    fn sources(
        &self,
        reader: &ChoiceProjection<'_>,
        link: ProgressionLinkView,
    ) -> AppServiceResult<ProgressionChoiceSourcesView> {
        let owner = &self.domain.source.record;
        let records = record_summaries(reader, [owner])?;
        let provider = graph::record_node(reader, records.get(owner).ok_or_else(invalid)?);
        Ok(ProgressionChoiceSourcesView {
            entries: vec![ProgressionChoiceSourceView {
                provider,
                member: None,
                choice: link,
                through: None,
                via: None,
            }],
            next_offset: None,
        })
    }

    fn options(
        &self,
        reader: &ChoiceProjection<'_>,
        answers: &Answers,
        members: &BTreeSet<RecordKey>,
        offset: usize,
        counts: bool,
    ) -> AppServiceResult<ProgressionAccessPageView> {
        let ordered = reader.order_record_keys(
            &members.iter().cloned().collect::<Vec<_>>(),
            ResultSort::attribute(SortField::Level, SortDirection::Asc),
        )?;
        let visible = ordered.iter().skip(offset).take(LIST_PAGE_SIZE);
        let mut inputs = page::SelectedPage::load(
            reader,
            page::Selection {
                neighbors: visible.clone().cloned().collect(),
                ..Default::default()
            },
            &BTreeSet::new(),
        )?;
        let mut result = ProgressionAccessPageView {
            member_counts_complete: counts,
            ..Default::default()
        };
        for key in visible {
            let requirements = inputs.coverage(key, &self.domain.source.record);
            let record = inputs.summaries.get(key).ok_or_else(invalid)?;
            let title = record_title(record);
            let level = display_level(record);
            let mut route =
                occurrence::selection(&self.domain.source, &self.domain.mechanism, key, level)?
                    .ok_or_else(invalid)?;
            // The selected source owns these terms above the flat member list.
            route.notes.clear();
            occurrence::hydrate(&mut route, reader, &inputs);
            let action = ProgressionLinkView {
                proposition: None,
                step: None,
                offer_maximum: None,
                witness: route.id.clone(),
                role: ProgressionLinkRole::Decision,
                subject: ProgressionSubject::Record {
                    record_key: key.to_string(),
                },
                title: title.clone(),
                visit_scope: Some(encode(MEMBER, (id(&self.target), answers, key))?),
                option_count: None,
                qualifications: vec![],
            };
            result.entries.push(ProgressionAccessEntryView {
                member_offer: None,
                has_prerequisite_dependents: false,
                id: route.id.clone(),
                title,
                navigation: navigation(key, reader),
                level,
                identity: Some(record_identity(record)),
                requirements,
                actions: vec![action],
                option_count: None,
                qualifications: vec![],
                routes: vec![route],
                context: vec![],
                facts: vec![],
                selector: None,
            });
        }
        super::super::facts::access(&reader.catalog, &mut result.entries)?;
        result.prompts = inputs.prompts;
        let end = offset + result.entries.len();
        result.next_offset = (end < ordered.len()).then_some(end);
        if counts {
            choices::totals::pool_page(reader, &mut result)?;
            for row in &mut result.entries {
                for action in &mut row.actions {
                    action.option_count = row.option_count;
                }
            }
        }
        Ok(result)
    }
}

/// Forward and reverse links both come from the same current slot. A
/// comparison can supply an applicable pool without supplying a member.
pub(in crate::progression) fn offer(
    reader: &ChoiceProjection<'_>,
    owner: &RecordKey,
    filter: Option<&PoolKey>,
    member: Option<&RecordKey>,
) -> AppServiceResult<Option<ProgressionLinkView>> {
    let Some(selector) = Selector::load(reader, owner)? else {
        return Ok(None);
    };
    let role = selector.definition.input;
    let mut answers = Answers::new();
    if let Some(pool) = filter {
        if !selector.domain.pools.contains_key(pool) {
            return Ok(None);
        }
        let value = match pool {
            PoolKey::Class(k) => k.to_string(),
            PoolKey::Ancestry(t) => t.clone(),
            _ => return Ok(None),
        };
        answers.insert(role.into(), BTreeSet::from([value]));
    } else if let Some(values) = reader.answers.get(role) {
        answers.insert(role.into(), values.clone());
    }
    selector.offer(reader, answers, member)
}

pub(super) fn member_origin(
    reader: &ChoiceProjection<'_>,
    owner: &RecordKey,
    raw: &str,
) -> AppServiceResult<Option<Box<ProgressionChoiceSourceView>>> {
    let Some(data) = raw.strip_prefix(MEMBER) else {
        return Ok(None);
    };
    if raw.len() > LIMIT {
        return Err(invalid());
    }
    let (key, answers, member): (String, Answers, RecordKey) =
        serde_json::from_str(data).map_err(|_| invalid())?;
    if member != *owner || raw != encode(MEMBER, (&key, &answers, &member))? {
        return Err(invalid());
    }
    let selector = Selector::resolve(reader, &key)?;
    let choice = selector
        .offer(reader, answers, Some(owner))?
        .ok_or_else(invalid)?;
    Ok(selector
        .sources(reader, choice)?
        .entries
        .pop()
        .map(Box::new))
}

pub(super) fn context(
    reader: &ChoiceProjection<'_>,
    mut path: Path,
    edit: Option<&ProgressionInputEdit>,
    query: Option<(&str, &str, usize)>,
) -> AppServiceResult<ProgressionSubjectResult> {
    let selector = Selector::resolve(reader, id(&path.target))?;
    let question = inputs::selector_question(reader, &selector.domain)?;
    let questions = std::slice::from_ref(&question);
    inputs::validate(questions, &path.answers)?;
    let mut members = selector.members(&path.answers);
    let mut trace = selector.trace(&path, &members)?;
    let mut cleared = vec![];
    if let Some(change) = edit {
        inputs::apply(change, questions, &mut path.answers)?;
        members = selector.members(&path.answers);
        if let Some(key) = &trace
            && !members.contains(key)
        {
            let titles = record_summaries(reader, [key])?;
            cleared.push(record_title(titles.get(key).ok_or_else(invalid)?));
            trace = None;
            path.base = None;
        }
    }
    if let Some((input, query, offset)) = query {
        if input != question.key {
            return Err(invalid());
        }
        return Ok(input_options(
            question.view(&path.answers, query, offset)?,
            query,
            offset,
        ));
    }
    let control = question.view(&path.answers, "", 0)?;
    let label = control
        .selected
        .iter()
        .map(|o| o.title.as_str())
        .collect::<Vec<_>>()
        .join(" · ");
    let anchor = selector.link(
        &selector.address(Answers::new(), None)?,
        &selector.domain.members,
    )?;
    Ok(ProgressionSubjectResult::PathContext {
        context: Box::new(ProgressionPathContextView {
            target: path.target.clone(),
            visit_scope: path.encode()?,
            anchor: Some(anchor),
            label: (!label.is_empty()).then_some(label),
            controls: vec![control],
            collection: false,
            levels: vec![],
            level: None,
            offer_maximum: None,
            option_count: (!members.is_empty()).then_some(members.len()),
            empty_reason: members
                .is_empty()
                .then(|| "No options match this selection.".into()),
            traced_member: trace.map(|k| k.to_string()),
            exits: vec![],
            cleared,
            recovery: None,
        }),
    })
}

pub(in crate::progression) fn read(
    reader: &ChoiceProjection<'_>,
    request: &ProgressionSubjectRequest,
) -> AppServiceResult<ProgressionSubjectResult> {
    use ProgressionSubjectRead as Read;
    let selector = Selector::resolve(reader, &request.key)?;
    let path = Path::parse(&selector.target, request.visit_scope.as_deref())?;
    selector.validate(reader, &path.answers)?;
    let members = selector.members(&path.answers);
    let trace = selector.trace(&path, &members)?;
    let counts = request.include_option_counts;
    let mut link = selector.link(&path, &members)?;
    if !counts {
        link.option_count = None;
    }
    let options = |keys: &BTreeSet<RecordKey>, offset| -> AppServiceResult<_> {
        let mut page = selector.options(reader, &path.answers, keys, offset, counts)?;
        // Membership lookup returns only requested rows, without narrowing
        // the identity of the offer that supplied them.
        page.step = link.step.clone();
        Ok(page)
    };
    match request.read {
        Read::ChoiceOverview {} => {
            let mut qualifications = vec![];
            if let Some(key) = trace {
                let summaries = record_summaries(reader, [&key])?;
                qualifications.push(format!(
                    "Showing paths to {}.",
                    record_title(summaries.get(&key).ok_or_else(invalid)?)
                ));
            }
            let node = ProgressionSubjectView {
                related: vec![],
                spell_search: None,
                subject: link.subject.clone(),
                label: link.title.clone(),
                level: None,
                identity: None,
                navigation: None,
                fact: None,
                qualifications,
                visit_scope: link.visit_scope.clone(),
                facts: vec![],
                option_count: link.option_count,
            };
            let page = options(&members, 0)?;
            let sources = selector.sources(reader, link)?;
            let active = sources.entries.first().cloned().map(Box::new);
            Ok(ProgressionSubjectResult::ChoiceOverview {
                node: Box::new(node),
                sources,
                active,
                options: Some(page),
            })
        }
        Read::ChoiceSources { offset } if choices::valid_offset(offset) => {
            let page = if offset == 0 {
                selector.sources(reader, link)?
            } else {
                ProgressionChoiceSourcesView {
                    entries: vec![],
                    next_offset: None,
                }
            };
            Ok(ProgressionSubjectResult::ChoiceSources { offset, page })
        }
        Read::ChoiceMembers { members: ref keys } => {
            let selected = choices::selected_members(keys, &members)?;
            Ok(ProgressionSubjectResult::ChoiceMembers {
                members: keys.clone(),
                page: options(&selected, 0)?,
            })
        }
        Read::ChoiceOptions { offset } if choices::valid_offset(offset) => {
            Ok(ProgressionSubjectResult::ChoiceOptions {
                offset,
                page: options(&members, offset)?,
            })
        }
        _ => Err(invalid()),
    }
}
