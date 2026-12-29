//! Small checked-source fixture; no query model assets or native inference.
use atlas_app_model::{
    AddEncounterCharacterRequest, AddSavedListItemRequest, ApplyEncounterHpActionRequest,
    CreateEncounterRequest, CreateSavedListRequest, EncounterCharacterSource, EncounterHpAction,
};
use atlas_app_service::{AppServiceRetrievalMode, AtlasAppService, AtlasAppServiceOptions};
use atlas_domain::{SearchProfileId, TraitKey};
use atlas_index::TraitDefinition;
use atlas_search::test_support::{input, publish_input, record};
use serde_json::json;

use super::AtlasWebState;
#[path = "../../examples/browser_fixture/reference_data.rs"]
mod reference_data;

pub(super) const ACTION: &str = "actions:aaaaaaaaaaaaaaaa";
pub(super) const SECOND_ACTION: &str = "actions:bbbbbbbbbbbbbbbb";
pub(super) const ACTOR: &str = "actors:cccccccccccccccc";
pub(super) const TABLE: &str = "tables:dddddddddddddddd";

pub(super) struct Fixture {
    router: std::sync::OnceLock<axum::Router>,
    pub service: AtlasAppService,
    pub source_fingerprint: String,
    // Keep the database and isolated source/model paths alive after every handle.
    pub(super) _directory: tempfile::TempDir,
}

impl Fixture {
    pub(super) fn seed_legacy_variant(&self, participant_key: &str, kind: &str) {
        let workspace =
            atlas_runtime::initialize_workspace(self._directory.path().join("workspace.sqlite"))
                .unwrap();
        let write = workspace
            .write(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
            .unwrap();
        assert_eq!(
            write.connection().execute(
                "UPDATE encounter_participants SET participant_kind=?1, participant_variant='elite',
                    hp_origin='derived_edited', max_hp=43, current_hp=31 WHERE participant_key=?2",
                [kind, participant_key],
            ).unwrap(),
            1
        );
        write.commit().unwrap();
    }

    pub fn corrupt_remaster_evidence(&self) {
        let workspace =
            atlas_runtime::initialize_workspace(self._directory.path().join("workspace.sqlite"))
                .unwrap();
        let write = workspace
            .write(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
            .unwrap();
        assert_eq!(
            write
                .connection()
                .execute("UPDATE remaster_pairs SET evidence_json='{}'", [])
                .unwrap(),
            1
        );
        write.commit().unwrap();
    }

    pub fn without_reference() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let service = AtlasAppService::start(AtlasAppServiceOptions {
            default_search_profile: None,
            path_mode: atlas_runtime::AtlasPathMode::Global,
            source_root: Some(directory.path().join("unused-source")),
            embedding_cache_root: Some(directory.path().join("unused-models")),
            index_path: Some(directory.path().join("absent.sqlite")),
            retrieval_mode: AppServiceRetrievalMode::OnDemandNoQueryInference,
        })
        .unwrap();
        Self {
            router: std::sync::OnceLock::new(),
            service,
            source_fingerprint: String::new(),
            _directory: directory,
        }
    }
    pub fn new() -> Self {
        Self::with_remaster(false)
    }
    pub fn with_exact_names() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("workspace.sqlite");
        let mut records = vec![record(
            "actions",
            "Item",
            json!({"_id":"aaaaaaaaaaaaaaaa","type":"action","name":"Test Action 1","system":{"traits":{"value":["fire"]}}}),
        )];
        for number in 0..6 {
            records.push(record(
                "actions",
                "Item",
                json!({"_id":format!("duplicates00000{number}"),"type":"action","name":format!("Alternate {number}")}),
            ));
        }
        let alternate_keys = records[1..]
            .iter()
            .map(|record| record.record.key().clone())
            .collect::<Vec<_>>();
        for (id, name, traits) in [
            ("bbbbbbbbbbbbbbbb", "Treat Wounds", vec![]),
            ("cccccccccccccccc", "Teleport", vec![]),
            ("dddddddddddddddd", "Bramble", vec!["fire"]),
            ("eeeeeeeeeeeeeeee", "Brimble", vec![]),
            ("ffffffffffffffff", "Lightning Bolt", vec![]),
            ("gggggggggggggggg", "Summon Fey", vec![]),
            ("hhhhhhhhhhhhhhhh", "Hunt Prey", vec!["fire"]),
            ("iiiiiiiiiiiiiiii", "Hnut Prey", vec![]),
            ("jjjjjjjjjjjjjjjj", "Fear", vec![]),
            ("kkkkkkkkkkkkkkkk", "Zorba", vec![]),
            ("llllllllllllllll", "Zorbe", vec![]),
            ("mmmmmmmmmmmmmmmm", "Zorbi", vec![]),
            ("nnnnnnnnnnnnnnnn", "Zorbo", vec![]),
        ] {
            records.push(record(
                "actions",
                "Item",
                json!({"_id":id,"type":"action","name":name,"system":{"traits":{"value":traits}}}),
            ));
        }
        let mut data = input(records, false);
        for key in alternate_keys {
            atlas_search::test_support::add_remaster_alias(&mut data, &key, "Test Action 1")
                .unwrap();
        }
        publish_input(&path, &data).unwrap();
        let service = AtlasAppService::start(AtlasAppServiceOptions {
            default_search_profile: None,
            path_mode: atlas_runtime::AtlasPathMode::Global,
            source_root: Some(directory.path().join("unused-source")),
            embedding_cache_root: Some(directory.path().join("unused-models")),
            index_path: Some(path),
            retrieval_mode: AppServiceRetrievalMode::OnDemandNoQueryInference,
        })
        .unwrap();
        Self {
            router: std::sync::OnceLock::new(),
            service,
            source_fingerprint: data.context.source_fingerprint,
            _directory: directory,
        }
    }
    pub fn with_remaster(remaster: bool) -> Self {
        Self::with_actor_adjustment(remaster, None)
    }
    pub fn with_actor_adjustment(remaster: bool, adjustment: Option<&str>) -> Self {
        Self::with_reference_data(remaster, adjustment, None, 16, Vec::new())
    }
    pub fn with_glossary() -> Self {
        Self::with_reference_data(false, None, Some(true), 16, Vec::new())
    }
    pub fn with_legacy_glossary() -> Self {
        Self::with_reference_data(false, None, Some(false), 16, Vec::new())
    }
    pub fn with_actor_armor_class(armor_class: i64) -> Self {
        Self::with_reference_data(false, None, None, armor_class, Vec::new())
    }
    pub fn with_embedded_conditions() -> Self {
        let conditions = record(
            "actors",
            "Actor",
            json!({
                "_id": "conditionactor01", "type": "npc", "name": "Condition Fixture",
                "system": {"details":{"level":{"value":1}}, "attributes":{"ac":{"value":16}}},
                "items": [
                    {"_id":"conditionitem001", "type":"condition", "name":"Clumsy",
                        "system":{"slug":"clumsy","value":{"isValued":true,"value":2},
                            "description":{"value":"<p>A clumsy movement.</p>"}}},
                    {"_id":"conditionitem002", "type":"condition", "name":"Slowed",
                        "system":{"slug":"slowed","value":{"isValued":true,"value":1}}},
                    {"_id":"conditionitem003", "type":"condition", "name":"Invisible",
                        "system":{"slug":"invisible","value":{"isValued":false,"value":null}}},
                    {"_id":"conditionitem004", "type":"condition", "name":"Sickened",
                        "system":{"slug":"sickened","value":{"isValued":true,"value":null}}},
                    {"_id":"conditionitem005", "type":"condition", "name":"Frightened",
                        "system":{"slug":"frightened","value":{"isValued":true,"value":2.5}}},
                    {"_id":"conditionitem006", "type":"action", "name":"Slow",
                        "system":{"description":{"value":"<p>Permanently Slowed 1.</p>"}}}
                ]
            }),
        );
        Self::with_reference_data(false, None, None, 16, vec![conditions])
    }
    pub fn with_jolt_coil() -> Self {
        let records = [
            ("0gxqSZhYdOeJhPrp", "Jolt Coil", 3),
            ("auEm7vmpG9V8xpAJ", "Jolt Coil (Greater)", 8),
            ("TucjFO5NQHvUUc7a", "Jolt Coil (Major)", 12),
        ]
        .into_iter()
        .map(|(id, name, level)| {
            record(
                "equipment-srd",
                "Item",
                json!({
                    "_id": id, "type": "equipment", "name": name,
                    "system": {
                        "level": {"value": level},
                        "publication": {"remaster": true},
                        "description": {"value": "<p>Jolt coil rules.</p>"},
                        "subitems": [{
                            "_id": "familychild00001", "type": "equipment", "name": "Fixture part",
                            "system": {"description": {"value": "<p>A fitted part.</p>"}}
                        }]
                    }
                }),
            )
        })
        .collect();
        Self::with_reference_data(false, None, None, 16, records)
    }
    pub(super) fn with_reference_data(
        remaster: bool,
        adjustment: Option<&str>,
        coverage: Option<bool>,
        armor_class: i64,
        extra_records: Vec<atlas_index::SourceArtifactRecordInput>,
    ) -> Self {
        let glossary = coverage == Some(true);
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("workspace.sqlite");
        let mut actor = json!({"_id":"cccccccccccccccc","type":"npc","name":"Test Creature","system":{"details":{"level":{"value":1}},"traits":{"rarity":"uncommon","value":["construct"]},"attributes":{"ac":{"value":armor_class},"hp":{"max":20}},"saves":{"fortitude":{"value":5},"reflex":{"value":6},"will":{"value":4}}},"items":[{"_id":"eeeeeeeeeeeeeeee","type":"melee","name":"Claw","system":{"bonus":{"value":7},"traits":{"value":["agile"]},"damageRolls":{"main":{"damage":"1d6+2","damageType":"slashing"}},"description":{"value":"<p>A claw.</p>"}}},{"_id":"eeeeeeeeeeeeeeee","type":"action","name":"Duplicate identity","system":{"description":{"value":"<p>Snapshot-local identity.</p>"}}}]});
        if let Some(adjustment) = adjustment {
            actor["system"]["attributes"]["adjustment"] = json!(adjustment);
        }
        if coverage.is_some() {
            actor["system"]["details"]["languages"] =
                json!({"value":["common","chthonian"],"details":"Communicates by signing."});
            actor["system"]["perception"] =
                json!({"mod":7,"senses":[{"type":"darkvision","acuity":"precise","range":60}]});
        }
        if glossary {
            actor["items"][0]["system"]["description"]["value"] =
                json!("<p>@Localize[Fixture.Language.Chthonian]</p>");
        }
        let mut records = vec![
            record(
                "actions",
                "Item",
                json!({"_id":"aaaaaaaaaaaaaaaa","type":"action","name":"Test Action 1","system":{"publication":{"remaster":false},"actionType":{"value":"action"},"actions":{"value":1},"traits":{"value":["fire"]},"description":{"value":"<p>Flame @Damage[1d6[fire]] burns.</p><h2>Lantern Colors</h2><table><tr><th>Color</th><th>Meaning</th></tr><tr><td>Amber</td><td>Stop</td></tr></table><h2>Lantern Signals</h2><p>One flash means wait.</p><p>Two flashes mean go.</p><h2>Lantern Warning</h2><p>Deals @Damage[(@actor.level)d6[@actor.flags.system.barbarian.instinct.dragon.damageType]] damage.</p>"}}}),
            ),
            record(
                "actions",
                "Item",
                json!({"_id":"bbbbbbbbbbbbbbbb","type":"action","name":"Test Action 2","system":{"publication":{"remaster":true},"description":{"value":"<p>A second flame.</p>"}}}),
            ),
            record("actors", "Actor", actor),
            record(
                "tables",
                "RollTable",
                json!({"_id":"dddddddddddddddd","name":"Signal","formula":"1d2","results":[{"_id":"ffffffffffffffff","type":"text","range":[1,2],"weight":1,"text":"A lantern flashes."}]}),
            ),
            record(
                "conditionitems",
                "Item",
                json!({"_id":"TBSHQspnbcqxsmjL","type":"condition","name":"Frightened","system":{"slug":"frightened","value":{"isValued":true,"value":1}}}),
            ),
        ];
        records.extend(extra_records);
        if glossary {
            records[0] = record(
                "actions",
                "Item",
                json!({"_id":"aaaaaaaaaaaaaaaa","type":"action","name":"Test Action 1","system":{"actionType":{"value":"action"},"actions":{"value":1},"traits":{"value":["fire"]},"description":{"value":"<p>@Localize[Fixture.Language.Chthonian] @Localize[Fixture.Sense.Darkvision] @UUID[Compendium.pf2e.bestiary-ability-glossary-srd.Item.qCCLZhnp2HhP3Ex6]</p>"}}}),
            );
        }
        if remaster {
            records.push(record("journals", "JournalEntry", json!({"_id":"editionjournal01","name":"Remaster Changes","pages":[{"_id":"editionpage00001","name":"Class Features","type":"text","text":{"content":"<p>Explicit old and new references.</p>","format":1}}]})));
        }
        if glossary {
            records.push(reference_data::darkvision_record());
            records.push(record("equipment", "Item", json!({"_id":"armor00000000000","type":"armor","name":"Fixture Chain Mail","system":{"baseItem":"chain-mail"}})));
        }
        let mut data = input(records, true);
        if remaster {
            // Give the journal's prose a known positive match to its referenced action.
            let matching_vector = data
                .semantic_units
                .iter()
                .find(|unit| unit.record.to_string() == ACTION && unit.field.is_some())
                .unwrap()
                .vector
                .clone();
            for passage in data.semantic_units.iter_mut().filter(|unit| {
                unit.record.to_string() == "journals:editionjournal01" && unit.field.is_some()
            }) {
                passage.vector.clone_from(&matching_vector);
            }
            data.remaster_pairs
                .push(atlas_index::SourceRemasterPairInput {
                    legacy: ACTION.parse().unwrap(),
                    remaster: SECOND_ACTION.parse().unwrap(),
                    provenance: Some(serde_json::from_value(json!({"record":"journals:editionjournal01","owners":[{"collection":"/pages","identity":{"Stable":"editionpage00001"}}],"field":"/text/content"})).unwrap()),
                });
        }
        let key = TraitKey::new("fire").unwrap();
        data.traits.push(TraitDefinition {
            key: key.clone(),
            label: "Fire".into(),
            label_key: None,
            description_key: None,
            description_html: None,
            authored_markup: None,
            prepared: None,
            catalogs: vec![],
            source_locations: vec![],
            source_revision: None,
            indexing_locale: "en".into(),
            content_locale: None,
        });
        let source_fingerprint = data.context.source_fingerprint.clone();
        if glossary {
            let glossary = reference_data::attach(&mut data).unwrap();
            atlas_index::test_support::publish_input_with_references(
                &path,
                &data,
                &glossary.entries,
                &glossary.notices,
            )
            .unwrap();
        } else {
            publish_input(&path, &data).unwrap();
        }
        atlas_runtime::initialize_workspace(&path).unwrap();
        let service = AtlasAppService::start(AtlasAppServiceOptions {
            default_search_profile: Some(SearchProfileId::new("bge-base")),
            path_mode: atlas_runtime::AtlasPathMode::Global,
            source_root: Some(directory.path().join("unused-source")),
            embedding_cache_root: Some(directory.path().join("unused-models")),
            index_path: Some(path),
            retrieval_mode: AppServiceRetrievalMode::OnDemandNoQueryInference,
        })
        .unwrap();
        Self {
            router: std::sync::OnceLock::new(),
            service,
            source_fingerprint,
            _directory: directory,
        }
    }

    pub fn seed_ambush(&self) -> (String, String) {
        let service = &self.service;
        let encounter_key = service
            .create_encounter(CreateEncounterRequest {
                tags: vec![],
                name: "Ambush".into(),
                description: None,
                note: None,
            })
            .unwrap()
            .encounter
            .encounter_key;
        let participant_key = self.seed_pc(&encounter_key, "Kyra", 24, 20, 15);
        (encounter_key, participant_key)
    }

    pub(super) fn seed_pc(
        &self,
        key: &str,
        name: &str,
        max_hp: i64,
        current_hp: i64,
        initiative: i64,
    ) -> String {
        let pc = self
            .service
            .add_encounter_character(
                key,
                AddEncounterCharacterRequest {
                    request_id: format!("seed-{name}").replace(' ', "-"),
                    expected_encounter_revision: self
                        .service
                        .encounter_revision(key)
                        .unwrap()
                        .revision,
                    source: EncounterCharacterSource::Manual {
                        name: name.into(),
                        level: None,
                        max_hp: Some(max_hp),
                        initiative: Some(initiative),
                    },
                },
            )
            .unwrap();
        let detail = self.service.encounter(&pc.encounter_key).unwrap();
        let actor = detail
            .participants
            .iter()
            .find(|p| p.participant_key == pc.participant_key)
            .unwrap();
        self.service
            .apply_encounter_hp_action(
                &pc.encounter_key,
                &pc.participant_key,
                ApplyEncounterHpActionRequest {
                    request_id: format!("seed-hp-{name}").replace(' ', "-"),
                    expected_revision: actor.revision,
                    context: None,
                    action: EncounterHpAction::SetCurrent {
                        input: Some(current_hp.to_string()),
                    },
                },
            )
            .unwrap();
        pc.participant_key
    }

    pub(super) fn seed_signed_positions(&self, list_key: &str) {
        let workspace =
            atlas_runtime::initialize_workspace(self._directory.path().join("workspace.sqlite"))
                .unwrap();
        let write = workspace
            .write(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
            .unwrap();
        assert_eq!(write.connection().execute(
            "UPDATE saved_list_items SET position=CASE position WHEN 1 THEN -2 ELSE position END
            WHERE list_id=(SELECT id FROM saved_lists WHERE list_key=?1)", [list_key]).unwrap(),2);
        write.commit().unwrap();
    }

    pub fn seed_research(&self) -> String {
        let service = &self.service;
        let list_key = service
            .create_saved_list(CreateSavedListRequest {
                first_item: None,
                slug: Some("research".into()),
                name: "Research".into(),
                description: None,
                tags: vec![],
            })
            .unwrap()
            .list
            .list_key;
        service
            .add_saved_list_item(
                &list_key,
                AddSavedListItemRequest {
                    record_ref: ACTION.into(),
                    note: Some("fixture note".into()),
                },
            )
            .unwrap();
        list_key
    }

    pub fn state(&self, capacity: usize) -> AtlasWebState {
        AtlasWebState::with_blocking_capacity(self.service.clone(), capacity)
    }
    pub fn router(&self) -> axum::Router {
        crate::router(self.service.clone())
    }
    pub(super) async fn review_addition(
        &self,
        reference: &str,
        addition: serde_json::Value,
    ) -> (String, serde_json::Value) {
        let (status, body) = self
            .json(
                super::Method::POST,
                &format!("/api/encounters/{reference}/addition-context"),
                Some(json!({"addition":addition})),
            )
            .await;
        assert_eq!(status, super::StatusCode::OK, "{body}");
        let reviewed: atlas_app_model::EncounterDifficultyComparison =
            serde_json::from_value(body.clone()).unwrap();
        let path = format!(
            "/api/encounters/{}/participants/record?expected_revision={}&expected_artifact_generation={}",
            reviewed.encounter_key, reviewed.revision, reviewed.artifact_generation
        );
        (path, body)
    }

    pub async fn json(
        &self,
        method: axum::http::Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> (axum::http::StatusCode, serde_json::Value) {
        use tower::ServiceExt;
        let mut request = axum::http::Request::builder().method(method).uri(path);
        let body = if let Some(body) = body {
            request = request.header("content-type", "application/json");
            axum::body::Body::from(body.to_string())
        } else {
            axum::body::Body::empty()
        };
        super::response_json(
            self.router
                .get_or_init(|| self.router())
                .clone()
                .oneshot(request.body(body).unwrap())
                .await
                .unwrap(),
        )
        .await
    }
}
