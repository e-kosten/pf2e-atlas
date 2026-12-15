//! Inputs for one already paginated selection. Each proof uses the ordinary
//! tree. Only display-specific witnesses are filtered for the current row.
use super::{
    AppServiceResult, AtlasRetrievalService, BTreeMap, BTreeSet, ProgressionRequirementView,
    ProgressionWitnessView, RecordKey, RequirementProjection, SourceRecordSummary,
    condensable_match, graph,
};
use atlas_app_model::ProgressionRequirementCoverage;
use atlas_record::progression::access::{
    JournalOffers,
    qualification::{ListingRule, listing_rules},
};
use atlas_record::source_content::{ContentReferenceOccurrence, SourceContentLocator};

#[derive(Default)]
pub(super) struct Selection {
    pub grants: super::qualification::Grants,
    pub neighbors: Vec<RecordKey>,
    pub omit_witnesses: bool,
    pub summaries: BTreeMap<RecordKey, SourceRecordSummary>,
    pub offers: Vec<SourceContentLocator>,
    /// Reverse ancestry can request only the raw evidence locations.
    pub omit_route_navigation: bool,
}

type Tree = (Vec<ProgressionRequirementView>, Vec<ProgressionWitnessView>);

pub(super) struct SelectedPage<'a> {
    pub projection: RequirementProjection<'a>,
    pub summaries: BTreeMap<RecordKey, SourceRecordSummary>,
    trees: BTreeMap<RecordKey, Tree>,
    remaining: BTreeMap<RecordKey, usize>,
    addresses: Vec<(
        SourceContentLocator,
        BTreeMap<String, atlas_domain::SourcePassageAddress>,
    )>,
    pub journals: Vec<JournalOffers>,
    pub listing_rules: BTreeMap<RecordKey, Vec<ListingRule>>,
}

impl<'a> SelectedPage<'a> {
    pub fn load(
        retrieval: &'a AtlasRetrievalService,
        selection: Selection,
        endpoints: BTreeSet<RecordKey>,
        mut named: BTreeSet<RecordKey>,
        waiver_fields: &[SourceContentLocator],
        providers: &BTreeSet<RecordKey>,
    ) -> AppServiceResult<Self> {
        let Selection {
            neighbors,
            omit_witnesses,
            summaries,
            offers,
            ..
        } = selection;
        let mut remaining = BTreeMap::new();
        for key in neighbors {
            *remaining.entry(key).or_insert(0) += 1;
        }
        let keys = endpoints
            .iter()
            .chain(remaining.keys())
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        named.extend(remaining.keys().cloned());
        let (projection, summaries) =
            RequirementProjection::load_selected(retrieval, &keys, named, summaries)?;
        let trees = endpoints
            .into_iter()
            .map(|key| {
                let tree = if !omit_witnesses && remaining.contains_key(&key) {
                    projection.tree(&key)
                } else {
                    // Proof inputs need the clauses but no display witnesses.
                    projection
                        .records
                        .get(&key)
                        .map(|record| {
                            super::requirement_views(record, &projection, Some(&|_| false))
                        })
                        .unwrap_or_default()
                };
                (key, tree)
            })
            .collect();
        let mut page = Self {
            projection,
            summaries,
            trees,
            remaining,
            addresses: Vec::new(),
            journals: Vec::new(),
            listing_rules: BTreeMap::new(),
        };
        page.read_offer_evidence(offers, waiver_fields, providers)?;
        Ok(page)
    }

    pub fn requirements(&self, key: &RecordKey) -> &[ProgressionRequirementView] {
        &self.trees[key].0
    }

    pub fn coverage(
        &mut self,
        key: &RecordKey,
        anchor: &RecordKey,
    ) -> ProgressionRequirementCoverage {
        // Match only requirements on the displayed record that actually name
        // the other endpoint. A reverse route does not reverse the proof.
        let paths = self
            .projection
            .records
            .get(key)
            .into_iter()
            .flat_map(|record| record.record_targets())
            .filter(|target| target.target_key == anchor)
            .map(|target| target.leaf_path)
            .collect::<BTreeSet<_>>();
        let (tree, witnesses, condensable_match) =
            self.matched_tree(key, |path| paths.contains(path));
        ProgressionRequirementCoverage::Included {
            tree,
            witnesses,
            condensable_match,
        }
    }

    pub fn matched_tree(
        &mut self,
        key: &RecordKey,
        matches: impl Fn(&str) -> bool,
    ) -> (
        Vec<ProgressionRequirementView>,
        Vec<ProgressionWitnessView>,
        Option<String>,
    ) {
        // Move a proof tree into the final row for its destination. Only
        // repeated offers need their own copy before filtering witnesses.
        let (tree, mut witnesses) = match self.remaining.get_mut(key) {
            Some(count) if *count > 1 => {
                *count -= 1;
                self.trees
                    .entry(key.clone())
                    .or_insert_with(|| self.projection.tree(key))
                    .clone()
            }
            _ => self
                .trees
                .remove(key)
                .unwrap_or_else(|| self.projection.tree(key)),
        };
        witnesses.retain(|witness| matches(&witness.path));
        let summary = condensable_match(&tree, &witnesses, None);
        (tree, witnesses, summary)
    }

    pub fn passage(
        &self,
        location: &atlas_app_model::ContentLocationView,
        path: &str,
    ) -> Option<atlas_domain::SourcePassageAddress> {
        self.addresses
            .iter()
            .find(|(field, _)| {
                field.record == location.record
                    && field.owners == location.owners
                    && field.field == location.field
            })
            .and_then(|(_, paths)| paths.get(path))
            .cloned()
    }

    fn read_offer_evidence(
        &mut self,
        mut fields: Vec<SourceContentLocator>,
        waiver_fields: &[SourceContentLocator],
        providers: &BTreeSet<RecordKey>,
    ) -> AppServiceResult<()> {
        let navigation_fields = fields.len();
        fields.extend(providers.iter().map(|record| SourceContentLocator {
            record: record.clone(),
            owners: Vec::new(),
            field: "/system/description/value".into(),
        }));
        for field in waiver_fields {
            if !fields.contains(field) {
                fields.push(field.clone());
            }
        }
        if fields.is_empty() {
            return Ok(());
        }
        let mut bundle = self.projection.retrieval.read_attributed_content(&fields)?;
        // Read the provider wording before parsing any journals. Only a
        // section-scoped exception requires checked journal membership.
        bundle
            .content
            .fields
            .sort_by_key(|field| !providers.contains(&field.locator.record));
        for field in bundle.content.fields {
            let Some(html) = &field.html else { continue };
            let references = bundle
                .relationships
                .iter()
                .filter(|r| r.locator == field.locator);
            // A section address says where to read. Only a checked journal
            // member can establish an exception to a prerequisite.
            let provider = providers.contains(&field.locator.record)
                && field.locator.owners.is_empty()
                && field.locator.field == "/system/description/value";
            let needed_journal = self
                .listing_rules
                .values()
                .flatten()
                .any(|rule| rule.required_journal() == Some(&field.locator));
            if provider || needed_journal {
                let declarations = references
                    .clone()
                    .filter_map(|reference| {
                        Some(ContentReferenceOccurrence {
                            ordinal: reference.ordinal,
                            path: reference.occurrence_path.clone()?,
                            kind: reference.details.reference_kind.clone()?,
                            authored_target: reference.authored_target.clone()?,
                            resolution: reference.resolution.clone(),
                            visible: true,
                            audiences: reference.details.audiences.clone(),
                            label: reference.details.label.clone()?,
                        })
                    })
                    .collect::<Vec<_>>();
                if provider {
                    let rules = listing_rules(html, &declarations);
                    if !rules.is_empty() {
                        self.listing_rules
                            .insert(field.locator.record.clone(), rules);
                    }
                } else {
                    self.journals.push(
                        JournalOffers::read_field(&field.locator, html, &declarations)
                            .map_err(graph::invalid_artifact)?,
                    );
                }
            }
            if (fields[..navigation_fields].contains(&field.locator)
                || self.listing_rules.contains_key(&field.locator.record))
                && let Ok(mut addresses) = atlas_record::source_record::reference_section_addresses(
                    html,
                    field.locator.clone(),
                )
            {
                let paths = references
                    .filter_map(|reference| {
                        let path = reference.occurrence_path.clone()?;
                        let address = addresses.remove(&reference.ordinal)?;
                        Some((path, address))
                    })
                    .collect();
                self.addresses.push((field.locator, paths));
            }
        }
        Ok(())
    }
}
