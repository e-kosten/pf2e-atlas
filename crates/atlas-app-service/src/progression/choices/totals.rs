//! Collect the actual projected rows, preserving each occurrence's scope.
//! Never derive a count from one preview or the number of visible witnesses.
use super::*;
use atlas_domain::{AccessSelection, Effect, ReceiptRole};

pub(super) struct Destinations<'a> {
    pub shared: BTreeMap<BuildChoice, Vec<&'a BuildRoute>>,
    pub local: Vec<&'a BuildRoute>,
    pub direct: BTreeSet<RecordKey>,
    pub total: usize,
}

pub(super) fn destinations<'a>(
    catalog: &'a BuildCatalog,
    key: &RecordKey,
    ordinary: Option<&BuildOptions>,
    mode: Option<Terms>,
) -> Destinations<'a> {
    scoped(catalog, key, ordinary, mode, None)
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

pub(super) fn scoped<'a>(
    catalog: &'a BuildCatalog,
    key: &RecordKey,
    ordinary: Option<&BuildOptions>,
    mode: Option<Terms>,
    selected: Option<&BuildRoute>,
) -> Destinations<'a> {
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
        };
    }
    for route in catalog
        .routes
        .iter()
        .filter(|r| r.provider == *key && !r.candidates.is_empty())
    {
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
    let total = if others.is_empty()
        && shared.len() == 1
        && let Some([route]) = shared.values().next().map(Vec::as_slice)
    {
        direct.clone_from(&route.candidates);
        direct.len()
    } else {
        others.len() + shared.len()
    };
    Destinations {
        shared,
        local,
        direct,
        total,
    }
}

#[derive(Default)]
struct Rows<'a>(Vec<(RecordKey, Option<Terms>, &'a mut Option<usize>)>);
impl<'a> Rows<'a> {
    fn push(&mut self, id: &str, mode: Option<Terms>, slot: &'a mut Option<usize>) {
        if let Ok(key) = RecordKey::parse(id) {
            self.0.push((key, mode, slot))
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
                        self.push(&nav.record_key, None, &mut leaf.option_count);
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
                self.push(record_key, None, &mut link.option_count)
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
            self.push(&entry.navigation.record_key, None, &mut entry.option_count);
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
            self.node(&mut row.provider);
        }
    }
    fn node(&mut self, node: &'a mut ProgressionSubjectView) {
        if let ProgressionSubject::Record { record_key } = &node.subject {
            self.push(record_key, None, &mut node.option_count);
        }
    }
    fn entries(&mut self, items: &'a mut [ProgressionEntryView]) {
        for item in items {
            self.push(&item.navigation.record_key, None, &mut item.option_count)
        }
    }
    fn pool(&mut self, items: &'a mut [ProgressionAccessEntryView], browse: bool) {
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
            self.push(
                &item.navigation.record_key,
                adopted.then_some(Terms::Adopted),
                &mut item.option_count,
            )
        }
    }
    fn graph(&mut self, page: &'a mut ProgressionGraphPageView) {
        self.entries(&mut page.dependents);
        for row in &mut page.record_routes {
            if row.routes.iter().any(offer) {
                self.push(&row.navigation.record_key, None, &mut row.option_count)
            }
        }
        for row in page.links.iter_mut().chain(&mut page.contributions) {
            if selectable(&row.route) {
                self.node(&mut row.neighbor)
            }
        }
    }
    fn apply(self, retrieval: &ChoiceProjection<'_>) -> AppServiceResult<()> {
        if self.0.is_empty() {
            return Ok(());
        }
        let catalog = &retrieval.catalog;
        let keys = self
            .0
            .iter()
            .filter(|(key, mode, _)| !native(catalog, key, *mode))
            .map(|(k, _, _)| k.clone())
            .collect();
        let counts = retrieval.build_options(&keys)?;
        let expanded = (!catalog.deferred.is_disjoint(&keys))
            .then(|| retrieval.build_catalog(Some(&keys), None, false))
            .transpose()?;
        let catalog = expanded.as_ref().unwrap_or(catalog);
        for (key, mode, slot) in self.0 {
            let n = if native(catalog, &key, mode) {
                catalog.native[&key].len()
            } else {
                destinations(catalog, &key, counts.get(&key), mode).total
            };
            *slot = (n > 0).then_some(n);
        }
        Ok(())
    }
}
fn native(catalog: &BuildCatalog, key: &RecordKey, mode: Option<Terms>) -> bool {
    mode.is_some() && catalog.native.contains_key(key)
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
    rows.push(&key.to_string(), None, &mut value);
    rows.apply(reader)?;
    Ok(value)
}

pub(in crate::progression) fn pool_page(
    reader: &ChoiceProjection<'_>,
    options: &mut ProgressionAccessPageView,
) -> AppServiceResult<()> {
    let mut rows = Rows::default();
    for item in &mut options.entries {
        rows.push(&item.navigation.record_key, None, &mut item.option_count)
    }
    rows.apply(reader)
}
pub(super) fn candidates(
    retrieval: &ChoiceProjection<'_>,
    page: &mut ProgressionAccessPageView,
    mode: Terms,
    route: &BuildRoute,
) -> AppServiceResult<()> {
    if matches!(mode, Terms::AdditionalMuse | Terms::AdditionalOrder)
        || route.decision.choice == Some(BuildChoice::Gate)
    {
        let keys = page
            .entries
            .iter()
            .map(|r| RecordKey::parse(&r.navigation.record_key).map_err(|_| invalid()))
            .collect::<Result<BTreeSet<_>, _>>()?;
        let data = retrieval.build_options(&keys)?;
        let expanded = (!retrieval.catalog.deferred.is_disjoint(&keys))
            .then(|| retrieval.build_catalog(Some(&keys), None, false))
            .transpose()?;
        let catalog = expanded.as_ref().unwrap_or(&retrieval.catalog);
        for row in &mut page.entries {
            let key = RecordKey::parse(&row.navigation.record_key).map_err(|_| invalid())?;
            let dest = scoped(catalog, &key, data.get(&key), Some(mode), Some(route));
            row.option_count = (dest.total > 0).then_some(dest.total);
            if matches!(mode, Terms::AdditionalMuse | Terms::AdditionalOrder)
                && dest.direct.is_empty()
            {
                row.qualifications.push(NO_INITIAL_FEAT.into());
            }
        }
        return Ok(());
    }
    let mut rows = Rows::default();
    for item in &mut page.entries {
        rows.push(
            &item.navigation.record_key,
            Some(mode),
            &mut item.option_count,
        )
    }
    rows.apply(retrieval)
}
pub(super) fn record(
    retrieval: &ChoiceProjection<'_>,
    result: &mut ProgressionResult,
    browse: bool,
) -> AppServiceResult<()> {
    let mut rows = Rows::default();
    match result {
        ProgressionResult::Family(view) => {
            if let ProgressionFamilyDetails::Ancestry { choices } = &mut view.details {
                for node in choices {
                    rows.node(node)
                }
            }
        }
        ProgressionResult::Overview(view) => {
            rows.requirements(&mut view.prerequisites);
            rows.links(&mut view.available_through.choices);
            rows.links(&mut view.facts);
            rows.entries(&mut view.required_by.entries);
            if let Some(page) = &mut view.outgoing {
                rows.graph(page)
            }
            if let Some(pool) = &mut view.pool_preview {
                rows.pool(&mut pool.page.entries, browse)
            }
        }
        ProgressionResult::GraphRoot { prerequisites, .. }
        | ProgressionResult::Prerequisites { prerequisites } => rows.requirements(prerequisites),
        ProgressionResult::RequiredBy { page } => {
            for item in &mut page.entries {
                rows.requirements(&mut item.requirements);
                rows.push(&item.navigation.record_key, None, &mut item.option_count);
            }
        }
        ProgressionResult::AvailableThrough(view) => rows.links(&mut view.choices),
        ProgressionResult::Graph { page, .. } => rows.cards(page),
        ProgressionResult::Pool(pool) => rows.pool(&mut pool.page.entries, browse),
        ProgressionResult::FeatGroups { page, .. } => {
            for group in &mut page.groups {
                rows.pool(&mut group.entries, browse)
            }
        }
        _ => {}
    }
    rows.apply(retrieval)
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
            if let Some(current) = active {
                rows.node(&mut current.provider);
            }
        }
        ProgressionSubjectResult::ChoiceSources { page, .. } => rows.sources(page),
        ProgressionSubjectResult::ChoiceOptions { .. }
        | ProgressionSubjectResult::PathContext { .. }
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
