//! Collect the actual projected rows, preserving each occurrence's scope.
//! Never derive a count from one preview or the number of visible witnesses.
use super::*;
use atlas_domain::{AccessSelection, Effect, ReceiptRole};

pub(in crate::progression) struct Destinations<'a> {
    pub shared: BTreeMap<BuildChoice, Vec<&'a BuildRoute>>,
    pub local: Vec<&'a BuildRoute>,
    pub direct: BTreeSet<RecordKey>,
    pub total: usize,
    pub continuation: Option<super::super::paths::Continuation>,
}

pub(in crate::progression) fn gate_level(
    catalog: &BuildCatalog,
    selected: Option<&BuildRoute>,
) -> Option<u8> {
    selected
        .filter(|r| {
            r.decision.choice == Some(BuildChoice::Gate) && r.decision.mode == Terms::Standard
        })
        .map(|r| catalog.level(&r.provider).unwrap_or(1))
}

pub(super) fn destinations<'a>(
    catalog: &'a BuildCatalog,
    key: &RecordKey,
    ordinary: Option<&BuildOptions>,
    selected: Option<&BuildRoute>,
) -> Destinations<'a> {
    let mode = selected.map(|r| r.decision.mode);
    let gate_level = gate_level(catalog, selected);
    let mut shared = BTreeMap::new();
    let mut local = Vec::new();
    let mut direct = BTreeSet::new();
    let mut others = ordinary.map(|e| e.elective.clone()).unwrap_or_default();
    if restricted(catalog, key, mode) {
        // The ordinary member may award a feat for free. Only its
        // prerequisite links survive restricted selection. A first-level
        // choice is also visible as an immediate pick and counts once.
        let mut available = BTreeSet::new();
        if let Some(o) = ordinary {
            if mode != Some(Terms::Borrowed) {
                available.extend(o.dependents.iter().cloned());
            }
            if matches!(mode, Some(Terms::AdditionalOrder | Terms::AdditionalMuse)) {
                direct.clone_from(&o.starting);
            }
        }
        return Destinations {
            shared,
            local,
            direct,
            total: available.len(),
            continuation: None,
        };
    }
    for route in catalog
        .routes
        .iter()
        .filter(|r| r.provider == *key && !r.candidates.is_empty())
    {
        if route.decision.mode == Terms::SpellSource
            && route.decision.choice == Some(BuildChoice::Deity)
        {
            continue;
        }
        if let Some(choice) = route.decision.choice {
            shared.entry(choice).or_default().push(route);
            others.retain(|k| !route.candidates.contains(k));
        } else if route.decision.mode != Terms::Specialization || route.decision.via.is_some() {
            // The original school already exposes its declared offers.
            local.push(route);
            direct.extend(
                route
                    .candidates
                    .iter()
                    .filter(|k| {
                        gate_level.is_none_or(|max| catalog.level(k).is_some_and(|n| n <= max))
                    })
                    .cloned(),
            );
        }
    }
    others.extend(direct.iter().cloned());
    others.remove(key);
    let continuation =
        selected.and_then(|route| super::super::paths::continuation(catalog, route, key));
    let offers = ordinary.map_or(0, |o| o.separate_offers);
    let total = if let Some(next) = &continuation {
        if offers == 0 && others.is_empty() && shared.is_empty() {
            next.count
        } else {
            others.len() + shared.len() + 1
        }
    } else if offers == 0
        && others.is_empty()
        && shared.len() == 1
        && let Some([route]) = shared.values().next().map(Vec::as_slice)
    {
        // Summarize the alternatives behind a sole decision. Its named
        // destination still owns the members, even when nothing else follows.
        route.candidates.len()
    } else {
        others.len() + shared.len()
    };
    Destinations {
        shared,
        local,
        direct,
        total: total + offers,
        continuation,
    }
}

fn ranked_spell(choice: &ProgressionLinkView) -> bool {
    choice
        .step
        .as_ref()
        .and_then(|s| s.spell.as_ref())
        .is_some_and(|s| s.graph.is_some())
}

struct Row<'a> {
    key: RecordKey,
    selected: Option<&'a BuildRoute>,
    scope: Option<&'a str>,
    count: &'a mut Option<usize>,
    qualifications: Option<&'a mut Vec<String>>,
    facts: Option<&'a mut Vec<ProgressionLinkView>>,
}

#[derive(Default)]
struct Rows<'a>(Vec<Row<'a>>);
impl<'a> Rows<'a> {
    fn push(&mut self, id: &str, count: &'a mut Option<usize>) {
        if let Ok(key) = RecordKey::parse(id) {
            self.0.push(Row {
                key,
                count,
                selected: None,
                scope: None,
                qualifications: None,
                facts: None,
            })
        }
    }
    fn requirements(&mut self, tree: &'a mut [ProgressionRequirementView]) {
        for leaf in tree {
            match &mut leaf.body {
                ProgressionRequirementBody::AllOf { children }
                | ProgressionRequirementBody::AnyOf { children } => self.requirements(children),
                ProgressionRequirementBody::Record { .. }
                    if leaf.destination.is_none() && leaf.subject_key.is_none() =>
                {
                    if let Some(nav) = &leaf.navigation {
                        self.push(&nav.record_key, &mut leaf.option_count);
                    }
                }
                _ => {}
            }
        }
    }
    fn links(&mut self, links: &'a mut [ProgressionLinkView]) {
        for link in links {
            if link.role != ProgressionLinkRole::Reference
                && let ProgressionSubject::Record { record_key } = &link.subject
            {
                self.push(record_key, &mut link.option_count)
            }
        }
    }
    fn cards(&mut self, page: &'a mut ProgressionGraphPageView) {
        self.links(&mut page.facts);
        if let Some(decisions) = &mut page.decisions {
            self.links(&mut decisions.choices);
            self.links(&mut decisions.facts);
        }
        for entry in page.dependents.iter_mut().chain(&mut page.record_routes) {
            self.push(&entry.navigation.record_key, &mut entry.option_count);
            self.requirements(&mut entry.requirements);
        }
        for link in page.links.iter_mut().chain(&mut page.contributions) {
            self.node(&mut link.neighbor);
            if let Some(context) = &mut link.contribution {
                self.node(&mut context.provider);
                self.node(&mut context.input);
            }
        }
    }
    fn sources(&mut self, sources: &'a mut ProgressionChoiceSourcesView) {
        for row in &mut sources.entries {
            if !ranked_spell(&row.choice) {
                self.node(&mut row.provider);
            }
        }
    }
    fn node(&mut self, node: &'a mut ProgressionSubjectView) {
        if let ProgressionSubject::Record { record_key } = &node.subject
            && let Ok(key) = RecordKey::parse(record_key)
        {
            // A record with answers already has its count from its own projection.
            // Ordinary selections can still share the batch of downstream reads.
            if node
                .visit_scope
                .as_deref()
                .is_some_and(super::super::paths::has_inputs)
            {
                return;
            }
            self.0.push(Row {
                key,
                count: &mut node.option_count,
                selected: None,
                scope: node.visit_scope.as_deref(),
                qualifications: None,
                facts: None,
            });
        }
    }
    fn entries(&mut self, items: &'a mut [ProgressionEntryView]) {
        for item in items {
            self.push(&item.navigation.record_key, &mut item.option_count)
        }
    }
    fn pool(
        &mut self,
        items: &'a mut [ProgressionAccessEntryView],
        browse: bool,
        catalog: &BuildCatalog,
    ) {
        for item in items {
            if !item.routes.iter().any(offer) {
                continue;
            }
            let adopted = browse
                && item.routes.iter().any(|r| {
                    matches!(
                        r.mechanism,
                        ProgressionAccessMechanismView::Selectable {
                            selection: AccessSelection::AdoptedAncestryFeat { .. }
                        }
                    )
                });
            if adopted
                && let Ok(key) = RecordKey::parse(&item.navigation.record_key)
                && let Some(members) = catalog.native.get(&key)
            {
                item.option_count = (!members.is_empty()).then_some(members.len());
            } else {
                self.push(&item.navigation.record_key, &mut item.option_count);
            }
        }
    }
    fn graph(&mut self, page: &'a mut ProgressionGraphPageView) {
        self.entries(&mut page.dependents);
        for row in &mut page.record_routes {
            if row.routes.iter().any(offer) {
                self.push(&row.navigation.record_key, &mut row.option_count)
            }
        }
        for row in page.links.iter_mut().chain(&mut page.contributions) {
            if selectable(&row.route) {
                self.node(&mut row.neighbor)
            }
        }
    }
    fn apply(self, retrieval: &ChoiceProjection<'_>) -> AppServiceResult<()> {
        self.apply_counts(retrieval, false)
    }
    fn apply_counts(self, retrieval: &ChoiceProjection<'_>, ranked: bool) -> AppServiceResult<()> {
        if self.0.is_empty() {
            return Ok(());
        }
        let catalog = &retrieval.catalog;
        let keys = self.0.iter().map(|row| row.key.clone()).collect();
        let spells = retrieval.immediate_spell_offers(&keys)?;
        let counts = retrieval.options_with_spells(&keys, &spells)?;
        let expanded = (!catalog.deferred.is_disjoint(&keys))
            .then(|| retrieval.build_catalog(Some(&keys), None, false))
            .transpose()?;
        let catalog = expanded.as_ref().unwrap_or(catalog);
        for row in self.0 {
            let selected = row
                .scope
                .map(|s| ChoiceScope::parse(s)?.active(&retrieval.catalog))
                .transpose()?
                .or(row.selected);
            let dest = destinations(catalog, &row.key, counts.get(&row.key), selected);
            *row.count = (dest.total > 0
                && !(ranked && spells.iter().any(|o| o.provider == row.key)))
            .then_some(dest.total);
            if let Some(notes) = row.qualifications
                && selected.is_some_and(|r| {
                    matches!(
                        r.decision.mode,
                        Terms::AdditionalMuse | Terms::AdditionalOrder
                    )
                })
                && dest.direct.is_empty()
            {
                notes.push(NO_INITIAL_FEAT.into());
            }
            if let (Some(facts), Some(next)) = (row.facts, dest.continuation) {
                facts.push(next.link(catalog, true)?);
            }
        }
        Ok(())
    }
}

fn elective(receipt: &atlas_domain::Receipt) -> bool {
    receipt.role == ReceiptRole::Offer
        && !matches!(
            receipt.spell,
            Some(atlas_domain::SpellBenefit::ClericList { .. })
        )
}
pub(super) fn offer(route: &ProgressionAccessOccurrenceView) -> bool {
    route.award.as_ref().map_or_else(
        || route.kind == ProgressionAccessRole::Offer,
        |award| elective(&award.receipt),
    )
}
pub(super) fn selectable(route: &ProgressionPathAccessView) -> bool {
    match route {
        ProgressionPathAccessView::Access(a) => offer(a),
        ProgressionPathAccessView::Relation(link) => match &link.kind {
            ProgressionPathAccessKind::CompanionChoice { .. }
            | ProgressionPathAccessKind::HeritageChoice {} => true,
            ProgressionPathAccessKind::Effect { outcome } => {
                matches!(&outcome.effect,Effect::Receive(r) if elective(r))
            }
            _ => false,
        },
    }
}
pub(in crate::progression) fn count(
    reader: &ChoiceProjection<'_>,
    key: &RecordKey,
) -> AppServiceResult<Option<usize>> {
    let mut value = None;
    let mut rows = Rows::default();
    rows.push(&key.to_string(), &mut value);
    rows.apply(reader)?;
    Ok(value)
}

/// Match the positive badge on an ordinary feat option, before paging.
pub(in crate::progression) fn positive(
    reader: &ChoiceProjection<'_>,
    keys: &BTreeSet<RecordKey>,
) -> AppServiceResult<BTreeSet<RecordKey>> {
    let mut values: BTreeMap<_, _> = keys.iter().map(|k| (k.clone(), None)).collect();
    let mut rows = Rows::default();
    for (key, value) in &mut values {
        rows.push(&key.to_string(), value);
    }
    rows.apply(reader)?;
    Ok(values
        .into_iter()
        .filter_map(|(key, value)| value.map(|_| key))
        .collect())
}

pub(in crate::progression) fn pool_page(
    reader: &ChoiceProjection<'_>,
    options: &mut ProgressionAccessPageView,
) -> AppServiceResult<()> {
    let mut rows = Rows::default();
    for item in &mut options.entries {
        rows.push(&item.navigation.record_key, &mut item.option_count)
    }
    rows.apply(reader)
}
pub(super) fn candidates(
    retrieval: &ChoiceProjection<'_>,
    page: &mut ProgressionAccessPageView,
    selected: Option<&BuildRoute>,
    counts: bool,
) -> AppServiceResult<()> {
    let mut rows = Rows::default();
    for item in &mut page.entries {
        let key = RecordKey::parse(&item.navigation.record_key).map_err(|_| invalid())?;
        if let Some(route) = selected
            && route.decision.choice == Some(BuildChoice::Ancestry)
        {
            if counts {
                item.option_count = ancestry_count(&retrieval.catalog, &key, route);
            }
        } else if counts {
            rows.0.push(Row {
                key,
                count: &mut item.option_count,
                selected,
                scope: None,
                qualifications: Some(&mut item.qualifications),
                facts: Some(&mut item.facts),
            });
        } else if let Some(route) = selected
            && let Some(next) = super::super::paths::continuation(&retrieval.catalog, route, &key)
        {
            item.facts.push(next.link(&retrieval.catalog, false)?);
        }
    }
    rows.apply(retrieval)
}

pub(super) fn ancestry_count(
    catalog: &BuildCatalog,
    key: &RecordKey,
    route: &BuildRoute,
) -> Option<usize> {
    let members = catalog.native.get(key)?;
    let count = members.len() - usize::from(members.contains(&route.provider));
    (count > 0).then_some(count)
}

pub(super) fn record(
    retrieval: &ChoiceProjection<'_>,
    result: &mut ProgressionResult,
    browse: bool,
    ranked: bool,
) -> AppServiceResult<()> {
    let mut rows = Rows::default();
    match result {
        ProgressionResult::Overview(view) => {
            rows.requirements(&mut view.prerequisites);
            rows.links(&mut view.available_through.choices);
            rows.links(&mut view.facts);
            rows.entries(&mut view.required_by.entries);
            if let Some(page) = &mut view.outgoing {
                rows.graph(page)
            }
            if let Some(pool) = &mut view.pool_preview {
                rows.pool(&mut pool.page.entries, browse, &retrieval.catalog)
            }
        }
        ProgressionResult::GraphRoot { prerequisites, .. }
        | ProgressionResult::Prerequisites { prerequisites } => rows.requirements(prerequisites),
        ProgressionResult::RequiredBy { page } => {
            for item in &mut page.entries {
                rows.requirements(&mut item.requirements);
                rows.push(&item.navigation.record_key, &mut item.option_count);
            }
        }
        ProgressionResult::AvailableThrough(view) => rows.links(&mut view.choices),
        ProgressionResult::Graph { page, .. } => rows.cards(page),
        ProgressionResult::Pool(pool) => {
            rows.pool(&mut pool.page.entries, browse, &retrieval.catalog)
        }
        ProgressionResult::SearchMatches(_)
        | ProgressionResult::DirectOptions { .. }
        | ProgressionResult::AccessProviders { .. }
        | ProgressionResult::AncestryRoutes { .. } => {}
    }
    rows.apply_counts(retrieval, ranked)
}
pub(in crate::progression) fn subject(
    retrieval: &ChoiceProjection<'_>,
    result: &mut ProgressionSubjectResult,
) -> AppServiceResult<()> {
    let mut rows = Rows::default();
    match result {
        ProgressionSubjectResult::Overview {
            incoming, outgoing, ..
        } => {
            rows.cards(incoming);
            rows.cards(outgoing);
        }
        ProgressionSubjectResult::Connections { page, .. } => rows.cards(page),
        ProgressionSubjectResult::ChoiceOverview {
            sources, active, ..
        } => {
            rows.sources(sources);
            if let Some(current) = active
                && !ranked_spell(&current.choice)
            {
                rows.node(&mut current.provider);
            }
        }
        ProgressionSubjectResult::ChoiceSources { page, .. } => rows.sources(page),
        ProgressionSubjectResult::ChoiceMembers { .. }
        | ProgressionSubjectResult::ChoiceOptions { .. }
        | ProgressionSubjectResult::PathContext { .. }
        | ProgressionSubjectResult::SpellPaths { .. }
        | ProgressionSubjectResult::InputOptions { .. } => {}
    }
    // A path can narrow the provider's own candidates down to zero.
    // The source links themselves open the unbound provider.
    if !rows.0.is_empty() && !retrieval.answers.is_empty() {
        let general = ChoiceProjection::focused(retrieval, None, false)?;
        return rows.apply(&general);
    }
    rows.apply(retrieval)
}
pub(in crate::progression) fn directory(
    retrieval: &ChoiceProjection<'_>,
    groups: &mut [ProgressionDirectoryGroupView],
) -> AppServiceResult<()> {
    let mut rows = Rows::default();
    for group in groups
        .iter_mut()
        .filter(|g| matches!(g.key.as_str(), "versatile" | "unlinked"))
    {
        for entry in &mut group.entries {
            if !entry.explorable
                && let ProgressionSubject::Record { record_key } = &entry.node.subject
                && RecordKey::parse(record_key).is_ok_and(|key| available(&retrieval.catalog, &key))
            {
                entry.explorable = true;
            }
            if entry.explorable {
                rows.node(&mut entry.node)
            }
        }
    }
    rows.apply(retrieval)
}

pub(in crate::progression) fn branches(
    retrieval: &ChoiceProjection<'_>,
    branches: &mut [ProgressionPrerequisiteBranchView],
) -> AppServiceResult<()> {
    let mut rows = Rows::default();
    for branch in branches {
        rows.requirements(&mut branch.prerequisites);
    }
    rows.apply(retrieval)
}
