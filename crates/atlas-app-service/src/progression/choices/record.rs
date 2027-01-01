//! Decisions for one record visit. Each page requests only its applicable
//! directions. The overview shares one pool lookup across both directions.
use super::*;
use crate::progression::{collections, facts, paths};

pub(in crate::progression) struct RecordChoices<'a> {
    pub reader: &'a ChoiceProjection<'a>,
    pub key: &'a RecordKey,
    pub binding: Option<&'a RecordBinding>,
    pub counts: bool,
    pub ranked: bool,
}

fn instructions(reader: &ChoiceProjection<'_>, dest: &totals::Destinations<'_>) -> Vec<String> {
    let mut instructions = Vec::new();
    for rule in dest.local.iter().flat_map(|route| {
        if route.decision.mode == Terms::Literal
            && let Some(note) =
                paths::inputs::spells::attunement_instruction(reader, &route.provider)
        {
            return vec![note];
        }
        labels(route)
    }) {
        if !instructions.contains(&rule) {
            instructions.push(rule);
        }
    }
    instructions
}

impl RecordChoices<'_> {
    pub(in crate::progression) fn ancestry_only(&self) -> bool {
        self.binding.is_some_and(RecordBinding::ancestry_only)
    }

    fn destinations(&self, offers: &RecordOffers) -> AppServiceResult<totals::Destinations<'_>> {
        let mut dest = self
            .reader
            .record_destinations(self.key, self.binding, &[])?;
        let catalog = &self.reader.catalog;
        let gate = totals::gate_level(catalog, self.binding.map(|b| &b.route));
        let n = dest.local.len();
        dest.local.retain(|r| !offers.covers(catalog, r));
        if dest.local.len() != n {
            dest.direct.retain(|k| {
                dest.local.iter().any(|r| r.candidates.contains(k))
                    && gate.is_none_or(|max| catalog.level(k).is_some_and(|v| v <= max))
            });
        }
        Ok(dest)
    }

    pub(in crate::progression) fn direct_options(
        &self,
        offset: usize,
    ) -> AppServiceResult<ProgressionAccessPageView> {
        if self.ancestry_only() {
            return Err(invalid());
        }
        let offers = RecordOffers::load(self.reader, PoolQuery::Provider(self.key))?;
        self.direct(&self.destinations(&offers)?, offset)
    }

    fn direct(
        &self,
        dest: &totals::Destinations<'_>,
        offset: usize,
    ) -> AppServiceResult<ProgressionAccessPageView> {
        if !valid_offset(offset) || dest.direct.is_empty() {
            return Err(invalid());
        }
        let source = match self.binding {
            Some(b)
                if matches!(
                    b.route.decision.mode,
                    Terms::AdditionalMuse | Terms::AdditionalOrder
                ) =>
            {
                CandidateSource::Initial(&b.route)
            }
            _ => CandidateSource::Local(&dest.local),
        };
        let mut page = candidate_page(self.reader, &dest.direct, source, offset, self.counts)?;
        paths::inputs::spells::attuned_actions(self.reader, self.key, &mut page)?;
        if offset == 0 {
            page.instructions = instructions(self.reader, dest);
        }
        Ok(page)
    }
    fn selection(&self) -> AppServiceResult<Option<Box<ProgressionChoiceSourceView>>> {
        let retrieval = self.reader;
        let scope = self.binding.map(|b| &b.scope);
        let selected = self.binding.map(|b| &b.route);
        let catalog = &self.reader.catalog;
        let counts = self.counts;
        let (Some(active), Some(route)) = (scope, selected) else {
            return Ok(retrieval.member_origin.clone());
        };
        let mut source = source_page(retrieval, active, &[route], 0, counts)?
            .entries
            .pop()
            .ok_or_else(invalid)?;
        let mut step = active.step(catalog, route, &retrieval.trace)?;
        step.via = source.choice.step.take().and_then(|s| s.via);
        source.choice.step = Some(step);
        Ok(Some(Box::new(source)))
    }
    pub(in crate::progression) fn incoming(
        &self,
        offers: Option<&RecordOffers>,
    ) -> AppServiceResult<Vec<ProgressionLinkView>> {
        let retrieval = self.reader;
        let key = self.key;
        let scope = self.binding.map(|b| &b.scope);
        let selected = self.binding.map(|b| &b.route);
        let catalog = &self.reader.catalog;
        let counts = self.counts;
        // The selected member leads back to its actual decision. A general
        // visit instead lists every decision family that can supply it.
        if let (Some(active), Some(route)) = (scope, selected) {
            // Keep the traced member on the reverse visit. Its candidate
            // set still belongs to the active provider, but every alternate
            // provider must actually offer this particular member.
            let mut origin = link(
                active,
                None,
                counts.then(|| active.candidates(catalog, route).len()),
            )?;
            origin.witness = membership_witness(route, key)?;
            origin.step = Some(active.step(catalog, route, &retrieval.trace)?);
            paths::forward::return_to_choice(retrieval, &mut origin)?;
            return Ok(vec![origin]);
        }
        if let Some(origin) = &retrieval.member_origin {
            return Ok(vec![origin.choice.clone()]);
        }
        match offers {
            Some(offers) => record_sources(retrieval, key, offers),
            None => record_sources(
                retrieval,
                key,
                &RecordOffers::load(retrieval, PoolQuery::Record(key))?,
            ),
        }
    }
    fn context(&self) -> AppServiceResult<Vec<String>> {
        let retrieval = self.reader;
        let scope = self.binding.map(|b| &b.scope);
        let selected = self.binding.map(|b| &b.route);
        let mut notes = Vec::new();
        if let Some(route) = selected {
            let summaries = record_summaries(retrieval, [&route.provider])?;
            notes.push(format!(
                "Through {}",
                record_title(summaries.get(&route.provider).ok_or_else(invalid)?)
            ));
            if scope.is_some_and(|s| s.prior.is_some())
                && route.decision.mode == Terms::ExistingDeity
            {
                notes.push("Gain this cause’s edicts and anathema only.".into());
            } else {
                notes.extend(labels(route));
                if route.decision.mode == Terms::SpellSource
                    && let Some(prior) = scope.and_then(|s| s.prior.as_ref())
                    && let Some((domain, check)) =
                        spell_overlap(&retrieval.catalog, &route.provider, prior, self.key)
                {
                    notes.push(if check{format!("Shared domain · {domain}. Confirm whether this source or alternate domain qualifies.")}else{format!("Shared domain · {domain}")});
                }
            }
        }
        Ok(notes)
    }
    fn outgoing(&self, offers: &RecordOffers) -> AppServiceResult<ProgressionDecisionsView> {
        let retrieval = self.reader;
        let key = self.key;
        let binding = self.binding;
        let selected = self.binding.map(|b| &b.route);
        let catalog = &self.reader.catalog;
        let ordinary = self.binding.is_none_or(RecordBinding::ordinary);
        let mode = self.binding.map(|b| b.route.decision.mode);
        let counts = self.counts;
        let ancestry = self.ancestry_only();
        let mut view = ProgressionDecisionsView {
            qualifications: self.context()?,
            ..Default::default()
        };
        if ordinary {
            for route in catalog
                .from_provider(key)
                .filter(|r| r.decision.mode == Terms::Literal && offers.covers(catalog, r))
            {
                view.qualifications.extend(labels(route));
            }
        }
        if ordinary || ancestry {
            view.choices = offers.forward(retrieval, key, binding)?;
            if ordinary {
                view.choices
                    .extend(collections::slots::required(retrieval, key)?);
                if mode != Some(Terms::Reduced)
                    && let Some(link) = paths::inputs::casting_link(retrieval, key)?
                {
                    view.choices.push(link);
                }
            }
        }
        if ancestry {
            return Ok(view);
        }
        let initial = matches!(mode, Some(Terms::AdditionalMuse | Terms::AdditionalOrder));
        let decisions = ordinary && catalog.from_provider(key).any(|r| !r.candidates.is_empty());
        if initial
            || decisions
            || selected
                .is_some_and(|r| matches!(r.decision.mode, Terms::Champion | Terms::SpellSource))
        {
            let dest = self.destinations(offers)?;
            if let Some(choice) = &dest.continuation {
                view.choices.push(choice.link(catalog, counts)?);
            }
            if initial && dest.direct.is_empty() {
                view.qualifications.push(NO_INITIAL_FEAT.into());
            }
            let intermediates = record_summaries(
                retrieval,
                dest.shared
                    .values()
                    .flatten()
                    .filter_map(|route| route.decision.via.as_ref()),
            )?;
            for (&choice, routes) in &dest.shared {
                for &route in routes {
                    let context = ChoiceScope::offered(catalog, route, choice);
                    let mut next = link(
                        &context,
                        Some(route),
                        counts.then_some(route.candidates.len()),
                    )?;
                    let mut step = context.step(
                        catalog,
                        route,
                        &paths::forward::choice_inputs(route, &retrieval.answers),
                    )?;
                    if let Some(via) = &route.decision.via {
                        let record = intermediates.get(via).ok_or_else(invalid)?;
                        step.via = Some(ProgressionRecordView {
                            identity: Some(record_identity(record)),
                            navigation: navigation(via, retrieval),
                            title: record_title(record),
                            level: display_level(record),
                        });
                    }
                    next.step = Some(step);
                    paths::forward_decision(retrieval, route, &mut next)?;
                    view.choices.push(next);
                }
            }
            if !dest.direct.is_empty() {
                view.direct_options = Some(self.direct(&dest, 0)?);
            } else {
                // An empty path has no Options section to explain the restriction.
                view.qualifications.extend(instructions(self.reader, &dest));
            }
        }
        view.facts = facts::outcomes(retrieval, key, selected)?;
        Ok(view)
    }
    fn family(&self, view: &mut ProgressionFamilyDetails) {
        if let ProgressionFamilyDetails::Class {
            advancement,
            explorable_features,
            ..
        } = view
        {
            for feature in advancement
                .features()
                .filter_map(|f| f.grant.navigation.as_ref())
            {
                let k = &feature.record_key;
                if !explorable_features.contains(k)
                    && RecordKey::parse(k).is_ok_and(|key| available(&self.reader.catalog, &key))
                {
                    explorable_features.push(k.clone())
                }
            }
        }
    }

    pub(in crate::progression) fn overview(
        &self,
        view: &mut ProgressionOverviewView,
    ) -> AppServiceResult<()> {
        if let Some(family) = &mut view.family {
            self.family(family);
        }
        if self.ancestry_only() {
            view.prerequisites.clear();
            view.required_by.entries.clear();
            view.required_by.next_offset = None;
            view.access_pools.clear();
            view.ancestry_feat_pools.clear();
            view.pool_preview = None;
        }
        let query = if self.reader.member_origin.is_none() && self.binding.is_none() {
            PoolQuery::Record(self.key)
        } else {
            PoolQuery::Provider(self.key)
        };
        let mut offers = RecordOffers::load(self.reader, query)?;
        let decisions = self.outgoing(&offers)?;
        if view.family.is_some() && self.reader.member_origin.is_none() && self.binding.is_none() {
            view.spell_lists = offers.take_spell_lists(self.reader, self.key)?;
        }
        view.available_through.choices = self.incoming(Some(&offers))?;
        if let Some(header) = &mut view.workspace_header {
            header.selection = self.selection()?;
            header.has_progression |= header.selection.is_some();
            header.has_progression =
                header.has_progression || available(&self.reader.catalog, self.key);
        }
        view.choices = decisions.choices;
        view.facts = decisions.facts;
        view.qualifications = decisions.qualifications;
        view.direct_options = decisions.direct_options;
        Ok(())
    }

    pub(in crate::progression) fn graph_root(
        &self,
        header: &mut ProgressionWorkspaceHeaderView,
    ) -> AppServiceResult<()> {
        header.has_progression =
            header.has_progression || available(&self.reader.catalog, self.key);
        header.qualifications = self.context()?;
        header.selection = self.selection()?;
        header.has_progression |= header.selection.is_some();
        if self.counts {
            header.option_count = match self.binding.filter(|b| b.ancestry_only()) {
                Some(binding) => {
                    totals::ancestry_count(&self.reader.catalog, self.key, &binding.route)
                }
                None if self.ranked => {
                    let spells = self
                        .reader
                        .immediate_spell_offers(&BTreeSet::from([self.key.clone()]))?;
                    // A candidate total is not a count of onward Graph paths.
                    if spells.is_empty() {
                        let n = self
                            .reader
                            .record_destinations(self.key, self.binding, &[])?
                            .total;
                        (n > 0).then_some(n)
                    } else {
                        None
                    }
                }
                None => self.reader.member_count(self.key, self.binding)?,
            };
        }
        Ok(())
    }

    pub(in crate::progression) fn graph(
        &self,
        direction: ProgressionPathDirection,
        offset: usize,
        scope: Option<atlas_app_model::ProgressionConnectionScope>,
        page: &mut ProgressionGraphPageView,
    ) -> AppServiceResult<()> {
        if direction == ProgressionPathDirection::Outgoing
            && let Some(binding) = self.binding
            && binding.route.decision.mode == Terms::SpellSource
            && binding.scope.choice == BuildChoice::Deity
        {
            super::spell_source::annotate(self.reader, binding, page)?;
        }
        // Choice collections travel with the first unfiltered graph page.
        // Connection continuations still receive their own annotations.
        if offset != 0 || scope.is_some() {
            return Ok(());
        }
        let decisions = match direction {
            ProgressionPathDirection::Incoming => {
                let choices =
                    if self.ranked && self.reader.member_origin.is_none() && self.binding.is_none()
                    {
                        let offers = RecordOffers::load(self.reader, PoolQuery::Record(self.key))?;
                        let mut links = self.incoming(Some(&offers))?;
                        offers.graph_ranks(self.reader, &mut links)?;
                        links
                    } else {
                        self.incoming(None)?
                    };
                ProgressionDecisionsView {
                    choices,
                    ..Default::default()
                }
            }
            ProgressionPathDirection::Outgoing => {
                let offers = RecordOffers::load(self.reader, PoolQuery::Provider(self.key))?;
                let mut view = self.outgoing(&offers)?;
                if self.ranked {
                    offers.graph_ranks(self.reader, &mut view.choices)?;
                }
                if self.binding.is_none_or(RecordBinding::ordinary)
                    && self.key.pack().as_str() == "classes"
                {
                    view.scheduled = collections::slots::schedule(self.reader, self.key)?;
                }
                view
            }
        };
        if decisions != ProgressionDecisionsView::default() {
            page.decisions = Some(Box::new(decisions));
        }
        Ok(())
    }

    /// Preserve dependency order for the common batched annotations.
    pub(in crate::progression) fn annotate(
        &self,
        result: &mut ProgressionResult,
        browse: bool,
    ) -> AppServiceResult<()> {
        if self.counts {
            totals::record(self.reader, result, browse, self.ranked)?;
        }
        if let Some(binding) = self.binding {
            paths::contributions::inherit(self.reader, binding, result, self.counts)?;
        }
        facts::record(
            self.reader,
            self.key,
            self.binding.map(|b| (&b.route, &b.scope)),
            result,
        )?;
        paths::forward::attach(self.reader, self.key, result, self.counts)
    }
}
