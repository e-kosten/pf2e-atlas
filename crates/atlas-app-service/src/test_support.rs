//! New checked-source fixtures. No normalized-record adapter.
use crate::{executor::RetrievalExecutor, service::AtlasAppService};
use std::sync::{Mutex, OnceLock};

pub(super) struct FixtureWorker {
    pub(super) worker: AtlasAppService,
}
pub(super) fn fixture_worker() -> FixtureWorker {
    fixture_worker_with_workers(1)
}
pub(super) fn fixture_worker_with_workers(count: usize) -> FixtureWorker {
    let _guard = fixture_creation_lock().lock().unwrap();
    fixture_worker_with_executor(RetrievalExecutor::from_fixture_workers(count, 16))
}
pub(super) fn encounter_fixture_worker() -> FixtureWorker {
    fixture_worker()
}

pub(super) use atlas_runtime::test_support::publish_input;
pub(super) fn fixture_worker_with_executor(executor: RetrievalExecutor) -> FixtureWorker {
    FixtureWorker {
        worker: AtlasAppService::fixture_pool(executor),
    }
}

fn fixture_creation_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

/// Checked PF2e packs with an empty glossary. Overrides may also mark foreign packs.
pub(crate) fn pf2e_preparation(
    identity: &[u8],
    packs: &[(&str, &str)],
) -> atlas_search::test_support::ReferencePreparation {
    use atlas_search::test_support::{ReferencePreparation, hash, reference_inventory_identity};
    let (expected_entry_count, entry_keys_sha256) =
        reference_inventory_identity(std::iter::empty()).unwrap();
    ReferencePreparation {
        source_package: Some("pf2e".into()),
        pack_systems: packs
            .iter()
            .map(|&(pack, system)| (pack.into(), Some(system.into())))
            .collect(),
        recipe: "test/v1".into(),
        input_hash: hash(identity),
        coverage: atlas_search::ReferenceCoverage::Complete,
        expected_entry_count,
        entry_keys_sha256,
    }
}

pub(super) fn fixture_retrieval() -> Result<
    (
        atlas_search::AtlasRetrievalService,
        atlas_search::test_support::FixtureArtifact,
    ),
    Box<dyn std::error::Error>,
> {
    Ok(atlas_search::test_support::open_source_fixture(
        fixture_records(),
        false,
    )?)
}

pub(super) fn fixture_artifact()
-> Result<atlas_search::test_support::FixtureArtifact, Box<dyn std::error::Error>> {
    Ok(atlas_search::test_support::prepare_source_fixture(
        fixture_records(),
        false,
    )?)
}

fn fixture_records() -> Vec<atlas_search::test_support::SourceArtifactRecordInput> {
    use atlas_search::test_support::record;
    use serde_json::json;
    vec![
        record(
            "actions",
            "Item",
            json!({"_id":"testAction100000","type":"action","name":"Test Action 1","system":{"description":{"value":"<p>Useful action @Check[type:reflex|dc:20]</p>"},"traits":{"value":["attack"]}}}),
        ),
        record(
            "actions",
            "Item",
            json!({"_id":"testAction200000","type":"action","name":"Test Action 2","system":{"description":{"value":"<p>Second useful action</p>"}}}),
        ),
        record(
            "actors",
            "Actor",
            json!({"_id":"testCreature1000","type":"npc","name":"Test Creature 1","system":{"traits":{"value":[]},"details":{"level":{"value":5},"publicNotes":"<p>Creature prose</p>"},"attributes":{"adjustment":null,"ac":{"value":22},"hp":{"max":60},"speed":{"value":25,"otherSpeeds":[]}},"saves":{"fortitude":{"value":15},"reflex":{"value":12},"will":{"value":12}},"perception":{"mod":13},"abilities":{"str":{"mod":4},"dex":{"mod":3},"con":{"mod":2},"int":{"mod":1},"wis":{"mod":2},"cha":{"mod":0}},"skills":{"athletics":{"base":9},"stealth":{"base":8},"arcana":{"base":7,"special":[{"base":11,"label":"Identifying spells","predicate":["identify-magic"]},{"base":6,"label":"Illegible runes"}]}}},"items":[{"_id":"claw000000000000","type":"melee","name":"Claw","system":{"range":null,"traits":{"value":[]},"bonus":{"value":12},"damageRolls":{"main":{"damage":"1d6+4","damageType":"slashing"}},"description":{"value":"<p>Claw prose</p>"}}},{"_id":"breath0000000000","type":"action","name":"Breath Weapon","system":{"description":{"value":"<h2>Ghoul Fever</h2><p>Affliction stages</p>"}}}]}),
        ),
        record(
            "hazards",
            "Actor",
            json!({"_id":"testHazard100000","type":"hazard","name":"Test Hazard 1","system":{"details":{"level":{"value":3},"description":"<p>Trap</p>"},"attributes":{"ac":{"value":18},"hp":{"max":40},"hardness":8,"stealth":{"value":12}},"saves":{"reflex":{"value":9}}},"items":[]}),
        ),
    ]
}

pub(crate) fn next_request_id() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    format!(
        "test-command-{}",
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    )
}

impl AtlasAppService {
    pub(crate) fn seed_linked_pc(
        &self,
        key: &str,
        name: &str,
        max_hp: Option<i64>,
        current_hp: Option<i64>,
        initiative: Option<i64>,
    ) -> crate::AppServiceResult<atlas_app_model::EncounterCharacterMutationView> {
        use atlas_app_model::{
            AddEncounterCharacterRequest, ApplyEncounterHpActionRequest, EncounterCharacterSource,
            EncounterHpAction,
        };
        let added = self.add_encounter_character(
            key,
            AddEncounterCharacterRequest {
                expected_encounter_revision: self.encounter_revision(key)?.revision,
                request_id: next_request_id(),
                source: EncounterCharacterSource::Manual {
                    name: name.into(),
                    level: None,
                    max_hp,
                    initiative,
                },
            },
        )?;
        if current_hp != max_hp {
            let expected_revision = self.with_state(|state| {
                Ok(state
                    .local_state()?
                    .encounters()
                    .event_participant_revision(&added.encounter_key, &added.participant_key)?
                    .unwrap())
            })?;
            self.apply_encounter_hp_action(
                &added.encounter_key,
                &added.participant_key,
                ApplyEncounterHpActionRequest {
                    request_id: next_request_id(),
                    expected_revision,
                    context: None,
                    action: EncounterHpAction::SetCurrent {
                        input: current_hp.map(|n| n.to_string()),
                    },
                },
            )?;
        }
        Ok(added)
    }

    /// Old unlinked PCs could start with current HP independent of maximum.
    pub(crate) fn seed_historical_pc(&self, key: &str, max_hp: Option<i64>, current_hp: i64) {
        use atlas_local_state::{
            AddEncounterParticipant, ParticipantHpOrigin, ParticipantKind, ParticipantSide,
            ParticipantVariant, ParticipantVariantOrigin,
        };
        self.with_write(|session| {
            session.local_state()?.encounters().add_participant(
                key,
                AddEncounterParticipant {
                    level_override: None,
                    spell_resources: vec![],
                    participant_variant: ParticipantVariant::Normal,
                    variant_origin: ParticipantVariantOrigin::Explicit,
                    hp_origin: ParticipantHpOrigin::Explicit,
                    record_key: None,
                    participant_kind: ParticipantKind::Pc,
                    display_name: "PC".into(),
                    record_title_snapshot: None,
                    record_kind_snapshot: None,
                    side: ParticipantSide::Pc,
                    initiative: Some(12),
                    max_hp,
                    current_hp: Some(current_hp),
                    temporary_hp: 0,
                    note: None,
                },
            )?;
            Ok(())
        })
        .unwrap();
    }
}
