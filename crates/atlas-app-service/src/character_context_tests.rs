use super::*;
use atlas_app_model::{
    CharacterAbilityFilter, CharacterContextRequest, CharacterSection as S, CharacterSourceState,
    SheetFactRole, SheetGroupKind,
};
use serde_json::json;

fn import_source(service: &crate::AtlasAppService, json: String) -> String {
    let preview = service.preview_pathbuilder_pc(&json, None, None).unwrap();
    service
        .save_reviewed_character_import(
            SavePathbuilderPcRequest {
                request_id: format!("context-{}", next_id()),
                json: json.clone(),
                rule_links: Default::default(),
                party: None,
                expected_character_revision: None,
                expected_artifact_generation: preview.artifact_generation,
                character_key: None,
            },
            &crate::character_context::character_source_sha256(&json),
        )
        .unwrap()
        .character_key
}

#[test]
fn context_preserves_typed_availability_occurrences_and_exact_source() {
    let (_directory, service) = pathbuilder_service();
    let mut source: serde_json::Value = serde_json::from_str(&pathbuilder_export(7)).unwrap();
    let build = &mut source["build"];
    build["xp"] = json!(0);
    build["alignment"] = serde_json::Value::Null;
    build["equipment"] =
        json!([["Rope", 0, "Not Invested"], ["Rope", 2, "bag", "Invested"], {"future": true}]);
    build["armor"] = json!([{"name":"Clothing", "worn":false, "qty":"many"}]);
    build["money"] = json!({"gp":0, "sp":null, "cp":"lots"});
    build["formula"] = json!([{"type":"Alchemical", "known":["Rope"]}]);
    build["spellCasters"] = json!([{"spells":[], "prepared":[{"spellLevel":1,"list":["Test Focus Spell","Test Focus Spell"]}]}]);
    let original = format!(" {}\n", source);
    let key = import_source(&service, original.clone());
    let view = service
        .character_context(&key, CharacterContextRequest::default())
        .unwrap();
    assert_eq!(view.source_state, CharacterSourceState::Available);
    assert!(!view.sections.contains_key(&S::Source));
    let gear = view.sections[&S::Equipment]
        .presentation
        .iter()
        .find(|group| group.kind == Some(SheetGroupKind::Gear))
        .unwrap();
    assert_eq!(gear.rows[0].label, "Rope");
    assert!(
        gear.rows[0]
            .facts
            .iter()
            .any(|fact| { fact.role == Some(SheetFactRole::Quantity) && fact.value == "0" })
    );
    assert_eq!(
        view.sections[&S::Money].presentation[0].kind,
        Some(SheetGroupKind::Coins)
    );
    assert_eq!(
        view.sections[&S::Crafting].presentation[0].kind,
        Some(SheetGroupKind::Formulas)
    );
    let advancement = view.sections[&S::CharacterOptions]
        .presentation
        .iter()
        .filter(|group| group.kind == Some(SheetGroupKind::Advancement))
        .map(|group| (group.label.as_str(), group.rows.len()))
        .collect::<Vec<_>>();
    assert_eq!(advancement, [("Level 2", 2), ("Level 4", 1)]);
    let keys: std::collections::BTreeSet<_> = view
        .sections
        .values()
        .flat_map(|s| s.fields.keys().map(String::as_str))
        .collect();
    assert_eq!(
        keys,
        crate::pathbuilder_sheet::PathbuilderSheet::FACT_NAMES
            .iter()
            .copied()
            .collect()
    );
    let json = serde_json::to_value(&view).unwrap();
    let decoded: CharacterContextView = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(), json);
    assert_eq!(
        json["sections"]["identity"]["fields"]["xp"],
        json!({"state":"value","value":0})
    );
    assert_eq!(
        json["sections"]["identity"]["fields"]["alignment"]["state"],
        "null"
    );
    let entries = &json["sections"]["equipment"]["fields"]["equipment"]["value"];
    assert_eq!(entries.as_array().unwrap().len(), 3);
    assert_eq!(entries[0]["value"]["quantity"]["value"], 0);
    assert_eq!(entries[1]["value"]["container_id"]["value"], "bag");
    assert_eq!(entries[2]["state"], "unrecognized");
    let armor = &json["sections"]["equipment"]["fields"]["armor"]["value"][0]["value"];
    assert_eq!(armor["worn"]["value"], false);
    assert_eq!(armor["quantity"]["state"], "unrecognized");
    let money = &json["sections"]["money"]["fields"]["money"]["value"];
    assert_eq!(money["pp"]["state"], "missing");
    assert_eq!(money["gp"]["value"], 0);
    assert_eq!(money["sp"]["state"], "null");
    assert_eq!(money["cp"]["state"], "unrecognized");
    let prepared = &json["sections"]["spellcasting"]["fields"]["spell_casters"]["value"][0]["value"]
        ["prepared"]["value"][0]["value"]["list"]["value"];
    assert_eq!(prepared.as_array().unwrap().len(), 2);
    assert_eq!(prepared[0], prepared[1]);
    let raw = service
        .character_context(
            &key,
            CharacterContextRequest {
                sections: vec![S::Source],
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        raw.sections[&S::Source].source_json.as_deref(),
        Some(original.as_str())
    );
}

#[test]
fn money_and_crafting_read_only_their_selected_facts_and_links() {
    use atlas_search::test_support::{input, open_input_fixture, record};
    let mut fixture = input(
        vec![record(
            "items",
            "Item",
            json!({"_id":"aaaaaaaaaaaaaaaa","name":"Rope","type":"equipment"}),
        )],
        false,
    );
    fixture.context.reference_preparation = Some(crate::test_support::pf2e_preparation(
        b"crafting",
        &[("items", "pf2e")],
    ));
    let (retrieval, _artifact) = open_input_fixture(fixture).unwrap();
    let mut source: serde_json::Value = serde_json::from_str(&pathbuilder_export(7)).unwrap();
    source["build"]["formula"] = json!([{"type":"Alchemical","known":["Rope"]}]);
    source["build"]["money"] = json!({"gp":5});
    let sections = |source: &serde_json::Value, section| {
        let json = source.to_string();
        retrieval.reset_read_metrics();
        let source = crate::character_sheet::import_report::ImportExport::read(&json).unwrap();
        let view = crate::character_context::source_sections(
            Some(&source),
            None,
            Some(&retrieval),
            &[section],
        )
        .unwrap();
        (
            serde_json::to_value(view).unwrap(),
            retrieval.read_metrics().sql_statements,
        )
    };
    let pristine = sections(&source, S::Crafting);
    assert_eq!(
        pristine.0["crafting"]["record_links"],
        json!([{"record_key":"items:aaaaaaaaaaaaaaaa", "title":"Rope"}])
    );
    source["build"]["weapons"] = json!([{"name":"Longsword"}]);
    source["build"]["armor"] = json!([{"name":"Plate"}]);
    source["build"]["equipment"] = json!([["Bedroll", 1, "Not Invested"]]);
    assert_eq!(sections(&source, S::Crafting), pristine);
    let (money, statements) = sections(&source, S::Money);
    assert_eq!(statements, 0);
    assert_eq!(money["money"]["fields"]["money"]["value"]["gp"]["value"], 5);
}

#[test]
fn fresh_money_only_preview_skips_catalog_work_and_keeps_save_guards() {
    let service = crate::test_support::fixture_worker().worker;
    let source = pathbuilder_export(7);
    let preview = service
        .preview_character_import(
            &source,
            None,
            CharacterContextRequest {
                sections: vec![S::Money],
                ..Default::default()
            },
        )
        .unwrap();
    let money_reads = service.last_read_metrics();
    let full = service
        .preview_character_import(&source, None, CharacterContextRequest::default())
        .unwrap();
    assert_eq!(money_reads.sql_statements, 0, "{money_reads:?}");
    assert!(service.last_read_metrics().sql_statements > money_reads.sql_statements);
    assert_eq!(preview.source_sha256, full.source_sha256);
    assert_eq!(preview.artifact_generation, full.artifact_generation);
    assert_eq!(
        serde_json::to_value(&preview.proposed[&S::Money]).unwrap(),
        serde_json::to_value(&full.proposed[&S::Money]).unwrap()
    );
    assert_eq!(preview.proposed.len(), 1);
}

#[test]
fn refresh_shares_selected_groups_with_full_comparison_and_skips_unrequested_links() {
    let service = crate::test_support::fixture_worker().worker;
    let mut source: serde_json::Value = serde_json::from_str(&pathbuilder_export(7)).unwrap();
    source["build"]["class"] = json!("Wizard");
    source["build"]["keyability"] = json!("int");
    source["build"]["money"] = json!({"gp":5});
    source["build"]["equipment"] = json!([["Rope", 1, "Not Invested"]]);
    source["build"]["resistances"] = json!(["Cold 2"]);
    let key = import_source(&service, source.to_string());
    source["build"]["money"]["gp"] = json!(8);
    source["build"]["equipment"][0][1] = json!(3);
    source["build"]["level"] = json!(8);
    source["build"]["keyability"] = json!("wis");
    source["build"]["futureFeature"] = json!("new detail");
    let source = source.to_string();
    let preview = |sections| {
        service
            .preview_character_import(
                &source,
                Some(&key),
                CharacterContextRequest {
                    sections,
                    ..Default::default()
                },
            )
            .unwrap()
    };
    let money = preview(vec![S::Money]);
    assert_eq!(service.last_read_metrics().sql_statements, 0);
    let full = preview(vec![]);
    assert!(service.last_read_metrics().sql_statements > 0);
    let browser = service
        .preview_pathbuilder_pc(&source, Some(&key), None)
        .unwrap();
    for changes in [&money.changes, &full.changes] {
        assert_eq!(
            serde_json::to_value(changes).unwrap(),
            serde_json::to_value(&browser.changes).unwrap()
        );
    }
    let changes = browser.changes.unwrap();
    assert!(changes.sections.iter().any(|s| {
        s.label == "Stats"
            && s.changed.iter().any(|v| v == "Imported level")
            && s.changed
                .iter()
                .any(|v| v == "Ability scores · Key ability")
    }));
    assert!(
        changes
            .sections
            .iter()
            .any(|s| s.label == "Inventory" && s.changed.len() >= 2)
    );
    assert!(!changes.additional_fields_changed.is_empty());
    assert_eq!(money.source_sha256, full.source_sha256);
    assert_eq!(money.artifact_generation, browser.artifact_generation);
    let fresh = service
        .preview_character_import(&source, None, CharacterContextRequest::default())
        .unwrap();
    assert_eq!(
        serde_json::to_value(&full.proposed).unwrap(),
        serde_json::to_value(fresh.proposed).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&money.proposed[&S::Money]).unwrap(),
        serde_json::to_value(&full.proposed[&S::Money]).unwrap()
    );
    let saved = service
        .character_context(&key, CharacterContextRequest::default())
        .unwrap();
    assert_eq!(
        serde_json::to_value(full.current.unwrap()).unwrap(),
        serde_json::to_value(&saved).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&money.current.unwrap().sections[&S::Money]).unwrap(),
        serde_json::to_value(&saved.sections[&S::Money]).unwrap()
    );
}
#[test]
fn sheet_places_imported_stats_by_use_and_keeps_cli_section_membership() {
    use atlas_app_model::{SheetGroupView, SheetSectionKind};

    fn rows<'a>(groups: &'a [SheetGroupView], label: &str) -> Vec<(&'a str, &'a str)> {
        groups
            .iter()
            .find(|group| group.label == label)
            .unwrap()
            .rows
            .iter()
            .map(|row| (row.label.as_str(), row.summary_value.as_deref().unwrap()))
            .collect()
    }

    let (_directory, service) = pathbuilder_service();
    let source = json!({"success": true, "build": {
        "name": "Scholar", "level": 1, "feats": [], "specials": [], "spellCasters": [],
        "keyability": "int", "abilities": {"dex": 10}, "background": "Cook",
        "languages": ["None selected", "Common"], "size": 0, "age": "53",
        "gender": "Woman", "deity": "Brigh", "resistances": ["Fire 5"],
        "acTotal": {"acTotal": 14}
    }});
    let key = import_source(&service, source.to_string());
    let sheet = service.character_sheet(&key).unwrap().sheet;
    let groups = &sheet
        .sections
        .iter()
        .find(|s| s.kind == SheetSectionKind::Stats)
        .unwrap()
        .groups;
    assert_eq!(
        rows(groups, "Defenses"),
        [("AC", "14"), ("Resistances", "Fire 5")]
    );
    assert_eq!(
        groups
            .iter()
            .map(|group| group.label.as_str())
            .collect::<Vec<_>>(),
        ["Attributes", "Defenses", "Perception & saves", "Skills"]
    );
    let profile = &sheet
        .sections
        .iter()
        .find(|s| s.kind == SheetSectionKind::Profile)
        .unwrap()
        .groups;
    assert_eq!(
        rows(profile, "Character details"),
        [
            ("Background", "Cook"),
            ("Key ability", "Intelligence"),
            ("Languages", "Common"),
            ("Size", "0"),
            ("Age", "53"),
            ("Gender", "Woman"),
            ("Deity", "Brigh"),
        ]
    );
    assert_eq!(rows(groups, "Attributes"), [("Dexterity", "+0")]);
    assert_eq!(groups[0].rows[0].facts[0].value, "10");
    assert!(
        !groups
            .iter()
            .any(|group| group.label == "Background & details")
    );

    let context = service
        .character_context(
            &key,
            CharacterContextRequest {
                sections: vec![S::Identity, S::Statistics],
                ..Default::default()
            },
        )
        .unwrap();
    let identity = &context.sections[&S::Identity].presentation;
    assert_eq!(
        rows(identity, "Character details"),
        [("Background", "Cook"), ("Key ability", "Intelligence")]
    );
    assert_eq!(
        rows(identity, "Background & details"),
        [
            ("Languages", "Common"),
            ("Resistances", "Fire 5"),
            ("Size", "0"),
            ("Age", "53"),
            ("Gender", "Woman"),
            ("Deity", "Brigh"),
        ]
    );
    let statistics = &context.sections[&S::Statistics].presentation;
    assert_eq!(
        rows(statistics, "Ability scores"),
        [("Dexterity", "10 (+0)")]
    );
    assert_eq!(rows(statistics, "Defenses & movement"), [("AC", "14")]);

    let sparse = json!({"success": true, "build": {
        "name": "Sparse", "level": 1, "feats": [], "specials": [], "spellCasters": [],
        "keyability": "int"
    }});
    let preview = service
        .preview_pathbuilder_pc(&sparse.to_string(), None, None)
        .unwrap();
    let groups = &preview
        .sheet
        .sections
        .iter()
        .find(|s| s.kind == SheetSectionKind::Stats)
        .unwrap()
        .groups;
    assert_eq!(groups.len(), 1);
    let skills = &groups[0];
    assert_eq!(skills.label, "Skills");
    assert_eq!(skills.rows.len(), 16);
    assert!(skills.rows.iter().all(|row| row.summary_value.is_none()));
    let profile = &preview
        .sheet
        .sections
        .iter()
        .find(|s| s.kind == SheetSectionKind::Profile)
        .unwrap()
        .groups;
    assert_eq!(
        rows(profile, "Character details"),
        [("Key ability", "Intelligence")]
    );
}

#[test]
fn current_identity_and_party_order_are_independent_of_imported_sheet() {
    let (_directory, service) = pathbuilder_service();
    let key = import_source(&service, pathbuilder_export(7));
    let first = service.character(&key).unwrap();
    service
        .edit_character_metadata(
            &key,
            first.character_revision,
            Some("Current wizard".into()),
            Some(Some(8)),
        )
        .unwrap();
    let second = character(&service, "Manual PC", None);
    let current = service.character(&key).unwrap();
    let party = party(&service, "Context party", &[&second, &current]);
    let view = service
        .party_context(
            &party.party_key,
            CharacterContextRequest {
                sections: vec![S::Equipment],
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        view.members[0].character.character_key,
        second.character_key
    );
    assert_eq!(view.members[0].source_state, CharacterSourceState::NoImport);
    assert_eq!(view.members[1].character.name, "Current wizard");
    assert_eq!(view.members[1].character.level, Some(8));
    assert_eq!(view.members[1].imported_identity.as_ref().unwrap().level, 7);
    assert_eq!(view.members[1].selected_sections, [S::Equipment]);
}

#[test]
fn metadata_edits_preserve_import_bytes_and_distinguish_omitted_and_cleared_levels() {
    let (_directory, service) = pathbuilder_service();
    let key = import_source(&service, pathbuilder_export(7));
    let workspace = atlas_runtime::initialize_workspace(service.workspace_path()).unwrap();
    let schema = atlas_runtime::WORKSPACE_SCHEMA_VERSION;
    let write = workspace.write(schema).unwrap();
    // Valid JSON retained from an older writer need not use today's encoding.
    write.connection().execute(
        "UPDATE characters SET reference_payload=' ' || reference_payload WHERE character_key=?1",
        [&key],
    ).unwrap();
    write.commit().unwrap();
    let saved_bytes = || -> (String, String) {
        workspace.read(schema).unwrap().connection().query_row(
            "SELECT reference_payload,pathbuilder_source FROM characters WHERE character_key=?1",
            [&key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).unwrap()
    };
    let original = saved_bytes();

    let receipt = service
        .edit_character_metadata(&key, 0, Some(" Current name ".into()), None)
        .unwrap();
    assert!(receipt.available);
    assert_eq!(receipt.character_key, key);
    let renamed = service.character(&key).unwrap();
    assert_eq!(renamed.name, "Current name");
    assert_eq!(renamed.level, Some(7));

    service
        .edit_character_metadata(&key, renamed.character_revision, None, Some(None))
        .unwrap();
    let cleared = service.character(&key).unwrap();
    assert_eq!(cleared.name, "Current name");
    assert_eq!(cleared.level, None);

    service
        .update_character(
            &key,
            UpdateCharacterRequest {
                expected_revision: cleared.character_revision,
                name: cleared.name.clone(),
                level: Some(cleared.level),
            },
        )
        .unwrap();
    assert_eq!(
        service.character(&key).unwrap().character_revision,
        cleared.character_revision + 1
    );
    assert_eq!(saved_bytes(), original);
}

#[test]
fn damaged_reference_rejects_metadata_edits_before_stale_revision_or_invalid_fields() {
    let (_directory, service) = service();
    let pc = character(&service, "Original", None);
    let workspace = atlas_runtime::initialize_workspace(service.workspace_path()).unwrap();
    let schema = atlas_runtime::WORKSPACE_SCHEMA_VERSION;
    let write = workspace.write(schema).unwrap();
    write
        .connection()
        .execute(
            "UPDATE characters SET reference_payload='{}' WHERE character_key=?1",
            [&pc.character_key],
        )
        .unwrap();
    write.commit().unwrap();

    let error = service
        .edit_character_metadata(
            &pc.character_key,
            pc.character_revision + 1,
            Some("".into()),
            Some(Some(21)),
        )
        .unwrap_err()
        .into_app_error();
    assert_eq!(error.code, AppErrorCode::InvalidRequest);
    assert!(
        error.message.contains("missing field `abilities`"),
        "{}",
        error.message
    );
    let stored = service.characters().unwrap().characters.pop().unwrap();
    assert_eq!(stored.name, pc.name);
    assert_eq!(stored.level, pc.level);
    assert_eq!(stored.revision, pc.character_revision);
}

#[test]
fn reviewed_import_checks_exact_source_before_writing_and_preview_is_read_only() {
    let (_directory, service) = pathbuilder_service();
    let original = pathbuilder_export(7);
    let preview = service
        .preview_character_import(&original, None, CharacterContextRequest::default())
        .unwrap();
    assert!(service.characters().unwrap().characters.is_empty());
    let changed = format!("{} ", original);
    let request = SavePathbuilderPcRequest {
        request_id: "changed-export".into(),
        json: changed,
        rule_links: Default::default(),
        party: None,
        expected_character_revision: None,
        expected_artifact_generation: preview.artifact_generation,
        character_key: None,
    };
    let error = service
        .save_reviewed_character_import(request, &preview.source_sha256)
        .unwrap_err()
        .into_app_error();
    assert_eq!(error.code, AppErrorCode::InvalidRequest);
    assert!(
        error.message.contains("export changed"),
        "{}",
        error.message
    );
    assert!(service.characters().unwrap().characters.is_empty());
}

#[test]
fn valid_manual_link_is_not_misclassified_by_automatic_ambiguity() {
    let (_directory, service) = pathbuilder_service();
    let key = import_source(&service, pathbuilder_export(7));
    let request = CharacterContextRequest {
        sections: vec![S::Abilities],
        abilities: CharacterAbilityFilter {
            needs_review: true,
            ..Default::default()
        },
    };
    let before = service.character_context(&key, request.clone()).unwrap();
    let unresolved = before.sections[&S::Abilities]
        .abilities
        .as_ref()
        .unwrap()
        .entries
        .iter()
        .find(|a| a.ability.label == "Counterspell")
        .unwrap();
    let generation = service
        .preview_pathbuilder_pc(&pathbuilder_export(7), Some(&key), None)
        .unwrap()
        .artifact_generation;
    service
        .save_pc_ability_link(
            &key,
            &unresolved.ability.ability_key,
            SavePcAbilityLinkRequest {
                expected_character_revision: before.character.revision,
                selection: PcAbilitySelection::Manual {
                    record_key: "feats:testfeat00000001".parse().unwrap(),
                    expected_artifact_generation: generation,
                },
            },
        )
        .unwrap();
    let after = service.character_context(&key, request).unwrap();
    assert!(
        !after.sections[&S::Abilities]
            .abilities
            .as_ref()
            .unwrap()
            .entries
            .iter()
            .any(|a| a.ability.label == "Counterspell")
    );
}

#[test]
fn discovery_rejects_duplicate_names_and_stale_roster_edits_preserve_state() {
    let (_directory, service) = service();
    let first = character(&service, "Same name", Some(7));
    let second = character(&service, "Same name", Some(8));
    let error = service
        .character_context("Same name", CharacterContextRequest::default())
        .unwrap_err()
        .into_app_error();
    assert_eq!(error.code, atlas_app_model::AppErrorCode::InvalidRequest);
    let mut keys = [&first.character_key, &second.character_key];
    keys.sort();
    assert_eq!(
        error.details.unwrap()["candidates"],
        json!([{"key":keys[0],"name":"Same name"},{"key":keys[1],"name":"Same name"}])
    );
    let party = party(&service, "Party", &[&first, &second]);
    let changed = service
        .edit_party(
            &party.party_key,
            party.revision,
            PartyEdit::Rename {
                name: "Renamed".into(),
            },
            None,
        )
        .unwrap();
    assert_eq!(
        service
            .edit_party(
                &party.party_key,
                party.revision,
                PartyEdit::Remove {
                    character_keys: vec![first.character_key.clone()]
                },
                None
            )
            .unwrap_err()
            .into_app_error()
            .code,
        AppErrorCode::PartyConflict
    );
    let mut stale = member(&second);
    stale.expected_character_revision += 1;
    assert_eq!(
        service
            .edit_party(
                &party.party_key,
                changed.revision,
                PartyEdit::SetLevels {
                    updates: vec![member(&first), stale]
                        .into_iter()
                        .map(|m| CharacterLevelUpdate {
                            character_key: m.character_key,
                            expected_character_revision: m.expected_character_revision,
                            level: Some(9)
                        })
                        .collect()
                },
                None
            )
            .unwrap_err()
            .into_app_error()
            .code,
        AppErrorCode::CharacterConflict
    );
    assert_eq!(
        service.character(&first.character_key).unwrap().level,
        Some(7)
    );
    assert_eq!(service.party_roster(&party.party_key).unwrap(), changed);
}

#[test]
fn saved_sheet_states_and_owner_isolation_work_without_reference_content() {
    let (_directory, service) = service();
    let manual = character(&service, "Owned PC", Some(7));
    let request = CharacterContextRequest {
        sections: vec![S::Equipment],
        ..Default::default()
    };
    assert_eq!(
        service
            .character_context(&manual.character_key, request.clone())
            .unwrap()
            .source_state,
        CharacterSourceState::NoImport
    );
    let workspace = atlas_runtime::initialize_workspace(service.workspace_path()).unwrap();
    let write = workspace
        .write(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    let source = r#"{"success":true,"build":{"name":"Imported PC","level":7,"feats":[],"specials":[],"spellCasters":[],"equipment":[["Rope",1,"Not Invested"]]}}"#;
    write
        .connection()
        .execute(
            "UPDATE characters SET reference_payload='{\"abilities\":[]}' WHERE character_key=?1",
            [&manual.character_key],
        )
        .unwrap();
    write.commit().unwrap();
    assert_eq!(
        service
            .character_context(&manual.character_key, request.clone())
            .unwrap()
            .source_state,
        CharacterSourceState::ReferenceOnly
    );
    let write = workspace
        .write(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    write
        .connection()
        .execute(
            "UPDATE characters SET pathbuilder_source=?1 WHERE character_key=?2",
            [source, manual.character_key.as_str()],
        )
        .unwrap();
    write
        .connection()
        .execute(
            "INSERT INTO principals(principal_key,name) VALUES('foreign-context-owner','Foreign')",
            [],
        )
        .unwrap();
    write.connection().execute("INSERT INTO characters(character_key,owner_id,name,level,reference_payload,pathbuilder_source) SELECT 'foreign-context-pc',p.id,c.name,c.level,c.reference_payload,c.pathbuilder_source FROM characters c,principals p WHERE c.character_key=?1 AND p.principal_key='foreign-context-owner'", [&manual.character_key]).unwrap();
    write.commit().unwrap();
    let view = service
        .character_context(&manual.character_key, request.clone())
        .unwrap();
    assert_eq!(view.source_state, CharacterSourceState::Available);
    let sheet = service
        .character_sheet(&manual.character_key)
        .unwrap()
        .sheet;
    assert_eq!(sheet.name, "Imported PC");
    let json = serde_json::to_value(view).unwrap();
    assert_eq!(
        json["sections"]["equipment"]["fields"]["equipment"]["value"][0]["value"]["name"]["value"],
        "Rope"
    );
    assert_eq!(
        service
            .character_context("foreign-context-pc", request)
            .unwrap_err()
            .into_app_error()
            .code,
        AppErrorCode::CharacterNotFound
    );
    // A missing publication is expected offline. A broken catalog read must
    // remain observable even when the saved part of the sheet can be loaded.
    let write = workspace
        .write(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    write
        .connection()
        .execute_batch("ALTER TABLE artifact_context RENAME TO unavailable_test_catalog")
        .unwrap();
    write.commit().unwrap();
    let error = service
        .character_sheet(&manual.character_key)
        .unwrap_err()
        .into_app_error();
    assert_eq!(error.code, AppErrorCode::QueryFailed);
}

#[test]
fn character_lookup_honors_legacy_keys_exact_names_and_owner_scope() {
    let (_directory, service) = service();
    let workspace = atlas_runtime::initialize_workspace(service.workspace_path()).unwrap();
    let write = workspace
        .write(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    write.connection().execute_batch(
        "INSERT INTO characters(character_key,owner_id,name) VALUES('member_legacy',1,'Legacy');
         INSERT INTO principals(principal_key,name) VALUES('other-legacy-owner','Another owner');
         INSERT INTO characters(character_key,owner_id,name)
         SELECT 'other-member',id,'member_legacy' FROM principals WHERE principal_key='other-legacy-owner';",
    ).unwrap();
    write.commit().unwrap();
    let namesake = character(&service, "member_legacy", None);
    let lookup = |query| service.character_context(query, CharacterContextRequest::default());
    assert_eq!(
        lookup("member_legacy").unwrap().character.character_key,
        "member_legacy"
    );
    assert_eq!(
        lookup(" member_legacy ").unwrap().character.character_key,
        namesake.character_key
    );
    assert_eq!(
        lookup("MEMBER_LEGACY").unwrap_err().into_app_error().code,
        AppErrorCode::CharacterNotFound
    );
}

#[test]
fn party_lookup_prefers_exact_keys_then_owner_scoped_case_sensitive_names() {
    let (_directory, service) = service();
    let hero = party(&service, "Heroes", &[]);
    let namesake = party(&service, &hero.party_key, &[]);
    let other = party(&service, "Heroes", &[]);
    assert_eq!(
        service.party_roster(&hero.party_key).unwrap().party_key,
        hero.party_key
    );
    assert_eq!(
        service
            .party_roster(&format!(" {} ", hero.party_key))
            .unwrap()
            .party_key,
        namesake.party_key
    );
    let miss = service.party_roster("heroes").unwrap_err().into_app_error();
    assert_eq!(miss.code, atlas_app_model::AppErrorCode::PartyNotFound);
    let error = service
        .party_roster(" Heroes ")
        .unwrap_err()
        .into_app_error();
    let mut keys = [hero.party_key, other.party_key];
    keys.sort();
    assert_eq!(error.code, atlas_app_model::AppErrorCode::InvalidRequest);
    assert_eq!(
        error.details.unwrap()["candidates"],
        json!([
            {"key":keys[0],"name":"Heroes"},{"key":keys[1],"name":"Heroes"}
        ])
    );
}

#[test]
fn source_and_sheet_keep_existing_unresolved_container_order() {
    let (_directory, service) = pathbuilder_service();
    let mut source: serde_json::Value = serde_json::from_str(&pathbuilder_export(7)).unwrap();
    source["build"]["equipment"] = json!([
        ["Rope", 1, "9", "Invested"],
        ["Bedroll", 1, "2", "Not Invested"],
        ["Torch", 2, "9", "Not Invested"],
    ]);
    let json = source.to_string();
    let source = crate::character_sheet::import_report::ImportExport::read(&json).unwrap();
    let report =
        crate::character_context::source_sections(Some(&source), None, None, &[S::Equipment])
            .unwrap();
    let preview = service.preview_pathbuilder_pc(&json, None, None).unwrap();
    let sheet = preview
        .sheet
        .sections
        .iter()
        .find(|section| section.kind == atlas_app_model::SheetSectionKind::Inventory)
        .unwrap();
    let unresolved = |groups: &[atlas_app_model::SheetGroupView]| {
        groups
            .iter()
            .filter(|group| group.label.starts_with("Unresolved container"))
            .map(|group| {
                (
                    group.container_id.clone().unwrap(),
                    group
                        .rows
                        .iter()
                        .map(|row| row.label.clone())
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>()
    };
    let nine = ("9".to_owned(), vec!["Rope".to_owned(), "Torch".to_owned()]);
    let two = ("2".to_owned(), vec!["Bedroll".to_owned()]);
    assert_eq!(
        unresolved(&report[&S::Equipment].presentation),
        [nine.clone(), two.clone()]
    );
    assert_eq!(unresolved(&sheet.groups), [two, nine]);
}

#[test]
fn import_comparison_tracks_container_names_by_id_and_item_edits_separately() {
    let (_directory, service) = pathbuilder_service();
    let mut previous: serde_json::Value = serde_json::from_str(&pathbuilder_export(7)).unwrap();
    previous["build"]["equipmentContainers"] = json!({
        "full":{"containerName":"Backpack"}, "empty":{"containerName":"Spare bag"}
    });
    previous["build"]["equipment"] = json!([["Rope", 1, "full", "Invested"]]);
    let key = import_source(&service, previous.to_string());
    let changes = |source: &serde_json::Value| {
        service
            .preview_pathbuilder_pc(&source.to_string(), Some(&key), None)
            .unwrap()
            .changes
            .unwrap()
            .sections
            .into_iter()
            .find(|s| s.label == "Inventory")
            .unwrap_or_default()
    };
    assert!(changes(&previous).changed.is_empty());
    let mut next = previous.clone();
    next["build"]["equipmentContainers"]["full"]["containerName"] = json!("Field pack");
    next["build"]["equipmentContainers"]["empty"]["containerName"] = json!("Pouch");
    next["build"]["equipment"][0][1] = json!(2);
    let inventory = changes(&next);
    assert_eq!(
        inventory.changed,
        [
            "Field pack · Rope",
            "Container · Spare bag → Pouch",
            "Container · Backpack → Field pack"
        ]
    );
    assert!(inventory.added.is_empty() && inventory.removed.is_empty());
    next = previous.clone();
    next["build"]["equipmentContainers"]["duplicate"] = json!({"containerName":"Backpack"});
    let inventory = changes(&next);
    assert_eq!(inventory.added.len(), 1);
    assert!(inventory.changed.is_empty() && inventory.removed.is_empty());
    next["build"]["equipmentContainers"]
        .as_object_mut()
        .unwrap()
        .remove("empty");
    next["build"]["equipmentContainers"]["another-id"] = json!({"containerName":"Satchel"});
    let inventory = changes(&next);
    assert!(inventory.changed.is_empty());
    assert!(inventory.added.contains(&"Satchel · Container".into()));
    assert_eq!(inventory.removed, ["Spare bag · Container"]);
}

#[test]
fn refresh_reports_rule_link_changes_when_the_previous_export_is_unavailable() {
    let (_directory, service) = pathbuilder_service();
    let source = pathbuilder_export(7);
    let manual = character(&service, "Manual", Some(1));
    let manual_changes = service
        .preview_pathbuilder_pc(&source, Some(&manual.character_key), None)
        .unwrap()
        .changes
        .unwrap();
    assert!(!manual_changes.had_sheet);
    assert!(manual_changes.sections.is_empty());
    assert!(manual_changes.additional_fields_changed.is_empty());

    let key = import_source(&service, source.clone());
    let previous = service
        .preview_pathbuilder_pc(&source, Some(&key), None)
        .unwrap();
    let counterspell = previous
        .sections
        .iter()
        .flat_map(|section| &section.abilities)
        .find(|entry| entry.label == "Counterspell")
        .unwrap();
    service
        .save_pc_ability_link(
            &key,
            &counterspell.ability_key,
            SavePcAbilityLinkRequest {
                expected_character_revision: previous.character_revision.unwrap(),
                selection: PcAbilitySelection::Manual {
                    record_key: "feats:testfeat00000001".parse().unwrap(),
                    expected_artifact_generation: previous.artifact_generation,
                },
            },
        )
        .unwrap();
    let workspace = atlas_runtime::initialize_workspace(service.workspace_path()).unwrap();
    let write = workspace
        .write(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    write
        .connection()
        .execute(
            "UPDATE characters SET pathbuilder_source=NULL WHERE character_key=?1",
            [&key],
        )
        .unwrap();
    write.commit().unwrap();

    let retained = service
        .preview_pathbuilder_pc(&source, Some(&key), None)
        .unwrap()
        .changes
        .unwrap();
    assert!(!retained.had_sheet);
    assert_eq!(retained.retained_corrections, 1);
    assert!(retained.removed_corrections.is_empty());
    assert!(retained.sections.is_empty());

    let mut replacement: serde_json::Value = serde_json::from_str(&source).unwrap();
    replacement["build"]["feats"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    let replacement = replacement.to_string();
    let removed = service
        .preview_pathbuilder_pc(&replacement, Some(&key), None)
        .unwrap()
        .changes
        .unwrap();
    assert!(!removed.had_sheet);
    assert_eq!(removed.removed_corrections, ["Counterspell"]);
    assert_eq!(removed.retained_corrections, 0);
    assert_eq!(removed.sections.len(), 1);
    assert_eq!(removed.sections[0].label, "Rules reference");
    assert_eq!(removed.sections[0].removed, ["Counterspell"]);
    assert!(removed.additional_fields_changed.is_empty());

    let cli = service
        .preview_character_import(
            &replacement,
            Some(&key),
            CharacterContextRequest {
                sections: vec![S::Money],
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        cli.current.unwrap().source_state,
        CharacterSourceState::ReferenceOnly
    );
    assert_eq!(
        serde_json::to_value(cli.changes).unwrap(),
        serde_json::to_value(removed).unwrap()
    );
}

#[test]
fn import_comparison_counts_a_single_removed_duplicate() {
    let (_directory, service) = pathbuilder_service();
    let before = json!({"success": true, "build": {
        "name": "Packed", "level": 2, "feats": [], "specials": [], "spellCasters": [],
        "equipment": [["Rope", 1, "Not Invested"], ["Rope", 1, "Not Invested"]],
    }});
    let key = import_source(&service, before.to_string());
    let mut after = before;
    after["build"]["equipment"].as_array_mut().unwrap().pop();
    let changes = service
        .preview_pathbuilder_pc(&after.to_string(), Some(&key), None)
        .unwrap()
        .changes
        .unwrap();
    assert!(changes.had_sheet);
    assert_eq!(changes.sections.len(), 1);
    let inventory = &changes.sections[0];
    assert_eq!(inventory.label, "Inventory");
    assert_eq!(inventory.removed, ["Loose gear · Rope"]);
    assert!(inventory.added.is_empty() && inventory.changed.is_empty());
}

#[test]
fn import_comparison_identifies_spells_moved_between_same_named_casters() {
    let (_directory, service) = pathbuilder_service();
    let mut before: serde_json::Value = serde_json::from_str(&pathbuilder_export(7)).unwrap();
    before["build"]["spellCasters"] = json!([
        {"name":"Shared", "magicTradition":"divine", "ability":"wis", "spellcastingType":"prepared",
            "spells":[{"spellLevel":2,"list":["Heal"]}]},
        {"name":"Shared", "magicTradition":"arcane", "ability":"int", "spellcastingType":"prepared",
            "spells":[{"spellLevel":2,"list":["Force Barrage"]}]}
    ]);
    let key = import_source(&service, before.to_string());
    let mut after = before;
    after["build"]["spellCasters"][0]["spells"][0]["list"][0] = json!("Force Barrage");
    after["build"]["spellCasters"][1]["spells"][0]["list"][0] = json!("Heal");
    let json = after.to_string();
    let cli = service
        .preview_character_import(&json, Some(&key), CharacterContextRequest::default())
        .unwrap();
    let browser = service
        .preview_pathbuilder_pc(&json, Some(&key), None)
        .unwrap();
    assert_eq!(
        serde_json::to_value(cli.changes).unwrap(),
        serde_json::to_value(&browser.changes).unwrap()
    );
    let magic = browser
        .changes
        .unwrap()
        .sections
        .into_iter()
        .find(|section| section.label == "Magic")
        .unwrap();
    assert_eq!(
        magic.added,
        [
            "Shared (arcane, prepared, int) · Heal",
            "Shared (divine, prepared, wis) · Force Barrage"
        ]
    );
    assert_eq!(
        magic.removed,
        [
            "Shared (arcane, prepared, int) · Force Barrage",
            "Shared (divine, prepared, wis) · Heal"
        ]
    );
}

#[test]
fn import_comparison_preserves_casters_across_reordering_and_field_edits() {
    let (_directory, service) = pathbuilder_service();
    let mut before: serde_json::Value = serde_json::from_str(&pathbuilder_export(7)).unwrap();
    before["build"]["spellCasters"] = json!([
        {"name":"Temple", "magicTradition":"divine", "ability":"wis", "spellcastingType":"prepared",
            "perDay":[0,2], "spells":[{"spellLevel":1,"list":["Heal", "Bless"]}],
            "prepared":[{"spellLevel":1,"list":["Heal", "Heal"]}]},
        {"name":"School", "magicTradition":"arcane", "spells":[{"spellLevel":1,"list":["Force Barrage"]}]},
    ]);
    let key = import_source(&service, before.to_string());
    let mut after = before;
    after["build"]["spellCasters"][0]["spells"][0]["list"]
        .as_array_mut()
        .unwrap()
        .reverse();
    after["build"]["spellCasters"]
        .as_array_mut()
        .unwrap()
        .reverse();
    let changes = |json: &serde_json::Value| {
        service
            .preview_pathbuilder_pc(&json.to_string(), Some(&key), None)
            .unwrap()
            .changes
            .unwrap()
            .sections
    };
    assert!(changes(&after).is_empty());

    let caster = &mut after["build"]["spellCasters"][1];
    caster["spellcastingType"] = json!("spontaneous");
    caster["ability"] = json!("cha");
    caster["perDay"][1] = json!(3);
    caster["prepared"][0]["list"].as_array_mut().unwrap().pop();
    let sections = changes(&after);
    let magic = sections
        .iter()
        .find(|section| section.label == "Magic")
        .unwrap();
    assert_eq!(
        magic.changed,
        [
            "Temple · Casting type",
            "Temple · Key ability",
            "Temple · Rank 1"
        ]
    );
    assert_eq!(magic.removed, ["Temple · Heal"]);
    assert!(magic.added.is_empty());
}

#[test]
fn import_comparison_keeps_ambiguous_caster_bundles_grouped() {
    let (_directory, service) = pathbuilder_service();
    let mut before: serde_json::Value = serde_json::from_str(&pathbuilder_export(7)).unwrap();
    before["build"]["spellCasters"] = json!([
        {"name":"Shared", "magicTradition":"divine", "spells":[{"spellLevel":1,"list":["Heal","Heal"]}]},
        {"name":"Shared", "magicTradition":"divine", "spells":[{"spellLevel":1,"list":["Bless","Bless"]}]}
    ]);
    let key = import_source(&service, before.to_string());
    let mut after = before;
    for caster in after["build"]["spellCasters"].as_array_mut().unwrap() {
        caster["spells"][0]["list"] = json!(["Heal", "Bless"]);
    }
    let changes = service
        .preview_pathbuilder_pc(&after.to_string(), Some(&key), None)
        .unwrap()
        .changes
        .unwrap();
    let magic = changes
        .sections
        .iter()
        .find(|section| section.label == "Magic")
        .unwrap();
    assert_eq!(magic.changed, ["Shared · Casting entries"]);
    assert!(magic.added.is_empty() && magic.removed.is_empty());
}

#[test]
fn import_comparison_compares_unordered_memberships_and_preserves_counts() {
    let (_directory, service) = pathbuilder_service();
    let mut before: serde_json::Value = serde_json::from_str(&pathbuilder_export(7)).unwrap();
    let build = before["build"].as_object_mut().unwrap();
    build.insert("languages".into(), json!(["Common", "Dwarven", "Common"]));
    build.insert("resistances".into(), json!(["Cold 2", "Fire 2"]));
    build.insert(
        "specificProficiencies".into(),
        json!({"martial":["Spear","Longsword"]}),
    );
    build.insert(
        "pets".into(),
        json!([{"name":"Pip","specializations":["Daredevil","Racer"]}]),
    );
    build.insert(
        "weapons".into(),
        json!([{"name":"Spear","runes":["flaming","frost"]}]),
    );
    build.insert(
        "armor".into(),
        json!([{"name":"Full Plate","runes":["winged","shadow"]}]),
    );
    let key = import_source(&service, before.to_string());
    let mut after = before;
    for path in [
        "/build/languages",
        "/build/resistances",
        "/build/specificProficiencies/martial",
        "/build/pets/0/specializations",
        "/build/weapons/0/runes",
        "/build/armor/0/runes",
    ] {
        let values = after.pointer_mut(path).unwrap().as_array_mut().unwrap();
        values.rotate_right(1);
    }
    let changes = |json: &serde_json::Value| {
        service
            .preview_pathbuilder_pc(&json.to_string(), Some(&key), None)
            .unwrap()
            .changes
            .unwrap()
    };
    assert!(changes(&after).sections.is_empty());
    after["build"]["languages"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    let result = changes(&after);
    assert_eq!(result.sections.len(), 1);
    assert_eq!(
        result.sections[0].changed,
        ["Character details · Languages"]
    );
}

#[test]
fn import_comparison_reports_boost_fields_and_unplaced_feat_changes() {
    let (_directory, service) = pathbuilder_service();
    let mut before: serde_json::Value = serde_json::from_str(&pathbuilder_export(7)).unwrap();
    before["build"]["abilities"]["breakdown"] = json!({
        "ancestryBoosts":["wis"],"mapLevelledBoosts":{"5":["int","dex"]}
    });
    before["build"]["feats"] = json!([["Toughness", null, "General Feat", 2.5]]);
    let key = import_source(&service, before.to_string());
    let mut after = before;
    after["build"]["abilities"]["breakdown"]["ancestryBoosts"][0] = json!("int");
    after["build"]["abilities"]["breakdown"]["mapLevelledBoosts"]["5"][1] = json!("str");
    after["build"]["feats"][0][2] = json!("Skill Feat");
    let changes = service
        .preview_pathbuilder_pc(&after.to_string(), Some(&key), None)
        .unwrap()
        .changes
        .unwrap();
    let progression = changes
        .sections
        .iter()
        .find(|section| section.label == "Progression")
        .unwrap();
    assert_eq!(
        progression.changed,
        [
            "Ability boosts · Ancestry boosts",
            "Ability boosts · Level 5 boosts",
            "Feats & features · Toughness",
        ]
    );
    assert!(progression.added.is_empty() && progression.removed.is_empty());
}
