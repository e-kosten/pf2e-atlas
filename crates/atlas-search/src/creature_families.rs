use crate::creature_catalog::{CreatureCatalog, CreatureFamily, Member, ScenarioUse};
use crate::family_axes::Coordinates;
use crate::family_axis_projection;
use crate::{
    AtlasRetrievalService, FamilyGrouping, GetRecordsRequest, SearchError, VariantAxisSlice,
    VariantGroupOutcome, VariantGroupResult, VariantSuggestionEvidence,
};
use atlas_domain::{RecordKey, RecordKind, SourceRecordSummary, normalize_record_name};
use atlas_foundry_model::{ActorSourcePF2e, FoundryDocumentSource};
use atlas_index::SourceIdentityMatch;
use atlas_record::source_record::SourceBackedRecord;
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub use crate::creature_catalog::CreatureAdjustment;

#[derive(Debug)]
pub struct CreatureFamilyRecords {
    pub id: &'static str,
    pub name: &'static str,
    pub declared_record_count: usize,
    pub explicit_peers: bool,
    pub members: Vec<CreatureFamilyMember>,
    pub selected_member_id: Option<String>,
    pub groupings: Vec<FamilyGrouping>,
    pub all_variants_by_default: bool,
    pub version_slices: Option<CreatureVersionSlices>,
}

#[derive(Debug)]
pub struct CreatureFamilyMember {
    pub id: String,
    pub name: String,
    pub named: bool,
    pub records: Vec<CreatureFamilyRecord>,
}

#[derive(Debug)]
pub struct CreatureVersionSlices {
    pub slices: Vec<VariantAxisSlice>,
    pub other_combinations: Vec<RecordKey>,
}

#[derive(Debug)]
pub struct CreatureFamilyRecord {
    pub summary: SourceRecordSummary,
    named_base: Option<&'static RecordKey>,
    peer: Option<&'static str>,
    pub qualifier: Option<String>,
    coordinates: &'static Coordinates,
}

#[derive(Default)]
pub struct NamedCreatureLinks {
    pub base: Option<SourceRecordSummary>,
    pub named: Vec<SourceRecordSummary>,
}

pub struct CreatureDisplay {
    pub label: Option<String>,
    pub qualifier: Option<&'static str>,
    pub scenario_uses: Vec<CreatureScenarioUse>,
    pub scenario_uses_unavailable: bool,
}

pub struct CreatureScenarioUse {
    pub id: &'static str,
    pub publication: String,
    pub party_levels: Option<[u8; 2]>,
    pub minimum_challenge_points: Option<u16>,
    pub qualifier: Option<&'static str>,
}

fn catalog() -> Option<&'static CreatureCatalog> {
    static CATALOG: OnceLock<Option<CreatureCatalog>> = OnceLock::new();
    CATALOG
        .get_or_init(|| {
            match serde_json::from_str(include_str!(concat!(
                env!("OUT_DIR"),
                "/creature_families.json"
            ))) {
                Ok(catalog) => Some(catalog),
                Err(error) => {
                    eprintln!("invalid bundled creature families: {error}");
                    None
                }
            }
        })
        .as_ref()
}

type Membership = (&'static str, &'static CreatureFamily, &'static Member);
#[cfg(test)]
thread_local! {static MEMBER_LOOKUPS:std::cell::Cell<usize> = const {std::cell::Cell::new(0)};}

fn member_for(key: &RecordKey) -> Option<Membership> {
    static MEMBERS: OnceLock<BTreeMap<&'static RecordKey, Membership>> = OnceLock::new();
    #[cfg(test)]
    MEMBER_LOOKUPS.with(|count| count.set(count.get() + 1));
    let catalog = catalog()?;
    MEMBERS
        .get_or_init(|| {
            catalog
                .iter()
                .flat_map(|(id, family)| {
                    family
                        .members
                        .iter()
                        .map(move |member| (&member.key, (id.as_str(), family, member)))
                })
                .collect()
        })
        .get(key)
        .copied()
}

fn selected_member(summary: &SourceRecordSummary) -> Option<Membership> {
    if summary.record_kind.as_value() != Some(&RecordKind::Creature) {
        return None;
    }
    let (id, family, member) = member_for(&summary.key)?;
    matches(member, summary).then_some((id, family, member))
}

fn matches(member: &Member, summary: &SourceRecordSummary) -> bool {
    matches_creature(&member.key, &member.name, summary)
}

fn matches_creature(key: &RecordKey, name: &str, summary: &SourceRecordSummary) -> bool {
    *key == summary.key
        && summary.record_kind.as_value() == Some(&RecordKind::Creature)
        && summary.name.as_value().is_some_and(|actual| actual == name)
}

struct SearchableCreatureLabel {
    member: &'static Member,
    label: &'static str,
    source_note: &'static str,
}

fn searchable_creature_labels(text: &str) -> &'static [SearchableCreatureLabel] {
    static LABELS: OnceLock<BTreeMap<String, Vec<SearchableCreatureLabel>>> = OnceLock::new();
    LABELS
        .get_or_init(|| {
            let mut labels = BTreeMap::<_, Vec<_>>::new();
            for family in catalog().into_iter().flat_map(|catalog| catalog.values()) {
                for member in &family.members {
                    if member.searchable_label
                        && let Some(label) = member.label.as_deref()
                    {
                        labels
                            .entry(normalize_record_name(label))
                            .or_default()
                            .push(SearchableCreatureLabel {
                                member,
                                label,
                                source_note: &family.source_note,
                            });
                    }
                }
            }
            labels
        })
        .get(&normalize_record_name(text))
        .map_or(&[], Vec::as_slice)
}

pub fn creature_display(
    summary: &SourceRecordSummary,
    load_token_name: impl FnOnce() -> Option<String>,
) -> Option<CreatureDisplay> {
    let (_, _, member) = selected_member(summary)?;
    let scenario_uses = member
        .uses
        .iter()
        .filter_map(|use_| {
            let title = summary.publication_title.as_value()?;
            let short_title = title
                .split_once(": ")
                .map_or(title.as_str(), |(_, title)| title);
            Some(CreatureScenarioUse {
                id: &use_.id,
                publication: short_title.into(),
                party_levels: use_.party_levels,
                minimum_challenge_points: use_.minimum_challenge_points,
                qualifier: use_.qualifier.as_deref(),
            })
        })
        .collect();
    let label = member.label.clone().or_else(|| {
        if member.uses.is_empty() {
            return None;
        }
        load_token_name().or_else(|| summary.name.as_value().cloned())
    });
    Some(CreatureDisplay {
        label,
        qualifier: member.qualifier.as_deref(),
        scenario_uses,
        scenario_uses_unavailable: !member.uses.is_empty()
            && summary.publication_title.as_value().is_none(),
    })
}

/// Project in page order. Only scenario uses missing an authored label need
/// source snapshots. Duplicates share one lookup and absent tokens keep the
/// same summary-name fallback as a single detail projection.
pub fn creature_displays<'a>(
    summaries: impl IntoIterator<Item = &'a SourceRecordSummary>,
    mut load: impl FnMut(&[RecordKey]) -> Result<Vec<SourceBackedRecord>, atlas_index::IndexError>,
) -> Vec<Option<CreatureDisplay>> {
    let mut missing = BTreeMap::<&RecordKey, Vec<usize>>::new();
    let mut displays = summaries
        .into_iter()
        .enumerate()
        .map(|(position, summary)| {
            creature_display(summary, || {
                missing.entry(&summary.key).or_default().push(position);
                None
            })
        })
        .collect::<Vec<_>>();
    let keys = missing.keys().copied().cloned().collect::<Vec<_>>();
    for batch in keys.chunks(256) {
        let records = load(batch).unwrap_or_else(|_| {
            // A damaged optional snapshot must not hide valid labels elsewhere.
            batch
                .iter()
                .filter_map(|key| load(std::slice::from_ref(key)).ok())
                .flatten()
                .collect()
        });
        for record in records {
            if let Some(name) = creature_token_name(record.source())
                && let Some(positions) = missing.get(record.key())
            {
                for &position in positions {
                    if let Some(display) = &mut displays[position] {
                        display.label = Some(name.clone());
                    }
                }
            }
        }
    }
    displays
}

pub fn creature_token_name(source: &FoundryDocumentSource) -> Option<String> {
    let FoundryDocumentSource::Actor(actor) = source else {
        return None;
    };
    let ActorSourcePF2e::NPCSource(npc) = actor.as_ref() else {
        return None;
    };
    npc.prototype_token
        .as_value()?
        .name
        .as_value()
        .filter(|name| !name.trim().is_empty())
        .cloned()
}

fn select_use<'a>(member: &'a Member, selected: Option<&str>) -> Option<&'a ScenarioUse> {
    match selected {
        Some(id) => member.uses.iter().find(|use_| use_.id == id),
        None => match member.uses.as_slice() {
            [use_] if use_.minimum_challenge_points.is_none() => Some(use_),
            _ => None,
        },
    }
}

impl AtlasRetrievalService {
    pub(crate) fn reviewed_creature_label_matches(
        &self,
        text: &str,
    ) -> Result<Vec<SourceIdentityMatch>, SearchError> {
        let mut matches_ = Vec::new();
        for entry in searchable_creature_labels(text) {
            if self
                .index
                .read_summary(&entry.member.key)?
                .is_some_and(|summary| matches(entry.member, &summary))
            {
                matches_.push(SourceIdentityMatch {
                    key: entry.member.key.clone(),
                    alias: Some(entry.label.into()),
                    evidence: Some(entry.source_note.into()),
                });
            }
        }
        Ok(matches_)
    }

    pub fn named_creature_links(
        &self,
        summary: &SourceRecordSummary,
    ) -> Result<NamedCreatureLinks, SearchError> {
        let Some(catalog) = catalog() else {
            return Ok(NamedCreatureLinks::default());
        };
        self.read_named_creature_links(catalog, summary)
    }

    fn read_named_creature_links(
        &self,
        catalog: &CreatureCatalog,
        summary: &SourceRecordSummary,
    ) -> Result<NamedCreatureLinks, SearchError> {
        let mut links = NamedCreatureLinks::default();
        if summary.record_kind.as_value() != Some(&RecordKind::Creature) {
            return Ok(links);
        }
        for member in catalog.values().flat_map(|family| &family.members) {
            let Some(base) = &member.named_base else {
                continue;
            };
            if matches(member, summary) {
                links.base = self
                    .index
                    .read_summary(&base.key)?
                    .filter(|record| matches_creature(&base.key, &base.name, record));
            }
            if matches_creature(&base.key, &base.name, summary)
                && let Some(named) = self
                    .index
                    .read_summary(&member.key)?
                    .filter(|record| matches(member, record))
            {
                links.named.push(named);
            }
        }
        Ok(links)
    }

    pub fn creature_displays<'a>(
        &self,
        summaries: impl IntoIterator<Item = &'a SourceRecordSummary>,
    ) -> Vec<Option<CreatureDisplay>> {
        creature_displays(summaries, |keys| self.index.read_source_records(keys))
    }

    pub fn creature_display(
        &self,
        summary: &SourceRecordSummary,
        source: Option<&SourceBackedRecord>,
    ) -> Option<CreatureDisplay> {
        creature_display(summary, || match source {
            Some(source) => creature_token_name(source.source()),
            None => {
                let source = self.index.read_source_record(&summary.key).ok()??;
                creature_token_name(source.source())
            }
        })
    }

    pub fn creature_family_for(
        &self,
        summary: &SourceRecordSummary,
    ) -> Result<Option<CreatureFamilyRecords>, SearchError> {
        let Some((id, family, _)) = selected_member(summary) else {
            return Ok(None);
        };
        Ok(self
            .read_creature_family(id, family, Some(&summary.key))?
            .filter(|family| family.selected_member_id.is_some()))
    }

    pub fn creature_family(&self, id: &str) -> Result<Option<CreatureFamilyRecords>, SearchError> {
        let Some((id, family)) = catalog().and_then(|catalog| catalog.get_key_value(id)) else {
            return Ok(None);
        };
        self.read_creature_family(id, family, None)
    }

    fn verified_creature_records(
        &self,
        family: &'static CreatureFamily,
    ) -> Result<Vec<CreatureFamilyRecord>, SearchError> {
        let keys: Vec<_> = family
            .members
            .iter()
            .map(|member| member.key.clone())
            .collect();
        let batch = self.get_records(GetRecordsRequest { record_keys: &keys })?;
        let mut records: Vec<_> = batch
            .records
            .into_iter()
            .filter_map(|summary| {
                let member = family
                    .members
                    .iter()
                    .find(|member| matches(member, &summary))?;
                Some(CreatureFamilyRecord {
                    summary,
                    named_base: family.local_named_base(member),
                    peer: member.peer.as_deref(),
                    qualifier: if member.coordinates.is_empty() || family.omit_axis_qualifiers {
                        member.qualifier.clone()
                    } else {
                        Some(family_axis_projection::labels(
                            &family.axes,
                            &member.coordinates,
                        ))
                    },
                    coordinates: &member.coordinates,
                })
            })
            .collect();
        let verified_bases: std::collections::BTreeSet<_> = records
            .iter()
            .filter(|member| member.named_base.is_none())
            .map(|record| record.summary.key.clone())
            .collect();
        records.retain(|member| {
            member
                .named_base
                .is_none_or(|base| verified_bases.contains(base))
        });
        Ok(records)
    }

    pub(crate) fn verified_creature_variants(
        &self,
        seed: &SourceRecordSummary,
    ) -> Result<Option<VariantGroupOutcome>, SearchError> {
        if seed.record_kind.as_value() != Some(&RecordKind::Creature) {
            return Ok(None);
        }
        let Some((_, family, selected)) = selected_member(seed) else {
            return Ok(None);
        };
        let Some(peer_id) = selected.peer.as_deref() else {
            return Ok(None);
        };
        let (variants, evidence): (Vec<_>, Vec<_>) = self
            .verified_creature_records(family)?
            .into_iter()
            .filter(|record| record.peer == Some(peer_id))
            .map(|record| {
                let evidence = VariantSuggestionEvidence {
                    record: record.summary.key.clone(),
                    naming_convention: "reviewed_membership".into(),
                    qualifier: record.qualifier.unwrap_or_default(),
                    compatibility: "reviewed creature family member".into(),
                };
                (record.summary, evidence)
            })
            .unzip();
        if variants.len() < 2 || !variants.iter().any(|record| record.key == seed.key) {
            return Ok(Some(VariantGroupOutcome::Empty));
        }
        let base_name = family
            .peers
            .iter()
            .find(|peer| peer.id == peer_id)
            .map_or(&family.name, |peer| &peer.name)
            .clone();
        Ok(Some(VariantGroupOutcome::Content(Box::new(
            VariantGroupResult {
                seed: seed.clone(),
                base_name,
                variants,
                evidence,
                ambiguous: false,
                truncated: false,
                verified: true,
            },
        ))))
    }

    fn read_creature_family(
        &self,
        id: &'static str,
        family: &'static CreatureFamily,
        seed: Option<&RecordKey>,
    ) -> Result<Option<CreatureFamilyRecords>, SearchError> {
        let records = self.verified_creature_records(family)?;
        if records.len() < 2 {
            return Ok(None);
        }
        let explicit_peers = !family.peers.is_empty();
        let members = family_members(family, records);
        let selected = seed.and_then(|seed| {
            members.iter().find(|member| {
                member
                    .records
                    .iter()
                    .any(|record| record.summary.key == *seed)
            })
        });
        let version_slices = seed
            .zip(selected)
            .and_then(|(seed, member)| version_slices(family, member, seed));
        let groupings = if explicit_peers {
            Vec::new()
        } else {
            family_axis_projection::groupings(&family.axes, &member_coordinates(&members[0]))
        };
        Ok(Some(CreatureFamilyRecords {
            id,
            name: &family.name,
            declared_record_count: family.members.len(),
            explicit_peers,
            selected_member_id: selected.map(|member| member.id.clone()),
            members,
            groupings,
            all_variants_by_default: family.all_variants_by_default,
            version_slices,
        }))
    }

    pub fn creature_adjustment_override(
        &self,
        base: &SourceRecordSummary,
        adjustment: CreatureAdjustment,
        scenario_use: Option<&str>,
    ) -> Result<Option<RecordKey>, SearchError> {
        let Some((_, family, member)) = selected_member(base) else {
            return Ok(None);
        };
        // The scenario choice is only presented when the source identifies the adventure.
        if base.publication_title.as_value().is_none() {
            return Ok(None);
        }
        let Some(scope) = select_use(member, scenario_use) else {
            return Ok(None);
        };
        let Some(entry) = family.overrides.iter().find(|entry| {
            entry.base == base.key
                && entry.adjustment == adjustment
                && entry.scenario_use == scope.id
        }) else {
            return Ok(None);
        };
        let batch = self.get_records(GetRecordsRequest {
            record_keys: std::slice::from_ref(&entry.target),
        })?;
        let Some((_, _, target)) = member_for(&entry.target) else {
            return Ok(None);
        };
        Ok(batch
            .records
            .iter()
            .any(|summary| matches(target, summary))
            .then(|| entry.target.clone()))
    }
}

fn family_members(
    family: &CreatureFamily,
    records: Vec<CreatureFamilyRecord>,
) -> Vec<CreatureFamilyMember> {
    if family.peers.is_empty() {
        let (named, records): (Vec<_>, Vec<_>) = records
            .into_iter()
            .partition(|record| record.named_base.is_some());
        let mut members = vec![CreatureFamilyMember {
            id: "default".into(),
            name: family.name.clone(),
            named: false,
            records,
        }];
        members.extend(named.into_iter().map(|record| CreatureFamilyMember {
            id: record.summary.key.to_string(),
            name: record.summary.name.as_value().cloned().unwrap_or_default(),
            named: true,
            records: vec![record],
        }));
        return members;
    }
    let mut blocks = BTreeMap::<_, Vec<_>>::new();
    for record in records {
        if let Some(peer) = record.peer {
            blocks.entry(peer).or_default().push(record);
        }
    }
    family
        .peers
        .iter()
        .filter_map(|peer| {
            Some(CreatureFamilyMember {
                id: peer.id.clone(),
                name: peer.name.clone(),
                named: false,
                records: blocks.remove(peer.id.as_str())?,
            })
        })
        .collect()
}

fn member_coordinates(member: &CreatureFamilyMember) -> Vec<(&RecordKey, &Coordinates)> {
    member
        .records
        .iter()
        .map(|record| (&record.summary.key, record.coordinates))
        .collect()
}

fn version_slices(
    family: &CreatureFamily,
    member: &CreatureFamilyMember,
    seed: &RecordKey,
) -> Option<CreatureVersionSlices> {
    if member.records.len() < 2 {
        return None;
    }
    let mut siblings = member_coordinates(member);
    let index = siblings.iter().position(|(key, _)| *key == seed)?;
    let (_, coordinates) = siblings.remove(index);
    let (slices, other_combinations) = if family.axes.is_empty() {
        (
            vec![VariantAxisSlice {
                heading: "Variants".into(),
                members: siblings.into_iter().map(|(key, _)| key.clone()).collect(),
            }],
            Vec::new(),
        )
    } else {
        family_axis_projection::siblings(&family.axes, coordinates, &siblings)
    };
    Some(CreatureVersionSlices {
        slices,
        other_combinations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reviewed_peers_only_offer_alternate_blocks_of_the_selected_member() {
        use crate::VariantGroupRequest;
        use crate::test_support::{open_source_fixture, record};
        use serde_json::json;

        let actor = |pack, id, name| {
            record(
                pack,
                "Actor",
                json!({"_id": id, "type": "npc", "name": name}),
            )
        };
        let vaultlines = "vaultlines-bestiary";
        let society = "pfs-season-4-bestiary";
        let life = RecordKey::parse("vaultlines-bestiary:oxG6lUvCTbOZw3eB").unwrap();
        let hunter = RecordKey::parse("pfs-season-4-bestiary:pomHkkLGJxTvpAyA").unwrap();
        let elite = RecordKey::parse("pfs-season-4-bestiary:UDodAGDnGkGwYsMi").unwrap();
        let captain = RecordKey::parse("pfs-season-4-bestiary:qqNfvVoquLzXsg9j").unwrap();
        let (retrieval, _fixture) = open_source_fixture(
            vec![
                actor(vaultlines, life.id().as_str(), "Life"),
                actor(vaultlines, "dXZgWKqeOITEB4L2", "Death"),
                actor(vaultlines, "aSklrL75r03WPttz", "Balance"),
                actor(society, hunter.id().as_str(), "Smokesight Hunter Wight"),
                actor(
                    society,
                    elite.id().as_str(),
                    "Elite Smokesight Hunter Wight",
                ),
                actor(society, captain.id().as_str(), "Smokesight Wight Captain"),
                actor(society, "BRo5LCigb4YTjJys", "Renamed Elite Captain"),
            ],
            false,
        )
        .unwrap();
        let family = |key| {
            let summary = retrieval.index.read_summary(key).unwrap().unwrap();
            retrieval.creature_family_for(&summary).unwrap().unwrap()
        };
        let variants = |record_key| {
            retrieval
                .variant_group(VariantGroupRequest { record_key })
                .unwrap()
        };

        let triarchs = family(&life);
        assert_eq!(triarchs.selected_member_id.as_deref(), Some("life"));
        assert_eq!(
            triarchs
                .members
                .iter()
                .map(|member| member.name.as_str())
                .collect::<Vec<_>>(),
            ["Life", "Death", "Balance"]
        );
        assert!(
            triarchs
                .members
                .iter()
                .all(|member| member.records.len() == 1)
        );
        assert!(triarchs.version_slices.is_none());
        assert!(matches!(variants(&life), VariantGroupOutcome::Empty));

        for (seed, alternative) in [(&hunter, &elite), (&elite, &hunter)] {
            let wights = family(seed);
            assert_eq!(wights.selected_member_id.as_deref(), Some("hunter"));
            let slices = wights.version_slices.unwrap();
            assert_eq!(slices.slices[0].members, std::slice::from_ref(alternative));
            assert!(slices.other_combinations.is_empty());
            let VariantGroupOutcome::Content(group) = variants(seed) else {
                panic!("expected verified Hunter alternatives");
            };
            assert!(group.verified);
            assert_eq!(
                group
                    .variants
                    .iter()
                    .map(|variant| &variant.key)
                    .collect::<std::collections::BTreeSet<_>>(),
                [seed, alternative].into()
            );
        }
        assert_eq!(
            family(&captain).selected_member_id.as_deref(),
            Some("captain")
        );
        assert!(family(&captain).version_slices.is_none());
        assert!(matches!(variants(&captain), VariantGroupOutcome::Empty));
    }

    #[test]
    fn a_named_base_outside_the_family_projects_both_links_when_verified() {
        use crate::test_support::{open_source_fixture, record};
        use serde_json::json;

        let named = RecordKey::parse("pfs-season-3-bestiary:RZ8sWKkogng0IU8M").unwrap();
        let base = RecordKey::parse("pfs-season-3-bestiary:FmZ8bz1ItIzxuu1D").unwrap();
        let fanatic = RecordKey::parse("pfs-season-3-bestiary:KSKDACF4qh3HJTDo").unwrap();
        let actor = |key: &RecordKey, name: &str| {
            record(
                key.pack().as_str(),
                "Actor",
                json!({"_id": key.id().as_str(), "type": "npc", "name": name}),
            )
        };
        for (base_name, named_name) in [
            (Some("Iron Ring Bosun"), "Vaggas the Bosun"),
            (None, "Vaggas the Bosun"),
            (Some("Renamed base"), "Vaggas the Bosun"),
            (Some("Iron Ring Bosun"), "Renamed Vaggas"),
        ] {
            let mut rows = vec![
                actor(&named, named_name),
                actor(&fanatic, "Vaggas the Fanatic"),
            ];
            if let Some(name) = base_name {
                rows.push(actor(&base, name));
            }
            let (retrieval, _fixture) = open_source_fixture(rows, false).unwrap();
            let named_summary = retrieval.index.read_summary(&named).unwrap().unwrap();
            let links = retrieval.named_creature_links(&named_summary).unwrap();
            let verified = base_name == Some("Iron Ring Bosun") && named_name == "Vaggas the Bosun";
            assert_eq!(
                links.base.as_ref().map(|summary| &summary.key),
                verified.then_some(&base)
            );
            assert!(links.named.is_empty());
            if let Some(base_summary) = retrieval.index.read_summary(&base).unwrap() {
                assert!(
                    retrieval
                        .creature_family_for(&base_summary)
                        .unwrap()
                        .is_none()
                );
                let links = retrieval.named_creature_links(&base_summary).unwrap();
                assert_eq!(
                    links.named.first().map(|summary| &summary.key),
                    verified.then_some(&named)
                );
                assert!(links.base.is_none());
            }
            if named_name == "Vaggas the Bosun" {
                let family = retrieval
                    .creature_family_for(&named_summary)
                    .unwrap()
                    .unwrap();
                assert_eq!(family.members.len(), 1);
                assert_eq!(family.members[0].records.len(), 2);
                assert!(!family.members[0].named);
            }
        }
    }

    #[test]
    fn a_base_lists_verified_named_records_from_different_families() {
        use crate::test_support::{open_source_fixture, record};
        use serde_json::json;

        let base = json!({"key": "actors:aaaaaaaaaaaaaaaa", "name": "Base"});
        let named_base = base.clone();
        let catalog: CreatureCatalog = serde_json::from_value(json!({
            "generic-creatures": {"name": "Generic creatures", "source_note": "Fixture",
                "members": [base, {"key": "actors:dddddddddddddddd", "name": "Other"}]},
            "first-family": {"name": "First", "source_note": "Fixture",
                "members": [{"key": "actors:bbbbbbbbbbbbbbbb", "name": "First", "named_base": named_base},
                    {"key": "actors:eeeeeeeeeeeeeeee", "name": "Fifth"}]},
            "second-family": {"name": "Second", "source_note": "Fixture",
                "members": [{"key": "actors:cccccccccccccccc", "name": "Second", "named_base": named_base},
                    {"key": "actors:ffffffffffffffff", "name": "Sixth"}]}
        }))
        .unwrap();
        let actors = [
            ("aaaaaaaaaaaaaaaa", "Base"),
            ("bbbbbbbbbbbbbbbb", "First"),
            ("cccccccccccccccc", "Second"),
        ]
        .map(|(id, name)| {
            record(
                "actors",
                "Actor",
                json!({"_id": id, "type": "npc", "name": name}),
            )
        });
        let (retrieval, _fixture) = open_source_fixture(Vec::from(actors), false).unwrap();
        let base_key = RecordKey::parse("actors:aaaaaaaaaaaaaaaa").unwrap();
        let summary = retrieval.index.read_summary(&base_key).unwrap().unwrap();
        let links = retrieval
            .read_named_creature_links(&catalog, &summary)
            .unwrap();
        assert_eq!(
            links
                .named
                .iter()
                .map(|summary| summary.name.as_value().unwrap().as_str())
                .collect::<Vec<_>>(),
            ["First", "Second"],
        );
        for named in links.named {
            let links = retrieval
                .read_named_creature_links(&catalog, &named)
                .unwrap();
            assert_eq!(links.base.unwrap().key, base_key);
        }
    }

    #[test]
    fn page_projection_skips_non_creatures_and_batches_only_missing_labels() {
        use crate::test_support::{open_source_fixture, record};
        use atlas_domain::SourceQueryFact;
        use serde_json::json;
        let rows = [
            (
                "pfs-season-1-bestiary",
                "86JAsGyUAfSviibC",
                "Ahksiva (1-2)",
                Some("Token"),
            ),
            (
                "pfs-season-1-bestiary",
                "pPpc1IevAeLYHZsh",
                "Ahksiva (3-4)",
                None,
            ),
            (
                "myth-speaker-bestiary",
                "ga1l2gjdrnb1ctRS",
                "Akki (Level 2)",
                Some("Ignored"),
            ),
        ];
        let (retrieval,_fixture)=open_source_fixture(rows.iter().map(|(pack,id,name,token)| {
            record(pack,"Actor",json!({"_id":id,"type":"npc","name":name,"prototypeToken":{"name":token},"system":{"details":{"level":{"value":3}}}}))
        }).collect(),false).unwrap();
        let keys = rows.map(|(pack, id, _, _)| RecordKey::parse(&format!("{pack}:{id}")).unwrap());
        let records = retrieval
            .get_records(GetRecordsRequest { record_keys: &keys })
            .unwrap()
            .records;
        let mut spell = records[0].clone();
        spell.record_kind = SourceQueryFact::known(RecordKind::Spell);
        MEMBER_LOOKUPS.set(0);
        retrieval.reset_read_metrics();
        let displays = retrieval.creature_displays(std::iter::repeat_n(&spell, 50));
        assert_eq!(displays.len(), 50);
        assert!(displays.iter().all(Option::is_none));
        assert_eq!(MEMBER_LOOKUPS.get(), 0);
        assert_eq!(retrieval.read_metrics().sql_statements, 0);
        let mut renamed = records[0].clone();
        renamed.name = SourceQueryFact::known("Renamed".into());
        let mixed = [
            &spell,
            &records[0],
            &records[1],
            &records[2],
            &renamed,
            &records[0],
        ];
        let displays = retrieval.creature_displays(mixed);
        assert_eq!(retrieval.read_metrics().sql_statements, 1);
        assert_eq!(retrieval.read_metrics().source_body_decodes, 2);
        assert_eq!(
            displays
                .iter()
                .map(|display| display.as_ref().and_then(|value| value.label.as_deref()))
                .collect::<Vec<_>>(),
            [
                None,
                Some("Token"),
                Some("Ahksiva (3-4)"),
                Some("Akki"),
                None,
                Some("Token")
            ]
        );
        let source = retrieval
            .index
            .read_source_record(&keys[0])
            .unwrap()
            .unwrap();
        retrieval.reset_read_metrics();
        assert_eq!(
            retrieval
                .creature_display(&records[0], Some(&source))
                .unwrap()
                .label
                .as_deref(),
            Some("Token")
        );
        assert_eq!(retrieval.read_metrics().sql_statements, 0);
    }

    #[test]
    fn a_missing_adventure_title_keeps_the_scenario_override_unavailable() {
        use crate::test_support::{open_source_fixture, record};
        use serde_json::json;

        let base = RecordKey::parse("pfs-season-1-bestiary:7PXPcv8x3Wnc730i").unwrap();
        let (retrieval, _fixture) = open_source_fixture(
            vec![
                record(
                    base.pack().as_str(),
                    "Actor",
                    json!({
                        "_id": base.id().as_str(), "type": "npc", "name": "Prefect (Fist) (3-4)",
                        "system": {"details": {"level": {"value": 3}}}
                    }),
                ),
                record(
                    base.pack().as_str(),
                    "Actor",
                    json!({
                        "_id": "UyJUEp0asfGDBvYa", "type": "npc", "name": "Elite Prefect (Fist) (3-4)",
                        "system": {"details": {
                            "level": {"value": 4},
                            "publication": {"title": "Pathfinder Society Quest #9: Wayfinder Origins"}
                        }}
                    }),
                ),
            ],
            false,
        )
        .unwrap();
        let summary = retrieval
            .get_records(GetRecordsRequest {
                record_keys: &[base],
            })
            .unwrap()
            .records
            .pop()
            .unwrap();
        assert!(
            creature_display(&summary, || None)
                .unwrap()
                .scenario_uses
                .is_empty()
        );
        assert!(retrieval.creature_family_for(&summary).unwrap().is_some());
        assert_eq!(
            retrieval
                .creature_adjustment_override(&summary, CreatureAdjustment::Elite, None)
                .unwrap(),
            None,
        );
    }

    #[test]
    fn a_sole_challenge_point_use_requires_explicit_selection() {
        let (_, _, actor) =
            member_for(&RecordKey::parse("pfs-season-3-bestiary:pYR3Ovkd9eKQQ5qE").unwrap())
                .unwrap();

        assert!(select_use(actor, None).is_none());
        assert_eq!(
            select_use(actor, Some("party-11-12-cp-28"))
                .unwrap()
                .minimum_challenge_points,
            Some(28),
        );
    }

    #[test]
    fn adamantine_dragon_groups_and_slices_only_verified_records() {
        use crate::test_support::{open_source_fixture, record};
        use serde_json::json;

        let family = &catalog().unwrap()["adamantine-dragon"];
        let seed = RecordKey::parse("pathfinder-monster-core:Bgfu9IQfK1DyaXmt").unwrap();
        let renamed_key = RecordKey::parse("pathfinder-monster-core:KdUMMd6ol83JpP62").unwrap();
        let build = |renamed: bool| {
            let records = family
                .members
                .iter()
                .map(|member| {
                    let name = if renamed && member.key == renamed_key {
                        "Renamed dragon"
                    } else {
                        &member.name
                    };
                    record(
                        member.key.pack().as_str(),
                        "Actor",
                        json!({
                            "_id": member.key.id().as_str(), "type": "npc", "name": name,
                            "system": {"details": {"level": {"value": 13}}}
                        }),
                    )
                })
                .collect();
            open_source_fixture(records, false).unwrap()
        };
        let (retrieval, _fixture) = build(false);
        let group = retrieval
            .creature_family("adamantine-dragon")
            .unwrap()
            .unwrap();
        assert!(group.all_variants_by_default);
        let expected = |indexes: &[usize]| {
            indexes
                .iter()
                .map(|i| family.members[*i].key.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            group
                .groupings
                .iter()
                .map(|grouping| grouping.label.as_str())
                .collect::<Vec<_>>(),
            ["Stage", "Form"]
        );
        assert_eq!(group.groupings[0].groups[1].members, expected(&[2, 3]));
        assert_eq!(group.groupings[0].groups[3].heading, "Archdragon");
        assert_eq!(group.groupings[0].groups[3].members, expected(&[6, 7]));
        assert_eq!(
            group.groupings[1].groups[1].members,
            expected(&[1, 3, 5, 7])
        );
        assert_eq!(
            group
                .members
                .iter()
                .flat_map(|member| &member.records)
                .map(|record| record.summary.key.clone())
                .collect::<Vec<_>>(),
            expected(&[0, 1, 2, 3, 4, 5, 6, 7, 8])
        );
        let named = &group.members[1].records[0];
        assert_eq!(
            named.summary.key,
            RecordKey::parse("one-shot-bestiary:QB0wbfOVhiZqJtYP").unwrap()
        );
        assert_eq!(
            named.named_base,
            Some(&RecordKey::parse("pathfinder-monster-core:hybmXlTxljL9L1dW").unwrap())
        );
        assert!(named.coordinates.is_empty());
        let check_slices = |retrieval: &AtlasRetrievalService, others: &[usize]| {
            let summary = retrieval
                .get_records(GetRecordsRequest {
                    record_keys: std::slice::from_ref(&seed),
                })
                .unwrap()
                .records
                .pop()
                .unwrap();
            let slices = retrieval
                .creature_family_for(&summary)
                .unwrap()
                .unwrap()
                .version_slices
                .unwrap();
            assert_eq!(slices.slices[0].heading, "Other stages");
            assert_eq!(slices.slices[0].members, expected(&[1, 5, 7]));
            assert_eq!(slices.slices[1].heading, "Other forms");
            assert_eq!(slices.slices[1].members, expected(&[2]));
            assert_eq!(slices.other_combinations, expected(others));
        };
        check_slices(&retrieval, &[0, 4, 6]);
        let (partial, _fixture) = build(true);
        check_slices(&partial, &[0, 6]);
    }
}
