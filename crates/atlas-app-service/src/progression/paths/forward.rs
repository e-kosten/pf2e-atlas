//! Resolve forward continuations by matching a checked decision and its
//! contributed outcomes. A reverse edge to the same record is not a choice.
use super::super::graph::Input;
use super::*;
use atlas_domain::{DeferredGrantScope as Scope, Effect};
use atlas_search::BuildRoute;
use contributions::{PRIOR, role};

fn selected(route: &BuildRoute, answers: &Answers) -> Option<&'static str> {
    let kind = Input::selected(route)?;
    // A provider may also ask about previous selections in the same family.
    // Only bind the role which this offer itself supplies.
    let name = match kind {
        Input::DedicationMind => role(Scope::PsychicFirstCantrip).0,
        Input::DedicationImplement => role(Scope::ThaumaturgeDedication).0,
        Input::DedicationWay | Input::ClassWay => role(Scope::GunslingerWay).0,
        _ => return None,
    };
    answers.contains_key(name).then_some(name)
}

pub(super) fn bind(
    reader: &mut ChoiceProjection<'_>,
    owner: &RecordKey,
    answers: &Answers,
    excluded: &mut BTreeSet<RecordKey>,
) -> AppServiceResult<()> {
    for route in reader
        .catalog
        .routes
        .iter_mut()
        .filter(|r| r.provider == *owner)
    {
        let Some(key) = selected(route, answers) else {
            continue;
        };
        route.candidates.retain(|k| {
            if answers[key].contains(&k.to_string()) {
                true
            } else {
                excluded.insert(k.clone());
                false
            }
        });
    }
    Ok(())
}

pub(super) fn decision(route: &BuildRoute, answers: &Answers) -> Answers {
    let Some(name) = selected(route, answers) else {
        return Answers::new();
    };
    answers
        .iter()
        .filter(|(k, _)| *k == name || *k == PRIOR)
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

pub(super) fn start(
    reader: &ChoiceProjection<'_>,
    owner: &RecordKey,
) -> AppServiceResult<Option<(ChoiceScope, Answers)>> {
    if reader.answers.is_empty() {
        return Ok(None);
    }
    for route in reader.catalog.from_provider(owner) {
        let Some(name) = selected(route, &reader.answers) else {
            continue;
        };
        let Some(choice) = route.decision.choice else {
            continue;
        };
        let member = RecordKey::parse(reader.answers[name].first().ok_or_else(invalid)?)
            .map_err(|_| invalid())?;
        if !route.candidates.contains(&member) {
            return Err(invalid());
        }
        return Ok(Some((
            ChoiceScope {
                provider: Some(owner.clone()),
                member: Some(member),
                fact: None,
                prior: None,
                choice,
                route: ChoiceScope::discriminator(&reader.catalog, route),
            },
            decision(route, &reader.answers),
        )));
    }
    Ok(None)
}

/// Project the actual inputs of this provider's decision onto its members.
/// Keep these separate from the selected record's own local controls.
fn choice_inputs(route: &BuildRoute, answers: &Answers) -> Answers {
    let mut values = decision(route, answers);
    if let Some(choice) = route.decision.choice
        && let Some((name, _, _)) = inputs::previous(choice, route.decision.mode)
        && let Some(earlier) = answers.get(name)
    {
        values.insert(name.into(), earlier.clone());
    }
    values
}

pub(in crate::progression) fn member(
    reader: &ChoiceProjection<'_>,
    route: &BuildRoute,
    action: &mut ProgressionLinkView,
) -> AppServiceResult<()> {
    let trace = choice_inputs(route, &reader.answers);
    if !trace.is_empty() {
        let mut path = Path::parse(&action.subject, action.visit_scope.as_deref())?;
        path.trace = trace;
        action.visit_scope = path.encode()?;
    }
    Ok(())
}

/// Re-evaluate a copied selection exactly as the originating choice. The
/// trace only exists on a member and cannot itself contain a nested path.
/// Re-check the selected member after applying all exclusions.
pub(super) fn restore_trace(
    reader: &mut ChoiceProjection<'_>,
    path: &Path,
) -> AppServiceResult<()> {
    let ProgressionSubject::Record { record_key } = &path.target else {
        return Err(invalid());
    };
    if path.origin.is_some() || path.arrival.is_some() {
        return Err(invalid());
    }
    let scope = ChoiceScope::parse(path.base.as_deref().ok_or_else(invalid)?)?;
    let route = scope.active(&reader.catalog)?;
    if scope.member.as_ref().map(ToString::to_string).as_ref() != Some(record_key)
        || choice_inputs(route, &path.trace) != path.trace
    {
        return Err(invalid());
    }
    let mut origin = Path::parse(
        &ProgressionSubject::Choice {
            key: scope.choice.id().into(),
        },
        path.base.as_deref(),
    )?;
    origin.answers.clone_from(&path.trace);
    resolve(reader, &mut origin, None, None)?;
    scope.active(&reader.catalog)?;
    if path.trace.contains_key(PRIOR)
        && Destinations::load(reader, &scope, &path.trace)?.retained != path.trace
    {
        return Err(invalid());
    }
    reader.trace.clone_from(&path.trace);
    Ok(())
}

/// Some answers open a collection instead of the member's record. Bind
/// the same checked member and its return link at that boundary as well.
pub(in crate::progression) fn pool_choice(
    reader: &ChoiceProjection<'_>,
    raw: &str,
    member: &RecordKey,
) -> AppServiceResult<(ChoiceScope, Option<ProgressionLinkView>)> {
    let path = Path::parse(
        &ProgressionSubject::Record {
            record_key: member.to_string(),
        },
        Some(raw),
    )?;
    let scope = ChoiceScope::parse(path.base.as_deref().ok_or_else(invalid)?)?;
    if !path.answers.is_empty()
        || path.origin.is_some()
        || path.arrival.is_some()
        || scope.member.as_ref() != Some(member)
    {
        return Err(invalid());
    }
    if path.trace.is_empty() {
        return Ok((scope, None));
    }
    let mut original = ChoiceProjection::focused(reader, Some(member), true)?;
    restore_trace(&mut original, &path)?;
    let route = scope.active(&original.catalog)?;
    let mut link = choices::link(
        &scope,
        Some(route),
        Some(scope.candidates(&original.catalog, route).len()),
    )?;
    return_to_choice(&original, &mut link)?;
    Ok((scope, Some(link)))
}

pub(in crate::progression) fn return_to_choice(
    reader: &ChoiceProjection<'_>,
    link: &mut ProgressionLinkView,
) -> AppServiceResult<()> {
    if !reader.trace.is_empty() {
        let mut origin = Path::parse(&link.subject, link.visit_scope.as_deref())?;
        origin.answers.clone_from(&reader.trace);
        link.visit_scope = origin.encode()?;
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct Destinations {
    pub(super) visits: BTreeMap<String, Path>,
    retained: Answers,
}
impl Destinations {
    pub(super) fn load(
        reader: &ChoiceProjection<'_>,
        origin: &ChoiceScope,
        answers: &Answers,
    ) -> AppServiceResult<Self> {
        let step = origin.active(&reader.catalog)?;
        let input = Input::selected(step).ok_or_else(invalid)?;
        let member = origin.member.as_ref().ok_or_else(invalid)?;
        let paths = reader.contributed_paths(member)?;
        let mut dependencies = dependencies::Dependencies::default();
        let mut supplied = answers.clone();
        let mut first_picks = BTreeMap::new();
        let mut consumers = BTreeSet::new();
        for path in &paths {
            let Effect::Receive(receipt) = &path.outcome else {
                continue;
            };
            let Some(c) = &receipt.contributor else {
                continue;
            };
            if c.producer != *member || !input.permits_input(c) {
                continue;
            }
            let name = role(c.scope).0;
            supplied
                .entry(name.into())
                .or_default()
                .insert(member.to_string());
            if path.record == step.provider {
                if c.scope == Scope::PsychicFirstCantrip && path.condition.is_none() {
                    first_picks.insert(receipt.target.clone(), name);
                }
                continue;
            }
            consumers.insert(path.record.clone());
            dependencies.through(member, &path.record);
            dependencies.consumes(&path.record, name, member.to_string());
            // The second implement completes a pair for additive benefits.
            // A third or a remaining implement is a separate, singular role.
            if c.scope == Scope::ThaumaturgeImplement
                && let Some((earlier, _, _)) = inputs::previous(origin.choice, step.decision.mode)
                && let Some(prior) = answers.get(earlier)
            {
                supplied
                    .entry(name.into())
                    .or_default()
                    .extend(prior.iter().cloned());
                for value in prior {
                    dependencies.consumes(&path.record, name, value.clone());
                }
            }
            // Join to the earlier question by its actual identity. Neither a
            // matching label nor an unrelated grant of the same spell counts.
            for earlier in &paths {
                if earlier.record == step.provider
                    && earlier.condition.is_none()
                    && let Effect::Receive(first) = &earlier.outcome
                    && receipt.matches_prior_cantrip(first)
                {
                    dependencies.consumes(&path.record, PRIOR, first.target.to_string());
                    dependencies.through(&first.target, &path.record);
                }
            }
        }
        let mut projected = dependencies.project(&supplied);
        let retained = projected.remove(member).unwrap_or_default();
        let mut visits = BTreeMap::new();
        let mut emit = |key: RecordKey, answers: Answers| {
            visits.insert(
                key.to_string(),
                Path {
                    target: ProgressionSubject::Record {
                        record_key: key.to_string(),
                    },
                    origin: Some(origin.clone()),
                    trace: Answers::new(),
                    arrival: None,
                    base: None,
                    answers,
                },
            );
        };
        for key in consumers {
            if let Some(values) = projected.remove(&key) {
                emit(key, values);
            }
        }
        for (key, name) in first_picks {
            let answers = Answers::from([
                (name.to_owned(), BTreeSet::from([member.to_string()])),
                (PRIOR.into(), BTreeSet::from([key.to_string()])),
            ]);
            emit(key, answers);
        }
        Ok(Self { visits, retained })
    }

    fn link(
        &self,
        reader: &ChoiceProjection<'_>,
        key: &str,
        counts: bool,
    ) -> AppServiceResult<Option<(String, Option<usize>)>> {
        let Some(path) = self.visits.get(key) else {
            return Ok(None);
        };
        let key = RecordKey::parse(key).map_err(|_| invalid())?;
        let count = if counts {
            let mut projection = ChoiceProjection::focused(reader, Some(&key), false)?;
            let resolved = resolve(&mut projection, &mut path.clone(), None, None)?;
            projection.excluded.insert(key.clone(), resolved.excluded);
            choices::totals::count(&projection, &key)?
        } else {
            None
        };
        Ok(Some((path.encode()?.ok_or_else(invalid)?, count)))
    }

    pub(super) fn options(
        &self,
        reader: &ChoiceProjection<'_>,
        entries: &mut [ProgressionAccessEntryView],
        counts: bool,
    ) -> AppServiceResult<()> {
        for entry in entries {
            if let Some((scope, count)) = self.link(reader, &entry.navigation.record_key, counts)? {
                entry.option_count = count;
                let Some(route) = entry.routes.first() else {
                    continue;
                };
                entry.actions.push(ProgressionLinkView {
                    role: ProgressionLinkRole::Decision,
                    witness: route.id.clone(),
                    subject: ProgressionSubject::Record {
                        record_key: entry.navigation.record_key.clone(),
                    },
                    title: entry.title.clone(),
                    option_count: count,
                    visit_scope: Some(scope),
                    section: None,
                    qualifications: vec![],
                });
            }
        }
        Ok(())
    }
}

pub(in crate::progression) fn attach(
    reader: &ChoiceProjection<'_>,
    owner: &RecordKey,
    result: &mut ProgressionResult,
    counts: bool,
) -> AppServiceResult<()> {
    let Some((origin, answers)) = start(reader, owner)? else {
        return Ok(());
    };
    let routes = Destinations::load(reader, &origin, &answers)?;
    let entries = |rows: &mut [ProgressionEntryView]| -> AppServiceResult<()> {
        for row in rows {
            if let Some((scope, count)) = routes.link(reader, &row.navigation.record_key, counts)? {
                row.visit_scope = Some(scope);
                row.option_count = count;
            }
        }
        Ok(())
    };
    let graph = |page: &mut ProgressionGraphPageView| -> AppServiceResult<()> {
        entries(&mut page.record_routes)?;
        entries(&mut page.dependents)?;
        for link in &mut page.links {
            let node = &mut link.neighbor;
            if let ProgressionSubject::Record { record_key } = &node.subject
                && let Some((scope, count)) = routes.link(reader, record_key, counts)?
            {
                node.visit_scope = Some(scope);
                node.option_count = count;
            }
        }
        Ok(())
    };
    match result {
        ProgressionResult::FeatGroups { page, .. } => {
            for group in &mut page.groups {
                routes.options(reader, &mut group.entries, counts)?;
            }
        }
        ProgressionResult::RequiredBy { page } => entries(&mut page.entries)?,
        ProgressionResult::Overview(view) => {
            entries(&mut view.required_by.entries)?;
            if let Some(outgoing) = &mut view.outgoing {
                graph(outgoing)?
            }
            if let Some(pool) = &mut view.pool_preview {
                routes.options(reader, &mut pool.page.entries, counts)?
            }
        }
        ProgressionResult::Graph {
            direction: ProgressionPathDirection::Outgoing,
            page,
            ..
        } => graph(page)?,
        ProgressionResult::Pool(pool) => routes.options(reader, &mut pool.page.entries, counts)?,
        _ => {}
    }
    Ok(())
}

/// A first-stage answer is also an explorable record. Reconstruct its
/// selection and expose the matching downstream provider on this visit.
pub(super) fn picked(
    reader: &ChoiceProjection<'_>,
    path: &Path,
    owner: &RecordKey,
) -> AppServiceResult<Option<Resolution>> {
    let Some(origin) = &path.origin else {
        return Ok(None);
    };
    if !path
        .answers
        .get(PRIOR)
        .is_some_and(|set| set.contains(&owner.to_string()))
    {
        return Ok(None);
    }
    if path.base.is_some() || path.arrival.is_some() {
        return Err(invalid());
    }
    super::super::facts::validate_choice(reader, origin)?;
    let routes = Destinations::load(reader, origin, &path.answers)?;
    if !routes
        .visits
        .get(&owner.to_string())
        .is_some_and(|actual| actual.answers == path.answers)
    {
        return Err(invalid());
    }
    let mut result = Resolution::default();
    let mut keys = Vec::new();
    for (id, child) in &routes.visits {
        if id != &owner.to_string() && child.answers.get(PRIOR) == path.answers.get(PRIOR) {
            keys.push(RecordKey::parse(id).map_err(|_| invalid())?);
        }
    }
    let titles = record_summaries(reader, &keys)?;
    for key in keys {
        let (address, count) = routes
            .link(reader, &key.to_string(), true)?
            .ok_or_else(invalid)?;
        result.exits.push(ProgressionLinkView {
            title: format!(
                "Continue to {}",
                record_title(titles.get(&key).ok_or_else(invalid)?)
            ),
            witness: format!("continue:{owner}:{key}"),
            role: ProgressionLinkRole::Decision,
            visit_scope: Some(address),
            option_count: count,
            section: None,
            subject: ProgressionSubject::Record {
                record_key: key.to_string(),
            },
            qualifications: vec![],
        });
    }
    Ok(Some(result))
}
