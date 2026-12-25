//! A lasting spell choice is a direct offer of each qualified alternative.
//! The collection visit and the reverse link share its witness. Capacity,
//! preparation and future ranks never enter this immediate set.
use super::super::occurrence;
use super::*;
use atlas_domain::{ResultSort, SortDirection, SortField};
use std::collections::BTreeMap;

const LEARNED: &str = "Requires learning or discovery.";

pub(in crate::progression) fn notes(offers: &[PoolOffer]) -> Vec<String> {
    let mut notes = vec![];
    for note in offers.iter().flat_map(catalog::notes) {
        if !notes.contains(&note) {
            notes.push(note);
        }
    }
    notes
}

pub(super) fn source_notes(offer: &PoolOffer, member: Option<&RecordKey>) -> Vec<String> {
    let mut notes = catalog::notes(offer);
    if member.is_some_and(|m| offer.conditional_members.contains(m)) {
        notes.push(LEARNED.into());
    }
    notes
}

pub(super) fn qualify(
    offer: &PoolOffer,
    key: &RecordKey,
    qualifications: &mut Vec<String>,
    routes: &mut [ProgressionAccessOccurrenceView],
    reader: &ChoiceProjection<'_>,
    inputs: &page::SelectedPage<'_>,
) {
    if offer.conditional_members.contains(key) && !qualifications.iter().any(|q| q == LEARNED) {
        qualifications.push(LEARNED.into());
    }
    for route in routes {
        occurrence::hydrate(route, reader, inputs);
    }
}

pub(in crate::progression) fn providers(
    reader: &ChoiceProjection<'_>,
    member: &RecordKey,
) -> AppServiceResult<Vec<ProgressionLinkView>> {
    let offers = reader.immediate_spell_providers(member)?;
    let summaries = record_summaries(reader, offers.iter().map(|o| &o.provider))?;
    let mut links = vec![];
    for offer in &offers {
        let record = summaries.get(&offer.provider).ok_or_else(invalid)?;
        for occurrence in catalog::occurrences(offer, member, None) {
            links.push(ProgressionLinkView {
                section: None,
                role: ProgressionLinkRole::Provider,
                subject: ProgressionSubject::Record {
                    record_key: offer.provider.to_string(),
                },
                title: record_title(record),
                qualifications: source_notes(offer, Some(member)),
                option_count: None,
                witness: occurrence.id,
                visit_scope: None,
            });
        }
    }
    Ok(links)
}

pub(in crate::progression) fn direct(
    reader: &ChoiceProjection<'_>,
    offers: &[PoolOffer],
    local: &BTreeSet<RecordKey>,
    offset: usize,
    counts: bool,
    ordinary: impl FnOnce(&BTreeSet<RecordKey>) -> AppServiceResult<ProgressionAccessPageView>,
) -> AppServiceResult<ProgressionAccessPageView> {
    let owner = &offers.first().ok_or_else(invalid)?.provider;
    let mut keys = local.clone();
    for offer in offers {
        keys.extend(offer.members.iter().cloned());
    }
    let ordered = reader.order_record_keys(
        &keys.into_iter().collect::<Vec<_>>(),
        ResultSort::attribute(SortField::Level, SortDirection::Asc),
    )?;
    // Select the whole page before hydrating any rows. Repeated alternatives
    // keep all their witnesses but consume a single page position.
    let visible: Vec<_> = ordered.iter().skip(offset).take(LIST_PAGE_SIZE).collect();
    let existing = visible
        .iter()
        .filter(|k| local.contains(**k))
        .map(|k| (*k).clone())
        .collect::<BTreeSet<_>>();
    let mut result = if existing.is_empty() {
        ProgressionAccessPageView::default()
    } else {
        ordinary(&existing)?
    };
    let mut rows = BTreeMap::new();
    for entry in result.entries.drain(..) {
        let key = RecordKey::parse(&entry.navigation.record_key).map_err(|_| invalid())?;
        rows.insert(key, entry);
    }
    let neighbors = visible
        .iter()
        .filter(|key| !local.contains(**key))
        .map(|key| (*key).clone())
        .collect();
    let mut inputs = page::SelectedPage::load(
        reader,
        page::Selection {
            neighbors,
            ..Default::default()
        },
        &BTreeSet::new(),
    )?;
    for key in visible {
        let mut entry = if let Some(entry) = rows.remove(key) {
            entry
        } else {
            let requirements = inputs.coverage(key, owner);
            let record = inputs.summaries.get(key).ok_or_else(invalid)?;
            ProgressionAccessEntryView {
                id: encode("pick:", &(owner, key))?,
                title: record_title(record),
                navigation: navigation(key, reader),
                level: display_level(record),
                identity: Some(record_identity(record)),
                has_prerequisite_dependents: inputs
                    .projection
                    .branches
                    .get(key)
                    .is_some_and(|b| b.has_dependents),
                requirements,
                actions: vec![],
                option_count: None,
                qualifications: vec![],
                routes: vec![],
                context: vec![],
                facts: vec![],
                selector: None,
            }
        };
        for offer in offers.iter().filter(|o| o.members.contains(key)) {
            let mut routes = catalog::occurrences(offer, key, entry.level);
            qualify(
                offer,
                key,
                &mut entry.qualifications,
                &mut routes,
                reader,
                &inputs,
            );
            entry.routes.extend(routes);
        }
        result.entries.push(entry);
    }
    for (provider, prompts) in inputs.prompts {
        page::include_prompts(&mut result.prompts, provider, prompts);
    }
    let end = offset + result.entries.len();
    result.next_offset = (end < ordered.len()).then_some(end);
    if counts {
        choices::totals::pool_page(reader, &mut result)?;
    }
    Ok(result)
}
