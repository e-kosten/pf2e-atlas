//! Stateless path resolution. Only answers travel in a scoped link. Rebuild
//! the permitted values and their effects from the admitted reference.
mod decisions;
mod dependencies;
pub(super) mod forward;
pub(super) mod inputs;
pub(super) mod offers;
pub(super) mod selector;
pub(super) use decisions::{Continuation, compatible_cause, continuation, forward_decision};
pub(super) mod contributions;

pub(super) use contributions::Contributions;

use super::{
    AppServiceError, AppServiceResult, AtlasRetrievalService,
    choices::{self, ChoiceProjection, ChoiceScope, RecordBinding},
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
        if self.answers.is_empty() && self.trace.is_empty() && self.origin.is_none() {
            return Ok(self.base.clone());
        }
        let data = serde_json::to_string(self).map_err(|_| invalid())?;
        if PREFIX.len() + data.len() > LIMIT {
            return Err(invalid());
        }
        Ok(Some(format!("{PREFIX}{data}")))
    }
    fn owner(
        &self,
        reader: &ChoiceProjection<'_>,
        result: &mut Resolution,
    ) -> AppServiceResult<Option<RecordKey>> {
        match &self.target {
            ProgressionSubject::Record { record_key } => {
                let key = RecordKey::parse(record_key).map_err(|_| invalid())?;
                if let Some(scope) = &self.base
                    && reader.member_origin.is_none()
                {
                    let binding = RecordBinding::resolve(reader, &key, scope)?;
                    let ordinary = binding.ordinary();
                    result.binding = Some(binding);
                    if !ordinary {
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
    pub binding: Option<RecordBinding>,
    pub contributions: Contributions,
    pub allowed: Option<BTreeSet<RecordKey>>,
    excluded: BTreeSet<RecordKey>,
    exits: Vec<ProgressionLinkView>,
    controls: Vec<ProgressionInputView>,
    cleared: Vec<String>,
    inherited: Vec<String>,
}
impl Resolution {
    fn label(&self) -> Option<String> {
        let names = self
            .controls
            .iter()
            .flat_map(|c| c.selected.iter().map(|s| s.title.as_str()))
            .chain(self.inherited.iter().map(String::as_str))
            .collect::<Vec<_>>();
        (!names.is_empty()).then(|| names.join(" · "))
    }
    fn select(&mut self, domains: &[SelectionDomain], answers: &Answers) {
        let mut excluded = BTreeSet::new();
        let mut allowed = BTreeSet::new();
        let mut filtered = false;
        for domain in domains {
            let Some(values) = selector::role(&domain.mechanism).and_then(|role| answers.get(role))
            else {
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

fn member_origin(
    reader: &mut ChoiceProjection<'_>,
    owner: &RecordKey,
    raw: &str,
) -> AppServiceResult<Option<Box<ProgressionChoiceSourceView>>> {
    origin_for_visit(
        reader,
        owner,
        raw,
        &mut collections::slots::Origins::default(),
    )
}
fn origin_for_visit(
    reader: &mut ChoiceProjection<'_>,
    owner: &RecordKey,
    raw: &str,
    origins: &mut collections::slots::Origins,
) -> AppServiceResult<Option<Box<ProgressionChoiceSourceView>>> {
    if let Some(link) = origins.resolve(reader, owner, raw)? {
        return Ok(Some(link));
    }
    if let Some(link) = selector::member_origin(reader, owner, raw)? {
        return Ok(Some(link));
    }
    collections::member_origin(reader, owner, raw)
}

fn resolve(
    reader: &mut ChoiceProjection<'_>,
    path: &mut Path,
    edit: Option<&ProgressionInputEdit>,
    query: Option<(&str, &str, usize)>,
) -> AppServiceResult<Resolution> {
    resolve_edits(
        reader,
        path,
        edit.map(std::slice::from_ref).unwrap_or_default(),
        query,
    )
}

fn resolve_edits(
    reader: &mut ChoiceProjection<'_>,
    path: &mut Path,
    edits: &[ProgressionInputEdit],
    query: Option<(&str, &str, usize)>,
) -> AppServiceResult<Resolution> {
    if !path.trace.is_empty() {
        if path.base.is_none() {
            inputs::spells::restore(reader, path)?;
        } else {
            forward::restore_trace(reader, path)?;
        }
    }
    if let (ProgressionSubject::Record { record_key }, Some(raw)) = (&path.target, &path.base) {
        let key = RecordKey::parse(record_key).map_err(|_| invalid())?;
        reader.member_origin = member_origin(reader, &key, raw)?;
    }
    let mut result = Resolution::default();
    let Some(owner) = path.owner(reader, &mut result)? else {
        if path.origin.is_some() || !path.answers.is_empty() || !edits.is_empty() || query.is_some()
        {
            return Err(invalid());
        }
        return Ok(result);
    };
    if let Some(result) = forward::picked(reader, path, &owner)? {
        if !edits.is_empty() || query.is_some() {
            return Err(invalid());
        }
        return Ok(result);
    }
    let domains = if (!path.answers.is_empty() || edits.len() > 1)
        && matches!(path.target, ProgressionSubject::Record { .. })
    {
        reader.selection_domains(&owner)?
    } else {
        vec![]
    };
    let is_selector = |key: &str| {
        domains
            .iter()
            .any(|d| selector::role(&d.mechanism) == Some(key))
    };
    if edits.iter().any(|change| is_selector(&change.input)) {
        return Err(invalid());
    }
    let receipts = if matches!(path.target, ProgressionSubject::Record { .. })
        || !path.answers.is_empty() && matches!(path.target, ProgressionSubject::Choice { .. })
    {
        reader.selection_receipts(&owner)?
    } else {
        vec![]
    };
    let origin = contributions::origin(reader, path, &receipts)?;
    let mut questions = inputs::questions(reader, &owner, &domains, &receipts, path)?;
    inputs::validate(&questions, &path.answers)?;
    // Negative and stage-only operands require an actual producer. A
    // copied manual exclusion is never evidence for a scoped result.
    for q in questions.iter().filter(|q| !q.editable) {
        if let Some(values) = path.answers.get(&q.key)
            && (values.len() != 1
                || !origin.as_ref().is_some_and(|(key, _)| {
                    *key == q.key || (q.key == contributions::PRIOR && *key == "dedication-mind")
                }))
        {
            return Err(invalid());
        }
    }
    for change in edits {
        // Only the final edit may invalidate a dependent choice. Replaying
        // current selections must never silently replace an earlier answer.
        if !result.cleared.is_empty() {
            return Err(invalid());
        }
        inputs::apply(change, &questions, &mut path.answers)?;
        if origin
            .as_ref()
            .is_some_and(|(name, _)| *name == change.input)
        {
            path.origin = None;
            // Detaching from the producer also removes its dependent evidence,
            // even if a different producer can offer the same spell.
            if let Some(picks) = path.answers.remove(contributions::PRIOR)
                && let Some(q) = questions.iter().find(|q| q.key == contributions::PRIOR)
            {
                result
                    .cleared
                    .extend(picks.iter().map(|v| q.values[v].clone()));
            }
        }
        let revised = inputs::questions(reader, &owner, &domains, &receipts, path)?;
        inputs::reconcile(&questions, &revised, &mut path.answers, &mut result.cleared);
        questions = if result.cleared.is_empty() {
            revised
        } else {
            inputs::questions(reader, &owner, &domains, &receipts, path)?
        };
        inputs::validate(&questions, &path.answers)?;
    }
    for question in &questions {
        if is_selector(&question.key) {
            continue;
        }
        if !question.editable {
            if let Some(picks) = path.answers.get(&question.key) {
                result
                    .inherited
                    .extend(picks.iter().map(|v| question.values[v].clone()));
            }
            continue;
        }
        let (text, offset) = query
            .filter(|(k, _, _)| *k == question.key)
            .map(|(_, s, o)| (s, o))
            .unwrap_or(("", 0));
        let mut view = question.view(&path.answers, text, offset)?;
        if let Some(input) = &question.spell_input {
            result.contributions.spell_inputs.push((
                atlas_record::progression::SpellDependency::AncestryInnate,
                input.as_ref().clone(),
                view.origin.clone(),
            ));
        }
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
    inputs::spells::restrict(reader, &owner, &path.answers, &mut result)?;

    forward::bind(reader, &owner, &path.answers, &mut result.excluded);
    inputs::restrict(reader, &owner, &questions, &path.answers, &mut result);
    // Every read of this record, including a reverse provider count, must
    // exclude the same answers. Other subjects have their own domains.
    if matches!(path.target, ProgressionSubject::Record { .. }) && !result.excluded.is_empty() {
        reader
            .excluded
            .insert(owner, std::mem::take(&mut result.excluded));
    }
    Ok(result)
}

/// Only answers need to travel with a training witness. Reconstruct the
/// original record from the verified member and decision on return.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MemberInputs {
    answers: Answers,
    trace: Answers,
}
impl MemberInputs {
    pub(super) fn current(reader: &ChoiceProjection<'_>) -> Option<Self> {
        (!reader.answers.is_empty() || !reader.trace.is_empty()).then(|| Self {
            answers: reader.answers.clone(),
            trace: reader.trace.clone(),
        })
    }

    pub(super) fn restore(
        &self,
        retrieval: &AtlasRetrievalService,
        key: &RecordKey,
        scope: &ChoiceScope,
        counts: bool,
    ) -> AppServiceResult<(String, Option<usize>)> {
        if self.answers.is_empty() && self.trace.is_empty() {
            return Err(invalid());
        }
        let mut path = Path {
            target: ProgressionSubject::Record {
                record_key: key.to_string(),
            },
            base: Some(scope.encode()?),
            answers: self.answers.clone(),
            trace: self.trace.clone(),
            origin: None,
        };
        let mut reader = ChoiceProjection::focused(retrieval, Some(key), false)?;
        let resolved = resolve(&mut reader, &mut path, None, None)?;
        let binding = resolved.binding.as_ref().ok_or_else(invalid)?;
        let count = if counts {
            reader.member_count(key, Some(binding))?
        } else {
            None
        };
        Ok((path.encode()?.ok_or_else(invalid)?, count))
    }
}

pub(super) fn has_inputs(scope: &str) -> bool {
    scope.starts_with(PREFIX)
}

pub(super) fn record(
    reader: &mut ChoiceProjection<'_>,
    key: &RecordKey,
    scope: Option<&str>,
    origins: &mut collections::slots::Origins,
) -> AppServiceResult<Resolution> {
    if !scope.is_some_and(has_inputs) {
        if let Some(raw) = scope
            && let Some(link) = origin_for_visit(reader, key, raw, origins)?
        {
            reader.member_origin = Some(link);
            return Ok(Resolution::default());
        }
        return Ok(Resolution {
            binding: scope
                .map(|text| RecordBinding::resolve(reader, key, text))
                .transpose()?,
            ..Resolution::default()
        });
    }
    let target = ProgressionSubject::Record {
        record_key: key.to_string(),
    };
    let mut path = Path::parse(&target, scope)?;
    let result = resolve(reader, &mut path, None, None)?;
    reader.answers = path.answers;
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

/// Unwrap a qualified decision for the shared choice reader. The provider
/// itself remains an ordinary destination when drawn in reverse.
pub(super) fn choice(
    reader: &mut ChoiceProjection<'_>,
    request: &ProgressionSubjectRequest,
) -> AppServiceResult<ProgressionSubjectResult> {
    if !request
        .visit_scope
        .as_deref()
        .is_some_and(|s| s.starts_with(PREFIX))
    {
        return choices::subject(reader, request);
    }
    let mut path = Path::parse(
        &ProgressionSubject::Choice {
            key: request.key.clone(),
        },
        request.visit_scope.as_deref(),
    )?;
    resolve(reader, &mut path, None, None)?;
    let mut inner = request.clone();
    inner.visit_scope = path.base;
    reader.answers = path.answers;
    let mut result = choices::subject(reader, &inner)?;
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
    Ok(result)
}

fn restricts_record(
    reader: &ChoiceProjection<'_>,
    member: &RecordKey,
    binding: &RecordBinding,
) -> AppServiceResult<bool> {
    if !binding.ordinary() {
        return Ok(true);
    }
    // An ordinary member can still be limited to a specific acquisition
    // role. Offer a way back only if that hides an actual consequence.
    let Some(input) = binding.input() else {
        return Ok(false);
    };
    Ok(reader
        .contributed_paths(member)?
        .iter()
        .any(|path| !input.permits(path)))
}

/// Navigation out of a restricted visit is useful only when there is
/// information the current path cannot show.
fn general(context: &mut ProgressionPathContextView, title: &str) {
    context.exits.push(ProgressionLinkView {
        proposition: None,
        step: None,
        offer_maximum: None,
        subject: context.target.clone(),
        title: title.into(),
        witness: format!("general:{}", id(&context.target)),
        role: ProgressionLinkRole::General,
        visit_scope: None,
        option_count: None,
        qualifications: vec![],
    });
}

pub(super) fn input_options(
    view: ProgressionInputView,
    query: &str,
    offset: usize,
) -> ProgressionSubjectResult {
    ProgressionSubjectResult::InputOptions {
        input: view.key,
        query: query.into(),
        offset,
        total: view.total,
        options: view.options,
        next_offset: view.next_offset,
    }
}

pub(super) fn context(
    retrieval: &AtlasRetrievalService,
    request: &ProgressionSubjectRequest,
) -> AppServiceResult<Option<ProgressionSubjectResult>> {
    read_context(retrieval, request, None)
}

pub(super) fn read_context(
    retrieval: &AtlasRetrievalService,
    request: &ProgressionSubjectRequest,
    replay: Option<&[ProgressionInputEdit]>,
) -> AppServiceResult<Option<ProgressionSubjectResult>> {
    use ProgressionSubjectRead as Read;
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
        _ => return Ok(None),
    };
    if id(target) != request.key {
        return Err(invalid());
    }
    if collections::slots::is_key(&request.key) {
        if !matches!(target, ProgressionSubject::Choice { .. }) {
            return Err(invalid());
        }
        let reader = ChoiceProjection::focused(retrieval, None, false)?;
        return collections::slots::context(&reader, request, edit, query).map(Some);
    }
    let mut path = Path::parse(target, request.visit_scope.as_deref())?;
    if selector::is_key(&request.key) {
        if !matches!(target, ProgressionSubject::Choice { .. }) {
            return Err(invalid());
        }
        let reader = ChoiceProjection::focused(retrieval, None, false)?;
        return selector::context(&reader, path, edit, query).map(Some);
    }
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
        .is_some_and(|r| r.pack().as_str() == "ancestries" || path.base.is_some())
        || request.key == BuildChoice::Ancestry.id()
        || matches!(target, ProgressionSubject::Pool { .. });
    let mut reader = ChoiceProjection::focused(retrieval, root.as_ref(), ancestry)?;
    // A checked literal spell choice can have a local question even when
    // the provider has no earlier spell selection in its prepared terms.
    if replay.is_some()
        && !root.as_ref().is_some_and(|key| {
            reader.catalog.spell_dependencies(key).next().is_some()
                || reader.catalog.from_provider(key).any(|route| {
                    route.decision.mode == Terms::Literal
                        && !route.candidates.is_empty()
                        && inputs::local_key(key, &route.decision).is_some()
                })
        })
    {
        return Ok(None);
    }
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
        && (!path.answers.is_empty() || edit.is_some() || replay.is_some_and(|e| !e.is_empty()))
    {
        Some(choices::totals::count(&reader, key)?)
    } else {
        None
    };
    let (input_edit, pool_edit) = if matches!(target, ProgressionSubject::Pool { .. })
        || matches!(target,ProgressionSubject::Requirement{key} if matches!(collections::key(key)?,Some(PoolKey::Spells(_))))
    {
        (None, edit)
    } else {
        (edit, None)
    };
    let resolved = if let Some(edits) = replay {
        resolve_edits(&mut reader, &mut path, edits, query)?
    } else {
        resolve(&mut reader, &mut path, input_edit, query)?
    };
    if let Some((input, query, offset)) = query {
        // A CLI continuation also needs all of the prior answers to issue
        // its next command. Keep the requested page in that same context.
        if replay.is_some() {
            if !resolved.controls.iter().any(|control| control.key == input) {
                return Err(invalid());
            }
        } else {
            let view = resolved
                .controls
                .into_iter()
                .find(|c| c.key == input)
                .ok_or_else(invalid)?;
            return Ok(Some(input_options(view, query, offset)));
        }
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
        collection: false,
        levels: vec![],
        level: None,
        offer_maximum: None,
        exits: resolved.exits,
        cleared: resolved.cleared,
        recovery: None,
    };
    if let ProgressionSubject::Requirement { key } = target
        && collections::key(key)?.is_none()
        && let Some(raw) = path.base.as_deref()
        && super::facts::scoped_requirement(raw)?
    {
        general(&mut context, "View general requirement");
    }
    if let Some(key) = root {
        if let Some(binding) = &resolved.binding
            && restricts_record(&reader, &key, binding)?
        {
            general(&mut context, "View general progression");
        } else if let Some(source) = &reader.member_origin
            && choices::more_sources(&reader, &key, source)?
        {
            general(&mut context, "View all sources");
        }
        let titles = record_summaries(&reader, [&key])?;
        let title = record_title(titles.get(&key).ok_or_else(invalid)?);
        // The picked spell owns its scoped continuation. It has no editable
        // answers of its own and must keep its identity on a cold graph.
        if !context.controls.is_empty() || !resolved.inherited.is_empty() {
            let mut spells = reader.immediate_spell_offers(&BTreeSet::from([key.clone()]))?;
            if !path.answers.is_empty() {
                let mut eligible = Vec::new();
                for offer in spells {
                    if inputs::learning::spell_answers(&reader, &offer, &path.answers)?.is_some() {
                        eligible.push(offer);
                    }
                }
                spells = eligible;
            }
            let destinations =
                reader.record_destinations(&key, resolved.binding.as_ref(), &spells)?;
            context.option_count = (destinations.total > 0).then_some(destinations.total);
            if context.option_count.is_none()
                && !path.answers.is_empty()
                && (broad.flatten().is_some()
                    || reader
                        .catalog
                        .from_provider(&key)
                        .any(|r| r.candidates.is_empty()))
            {
                let reason = "No options match this path. Change or clear an earlier answer to see alternatives.";
                context.empty_reason = Some(reason.into());
            }
            context.anchor = Some(ProgressionLinkView {
                proposition: None,
                step: None,
                offer_maximum: None,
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
        if step.member.is_some() || step.fact.is_some() {
            let unbound = ChoiceScope {
                provider: None,
                route: None,
                prior: None,
                member: None,
                fact: None,
                choice: step.choice,
            };
            let available = step.routes(&reader.catalog);
            if unbound.routes(&reader.catalog).iter().any(|route| {
                !available
                    .iter()
                    .any(|r| r.provider == route.provider && r.decision == route.decision)
            }) {
                general(&mut context, "View all sources");
            }
        }
        if step.provider.is_some() {
            if let Ok(route) = step.active(&reader.catalog) {
                let n = step.candidates(&reader.catalog, route).len();
                context.option_count = (n > 0).then_some(n);
                // Followed deities narrow a cause, but are never questions
                // on the cause itself. Keep the provider and any traced member.
                if step.choice == BuildChoice::Cause && step.prior.is_some() {
                    let broad = ChoiceScope {
                        prior: None,
                        ..step.clone()
                    };
                    let count = broad.candidates(&reader.catalog, route).len();
                    if count > n {
                        let mut link = choices::link(&broad, None, Some(count))?;
                        link.step = Some(broad.step(&reader.catalog, route, &path.answers)?);
                        link.role = ProgressionLinkRole::Broader;
                        link.title = "View all causes".into();
                        context.exits.push(link);
                    }
                }
            } else if edit.is_some() {
                context.recovery = Some(ProgressionLinkView {
                    proposition: None,
                    step: None,
                    offer_maximum: None,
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
    reader.answers = path.answers;
    collections::describe(&reader, &mut context, path.base.as_deref(), pool_edit)?;
    Ok(Some(ProgressionSubjectResult::PathContext {
        context: Box::new(context),
    }))
}
#[cfg(test)]
mod tests;
