//! Stateless path resolution. Only answers travel in a scoped link. Rebuild
//! the permitted values and their effects from the admitted reference.
mod decisions;
mod dependencies;
pub(super) mod forward;
mod inputs;
pub(super) mod offers;
use decisions::cause_input;
pub(super) use decisions::{compatible_cause, continuation, forward_decision};
pub(super) mod contributions;
pub(super) mod slots;
pub(super) use contributions::Contributions;

use super::{
    AppServiceError, AppServiceResult, AtlasRetrievalService, PageOptions,
    choices::{self, ChoiceProjection, ChoiceScope},
    collections, record_summaries, record_title,
};
use atlas_app_model::*;
use atlas_domain::{AccessSelection, BuildChoice, RecordKey};
use atlas_record::progression::{access::AccessMechanism, decisions::Terms};
use atlas_search::{PoolKey, SelectionDomain};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const PREFIX: &str = "path-v1:";
const LIMIT: usize = 4096;
pub(super) fn can_exhaust(choice: BuildChoice, mode: Terms) -> bool {
    inputs::previous(choice, mode).is_some()
}
fn invalid() -> AppServiceError {
    AppServiceError::invalid_request("This path or answer is unavailable.")
}
pub(super) type Answers = BTreeMap<String, BTreeSet<String>>;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Path {
    target: ProgressionSubject,
    base: Option<String>,
    answers: Answers,
    // The decision that led to this member can have its own earlier
    // inputs. They are independent of answers on the member itself.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    trace: Answers,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    arrival: Option<slots::Arrival>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    origin: Option<ChoiceScope>,
}
impl Path {
    fn parse(target: &ProgressionSubject, scope: Option<&str>) -> AppServiceResult<Self> {
        if scope.is_some_and(|s| s.len() > LIMIT) {
            return Err(invalid());
        }
        let Some(raw) = scope.and_then(|s| s.strip_prefix(PREFIX)) else {
            return Ok(Self {
                target: target.clone(),
                base: scope.map(str::to_owned),
                answers: Answers::new(),
                origin: None,
                trace: Answers::new(),
                arrival: None,
            });
        };
        let path: Self = serde_json::from_str(raw).map_err(|_| invalid())?;
        if path.target != *target
            || path.base.as_deref().is_some_and(|s| s.starts_with(PREFIX))
            || path.encode()?.as_deref() != scope
        {
            return Err(invalid());
        }
        Ok(path)
    }
    fn encode(&self) -> AppServiceResult<Option<String>> {
        if self.answers.is_empty()
            && self.trace.is_empty()
            && self.arrival.is_none()
            && self.origin.is_none()
        {
            return Ok(self.base.clone());
        }
        let data = serde_json::to_string(self).map_err(|_| invalid())?;
        if PREFIX.len() + data.len() > LIMIT {
            return Err(invalid());
        }
        Ok(Some(format!("{PREFIX}{data}")))
    }
    fn owner(&self, reader: &ChoiceProjection<'_>) -> AppServiceResult<Option<RecordKey>> {
        if let Some(arrival) = &self.arrival {
            let ProgressionSubject::Record { record_key } = &self.target else {
                return Err(invalid());
            };
            if self.base.is_some() {
                return Err(invalid());
            }
            arrival.validate(
                reader,
                &RecordKey::parse(record_key).map_err(|_| invalid())?,
            )?;
        }
        match &self.target {
            ProgressionSubject::Record { record_key } => {
                let key = RecordKey::parse(record_key).map_err(|_| invalid())?;
                if let Some(scope) = &self.base {
                    let step = ChoiceScope::parse(scope)?;
                    if step.member.as_ref() != Some(&key) {
                        return Err(invalid());
                    }
                    let route = step.active(&reader.catalog)?;
                    super::facts::validate_choice(reader, &step)?;
                    if choices::restricted(&reader.catalog, &key, Some(route.decision.mode))
                        || step.choice == BuildChoice::Ancestry
                    {
                        return Ok(None);
                    }
                }
                Ok(Some(key))
            }
            ProgressionSubject::Choice { key } => {
                let family = BuildChoice::from_id(key).ok_or_else(invalid)?;
                let Some(scope) = &self.base else {
                    return Ok(None);
                };
                let step = ChoiceScope::parse(scope)?;
                if step.choice != family {
                    return Err(invalid());
                }
                super::facts::validate_choice(reader, &step)?;
                if step.provider.is_none() {
                    if step.routes(&reader.catalog).is_empty() {
                        return Err(invalid());
                    }
                    return Ok(None);
                }
                Ok(Some(step.active(&reader.catalog)?.provider.clone()))
            }
            _ => Ok(None),
        }
    }
}

#[derive(Default)]
pub(super) struct Resolution {
    pub first: Option<String>,
    pub contributions: Contributions,
    pub allowed: Option<BTreeSet<RecordKey>>,
    pub pools: BTreeSet<PoolKey>,
    pub excluded: BTreeSet<RecordKey>,
    exits: Vec<ProgressionLinkView>,
    controls: Vec<ProgressionInputView>,
    cleared: Vec<String>,
}
impl Resolution {
    fn label(&self) -> Option<String> {
        let names = self
            .controls
            .iter()
            .flat_map(|c| c.selected.iter().map(|s| s.title.as_str()))
            .collect::<Vec<_>>();
        (!names.is_empty()).then(|| names.join(" · "))
    }
    fn select(&mut self, domains: &[SelectionDomain], answers: &Answers) {
        let mut excluded = BTreeSet::new();
        let mut allowed = BTreeSet::new();
        let mut filtered = false;
        for domain in domains {
            let Some(values) = inputs::selector(domain).and_then(|role| answers.get(role)) else {
                allowed.extend(domain.members.iter().cloned());
                continue;
            };
            filtered = true;
            excluded.extend(domain.members.iter().cloned());
            allowed.extend(domain.universal.iter().cloned());
            for (pool, members) in &domain.pools {
                let matches = match pool {
                    PoolKey::Class(k) => values.contains(&k.to_string()),
                    PoolKey::Ancestry(t) => values.contains(t),
                    _ => false,
                };
                if matches
                    || domain.providers.iter().any(|(source, pools)| {
                        values.contains(&source.to_string()) && pools.contains(pool)
                    })
                {
                    self.pools.insert(pool.clone());
                    allowed.extend(members.iter().cloned());
                }
            }
        }
        if filtered {
            self.excluded.extend(excluded.difference(&allowed).cloned());
            self.allowed = Some(allowed);
        }
    }
}

fn resolve(
    reader: &mut ChoiceProjection<'_>,
    path: &mut Path,
    edit: Option<&ProgressionInputEdit>,
    query: Option<(&str, &str, usize)>,
) -> AppServiceResult<Resolution> {
    if !path.trace.is_empty() {
        forward::restore_trace(reader, path)?;
    }
    let Some(owner) = path.owner(reader)? else {
        if path.origin.is_some() || !path.answers.is_empty() || edit.is_some() || query.is_some() {
            return Err(invalid());
        }
        return Ok(Resolution::default());
    };
    if let Some(result) = forward::picked(reader, path, &owner)? {
        if edit.is_some() || query.is_some() {
            return Err(invalid());
        }
        return Ok(result);
    }
    if let ProgressionSubject::Choice { key } = &path.target
        && key == BuildChoice::Cause.id()
        && path.base.is_some()
    {
        return cause_input(reader, &owner, path, edit, query);
    }
    let domains = reader.selection_domains(&owner)?;
    let mut result = Resolution::default();
    let receipts = if matches!(path.target, ProgressionSubject::Record { .. })
        || !path.answers.is_empty() && matches!(path.target, ProgressionSubject::Choice { .. })
    {
        reader.selection_receipts(&owner)?
    } else {
        vec![]
    };
    let origin = contributions::origin(reader, path, &receipts)?;
    let questions = inputs::questions(reader, &owner, &domains, &receipts, path)?;
    inputs::validate(&questions, &path.answers)?;
    if let Some(change) = edit {
        inputs::apply(change, &questions, &mut path.answers)?;
        if origin
            .as_ref()
            .is_some_and(|(name, _)| *name == change.input)
        {
            path.origin = None;
        }
    }
    let questions = if edit.is_some() {
        let revised = inputs::questions(reader, &owner, &domains, &receipts, path)?;
        inputs::reconcile(&questions, &revised, &mut path.answers, &mut result.cleared);
        inputs::questions(reader, &owner, &domains, &receipts, path)?
    } else {
        questions
    };
    inputs::validate(&questions, &path.answers)?;
    for question in &questions {
        let (text, offset) = query
            .filter(|(k, _, _)| *k == question.key)
            .map(|(_, s, o)| (s, o))
            .unwrap_or(("", 0));
        let mut view = question.view(&path.answers, text, offset)?;
        if let Some((key, name)) = &origin
            && *key == view.key
            && path.origin.is_some()
        {
            view.origin = Some(format!("From {name}"));
        }
        result.controls.push(view);
    }
    result
        .contributions
        .filter(receipts, &path.answers, &mut result.excluded);
    result.select(&domains, &path.answers);
    slots::remaining(&domains, &path.answers, &mut result);
    forward::bind(reader, &owner, &path.answers, &mut result.excluded)?;
    inputs::restrict(
        reader,
        &owner,
        &questions,
        &path.answers,
        &mut result.excluded,
    )?;
    Ok(result)
}

pub(super) fn record(
    reader: &mut ChoiceProjection<'_>,
    key: &RecordKey,
    options: &mut PageOptions,
) -> AppServiceResult<Resolution> {
    if !options
        .visit_scope
        .as_deref()
        .is_some_and(|s| s.starts_with(PREFIX))
    {
        return Ok(Resolution::default());
    }
    let target = ProgressionSubject::Record {
        record_key: key.to_string(),
    };
    let mut path = Path::parse(&target, options.visit_scope.as_deref())?;
    let result = resolve(reader, &mut path, None, None)?;
    options.visit_scope = path.base;
    reader.answers = path.answers;
    reader.excluded.insert(key.clone(), result.excluded.clone());
    Ok(result)
}

fn id(subject: &ProgressionSubject) -> &str {
    match subject {
        ProgressionSubject::Record { record_key } => record_key,
        ProgressionSubject::Choice { key }
        | ProgressionSubject::Pool { key }
        | ProgressionSubject::Requirement { key } => key,
    }
}

pub(super) fn subject(
    retrieval: &AtlasRetrievalService,
    request: &ProgressionSubjectRequest,
) -> AppServiceResult<Option<ProgressionSubjectResult>> {
    use ProgressionSubjectRead as Read;
    let offset = match &request.read {
        Read::PathContext {
            subject: ProgressionSubject::Record { .. },
            edit: None,
            membership_offset: Some(n),
        } if *n > 0
            && n.is_multiple_of(collections::MEMBERSHIP_PAGE)
            && *n <= u32::MAX as usize =>
        {
            *n
        }
        Read::PathContext {
            membership_offset: Some(_),
            ..
        } => return Err(invalid()),
        _ => 0,
    };
    let (target, edit, query) = match &request.read {
        Read::PathContext { subject, edit, .. } => (subject, edit.as_ref(), None),
        Read::InputOptions {
            subject,
            input,
            query,
            offset,
        } => (
            subject,
            None,
            Some((input.as_str(), query.as_str(), *offset)),
        ),
        Read::ChoiceOverview {} | Read::ChoiceSources { .. } | Read::ChoiceOptions { .. }
            if request.include_build_choices =>
        {
            if let Some(key) = collections::key(&request.key)? {
                let reader = ChoiceProjection::focused(
                    retrieval,
                    None,
                    matches!(key, PoolKey::Ancestry(_)),
                )?;
                return collections::read(&reader, key, request).map(Some);
            }
            if !request
                .visit_scope
                .as_deref()
                .is_some_and(|s| s.starts_with(PREFIX))
            {
                return Ok(None);
            }
            let mut path = Path::parse(
                &ProgressionSubject::Choice {
                    key: request.key.clone(),
                },
                request.visit_scope.as_deref(),
            )?;
            let mut reader = ChoiceProjection::focused(
                retrieval,
                None,
                request.key == BuildChoice::Ancestry.id(),
            )?;
            resolve(&mut reader, &mut path, None, None)?;
            let mut inner = request.clone();
            inner.visit_scope = path.base;
            reader.answers = path.answers;
            let mut result = choices::subject(&reader, &inner)?;
            if request.include_option_counts {
                choices::totals::subject(&reader, &mut result)?;
            }
            let bind = |row: &mut ProgressionChoiceSourceView| {
                if row.choice.visit_scope == inner.visit_scope {
                    row.choice.visit_scope.clone_from(&request.visit_scope);
                }
            };
            match &mut result {
                ProgressionSubjectResult::ChoiceOverview {
                    node,
                    active,
                    sources,
                    ..
                } => {
                    node.visit_scope.clone_from(&request.visit_scope);
                    if let Some(active) = active {
                        bind(active);
                    }
                    sources.entries.iter_mut().for_each(bind);
                }
                ProgressionSubjectResult::ChoiceSources { page, .. } => {
                    page.entries.iter_mut().for_each(bind)
                }
                _ => {}
            }
            return Ok(Some(result));
        }
        Read::Overview {} | Read::Connections { .. }
            if request.include_build_choices
                && request
                    .visit_scope
                    .as_deref()
                    .is_some_and(|s| s.starts_with("pool-v1:")) =>
        {
            let Some(key @ PoolKey::Spells(_)) = collections::key(&request.key)? else {
                return Err(invalid());
            };
            let reader = ChoiceProjection::focused(retrieval, None, false)?;
            return collections::spell_subject(&reader, &key, request).map(Some);
        }
        _ => return Ok(None),
    };
    if !request.include_build_choices || id(target) != request.key {
        return Err(invalid());
    }
    let mut path = Path::parse(target, request.visit_scope.as_deref())?;
    let root = match target {
        ProgressionSubject::Record { record_key } => {
            Some(RecordKey::parse(record_key).map_err(|_| invalid())?)
        }
        ProgressionSubject::Pool { key } if !matches!(collections::key(key)?, Some(k) if collections::subject(&k)? == *target) =>
        {
            return Err(invalid());
        }
        ProgressionSubject::Requirement { key } if key.starts_with("pool:") => {
            return Err(invalid());
        }
        _ => None,
    };
    let ancestry = root
        .as_ref()
        .is_some_and(|r| r.pack().as_str() == "ancestries")
        || request.key == BuildChoice::Ancestry.id()
        || matches!(target, ProgressionSubject::Pool { .. });
    let mut reader = ChoiceProjection::focused(retrieval, root.as_ref(), ancestry)?;
    if let ProgressionSubject::Requirement { key } = target
        && collections::key(key)?.is_none()
    {
        // Fact-only destinations can be valid without a persisted graph node.
        // Use the same subject validator that owns their binding.
        if path.base.is_some() || super::graph::subject_visit(retrieval, key, None)?.is_none() {
            let mut checked = request.clone();
            checked.read = Read::Overview {};
            if super::facts::subject(&reader, &checked)?.is_none() {
                return Err(invalid());
            }
        }
    }
    let broad = if let Some(key) = &root
        && (!path.answers.is_empty() || edit.is_some())
    {
        Some(choices::totals::count(&reader, key)?)
    } else {
        None
    };
    let resolved = resolve(&mut reader, &mut path, edit, query)?;
    if let Some((input, query, offset)) = query {
        let view = resolved
            .controls
            .into_iter()
            .find(|c| c.key == input)
            .ok_or_else(invalid)?;
        return Ok(Some(ProgressionSubjectResult::InputOptions {
            input: input.into(),
            query: query.into(),
            offset,
            options: view.options,
            next_offset: view.next_offset,
        }));
    }
    let mut context = ProgressionPathContextView {
        traced_member: None,
        empty_reason: None,
        target: target.clone(),
        visit_scope: path.encode()?,
        label: resolved.label(),
        controls: resolved.controls,
        option_count: None,
        anchor: None,
        pools: vec![],
        memberships: vec![],
        next_membership_offset: None,
        membership_offset: (offset > 0).then_some(offset),
        exits: resolved.exits,
        cleared: resolved.cleared,
        recovery: None,
    };
    if let Some(key) = root {
        let titles = record_summaries(&reader, [&key])?;
        let title = record_title(titles.get(&key).ok_or_else(invalid)?);
        if !context.controls.is_empty() {
            reader.excluded.insert(key.clone(), resolved.excluded);
            context.option_count = choices::totals::count(&reader, &key)?;
            if context.option_count.is_none()
                && !path.answers.is_empty()
                && (broad.flatten().is_some()
                    || reader
                        .catalog
                        .from_provider(&key)
                        .any(|r| r.candidates.is_empty()))
            {
                context.empty_reason=Some("No options match this path. Change or clear an earlier answer to see alternatives.".into());
            }
            context.anchor = Some(ProgressionLinkView {
                section: None,
                subject: target.clone(),
                title,
                witness: format!("origin:{key}"),
                role: ProgressionLinkRole::Reference,
                visit_scope: path.base.clone(),
                option_count: broad.unwrap_or(context.option_count),
                qualifications: vec![],
            });
        }
    }
    if matches!(target, ProgressionSubject::Choice { .. })
        && let Some(raw) = &path.base
    {
        let step = ChoiceScope::parse(raw)?;
        if step.provider.is_some() {
            if let Ok(route) = step.active(&reader.catalog) {
                let n = step.candidates(&reader.catalog, route).len();
                context.option_count = (n > 0).then_some(n);
            } else if edit.is_some() {
                context.recovery = Some(ProgressionLinkView {
                    section: None,
                    witness: "earlier".into(),
                    role: ProgressionLinkRole::Reference,
                    title: "Return to the previous choice".into(),
                    subject: ProgressionSubject::Record {
                        record_key: step.provider.as_ref().ok_or_else(invalid)?.to_string(),
                    },
                    visit_scope: None,
                    option_count: None,
                    qualifications: vec![],
                });
                return Ok(Some(ProgressionSubjectResult::PathContext {
                    context: Box::new(context),
                }));
            }
        }
    }
    if let Some(arrival) = &path.arrival {
        arrival.describe(&mut context)?;
    }
    reader.answers = path.answers;
    collections::describe(
        &reader,
        &mut context,
        path.base.as_deref(),
        &resolved.pools,
        offset,
        path.arrival.as_ref(),
    )?;
    Ok(Some(ProgressionSubjectResult::PathContext {
        context: Box::new(context),
    }))
}
#[cfg(test)]
mod tests;
