//! Inputs for one already paginated selection. Each proof uses the ordinary
//! tree. Only display-specific witnesses are filtered for the current row.
use super::{
    AppServiceResult, AtlasRetrievalService, BTreeMap, BTreeSet, ProgressionRequirementView,
    ProgressionWitnessView, RecordKey, RequirementProjection, SourceRecordSummary,
    condensable_match,
};
use atlas_app_model::ProgressionRequirementCoverage;
use atlas_record::source_content::SourceContentLocator;

pub(super) enum Terms {
    Award(Box<atlas_record::progression::awards::Award>),
    Access(Box<atlas_record::progression::access::AccessMechanism>),
}

#[derive(Default)]
pub(super) struct Selection {
    pub terms: BTreeMap<String, Terms>,
    pub neighbors: Vec<RecordKey>,
    pub expandable_neighbors: bool,
    pub named: BTreeSet<RecordKey>,
    pub summaries: BTreeMap<RecordKey, SourceRecordSummary>,
    pub offers: Vec<SourceContentLocator>,
    /// Reverse ancestry can request only the raw evidence locations.
    pub omit_route_navigation: bool,
}

type Tree = (Vec<ProgressionRequirementView>, Vec<ProgressionWitnessView>);

pub(super) type Prompts = BTreeMap<String, Vec<atlas_domain::Prompt>>;

pub(super) fn include_prompts(
    definitions: &mut Prompts,
    owner: impl ToString,
    prompts: impl IntoIterator<Item = atlas_domain::Prompt>,
) {
    for prompt in prompts {
        let list = definitions.entry(owner.to_string()).or_default();
        if let Err(i) = list.binary_search_by_key(&prompt.producer, |p| p.producer) {
            list.insert(i, prompt);
        }
    }
}

pub(super) struct SelectedPage<'a> {
    pub prompts: Prompts,
    pub projection: RequirementProjection<'a>,
    pub summaries: BTreeMap<RecordKey, SourceRecordSummary>,
    pub(super) trees: BTreeMap<RecordKey, Tree>,
    pub(super) remaining: BTreeMap<RecordKey, usize>,
    addresses: Vec<(
        SourceContentLocator,
        BTreeMap<String, atlas_domain::SourcePassageAddress>,
    )>,
}

impl<'a> SelectedPage<'a> {
    pub fn load(
        retrieval: &'a AtlasRetrievalService,
        selection: Selection,
        endpoints: &BTreeSet<RecordKey>,
    ) -> AppServiceResult<Self> {
        let Selection {
            neighbors,
            expandable_neighbors,
            mut named,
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
        let (projection, summaries) = RequirementProjection::load_selected(
            retrieval,
            &keys,
            named,
            summaries,
            if expandable_neighbors {
                remaining.keys().cloned().collect()
            } else {
                BTreeSet::new()
            },
        )?;
        let mut page = Self {
            prompts: Default::default(),
            projection,
            summaries,
            trees: BTreeMap::new(),
            remaining,
            addresses: Vec::new(),
        };
        page.read_passages(offers)?;
        Ok(page)
    }

    pub fn requirements(&mut self, key: &RecordKey) -> &[ProgressionRequirementView] {
        &self
            .trees
            .entry(key.clone())
            .or_insert_with(|| self.projection.tree(key))
            .0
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

    /// Only resolve presentation addresses. The references to use and the
    /// qualification they support have already been selected at publication.
    fn read_passages(&mut self, fields: Vec<SourceContentLocator>) -> AppServiceResult<()> {
        if fields.is_empty() {
            return Ok(());
        }
        let bundle = self.projection.retrieval.read_attributed_content(&fields)?;
        for field in bundle.content.fields {
            if let Some(html) = field.html.as_deref()
                && let Ok(mut addresses) = atlas_record::source_record::reference_section_addresses(
                    html,
                    field.locator.clone(),
                )
            {
                let paths = bundle
                    .relationships
                    .iter()
                    .filter(|r| r.locator == field.locator)
                    .filter_map(|r| {
                        Some((r.occurrence_path.clone()?, addresses.remove(&r.ordinal)?))
                    })
                    .collect();
                self.addresses.push((field.locator, paths));
            }
        }
        Ok(())
    }
}
