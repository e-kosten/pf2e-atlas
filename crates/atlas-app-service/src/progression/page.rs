//! Inputs for one already paginated selection. Each proof uses the ordinary
//! tree. Only display-specific witnesses are filtered for the current row.
use super::{
    AppServiceResult, AtlasRetrievalService, BTreeMap, BTreeSet, ProgressionRequirementView,
    ProgressionWitnessView, RecordKey, RequirementProjection, SourceRecordSummary,
    condensable_match, graph,
};
use atlas_record::progression::access::JournalOffers;
use atlas_record::source_content::{ContentReferenceOccurrence, SourceContentLocator};

#[derive(Default)]
pub(super) struct Selection {
    pub neighbors: Vec<RecordKey>,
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
}

impl<'a> SelectedPage<'a> {
    pub fn load(
        retrieval: &'a AtlasRetrievalService,
        selection: Selection,
        endpoints: BTreeSet<RecordKey>,
        mut named: BTreeSet<RecordKey>,
        waiver_fields: &[SourceContentLocator],
    ) -> AppServiceResult<Self> {
        let Selection {
            neighbors,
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
                let tree = projection.tree(&key);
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
        };
        page.read_journals(offers, waiver_fields)?;
        Ok(page)
    }

    pub fn requirements(&self, key: &RecordKey) -> &[ProgressionRequirementView] {
        &self.trees[key].0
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

    fn read_journals(
        &mut self,
        mut fields: Vec<SourceContentLocator>,
        waiver_fields: &[SourceContentLocator],
    ) -> AppServiceResult<()> {
        let navigation_fields = fields.len();
        for field in waiver_fields {
            if !fields.contains(field) {
                fields.push(field.clone());
            }
        }
        if fields.is_empty() {
            return Ok(());
        }
        let bundle = self.projection.retrieval.read_attributed_content(&fields)?;
        for field in bundle.content.fields {
            let Some(html) = &field.html else { continue };
            let references = bundle
                .relationships
                .iter()
                .filter(|r| r.locator == field.locator);
            // A section address says where to read. Only a checked journal
            // member can establish an exception to a prerequisite.
            if waiver_fields.contains(&field.locator) {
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
                self.journals.push(
                    JournalOffers::read_field(&field.locator, html, &declarations)
                        .map_err(graph::invalid_artifact)?,
                );
            }
            if fields[..navigation_fields].contains(&field.locator)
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
