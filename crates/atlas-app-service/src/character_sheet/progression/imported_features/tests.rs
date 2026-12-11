use super::*;
use atlas_search::test_support::{
    ReferencePreparation, hash, input, open_input_fixture, reference_inventory_identity,
};
use serde_json::{Value, json};

fn feature(id: &str, name: &str, tags: Value, rules: Value) -> Value {
    json!({
        "_id": id, "name": name, "type": "feat",
        "system": {"category": "classfeature", "traits": {"otherTags": tags, "value": ["alchemist"]}, "rules": rules}
    })
}

fn corpus(
    variant_is_feat: bool,
    field_predicate: Option<&str>,
) -> (
    AtlasRetrievalService,
    atlas_search::test_support::FixtureArtifact,
) {
    use atlas_search::test_support::record;
    let grant = |id: &str| json!({"key": "GrantItem", "uuid": format!("Compendium.pf2e.classfeatures.Item.{id}")});
    let mut binding = json!({
        "key": "ActiveEffectLike", "mode": "override", "path": "flags.system.alchemist",
        "value": {"fieldDiscovery": if variant_is_feat {
            "Compendium.pf2e.classfeatures.Item.discoverybomber1"
        } else {
            "Compendium.pf2e.actionspf2e.Item.discoverybomber1"
        }},
    });
    if let Some(predicate) = field_predicate {
        binding["predicate"] = json!([predicate]);
    }
    let variant = if variant_is_feat {
        record(
            "classfeatures",
            "Item",
            feature(
                "discoverybomber1",
                "Field Discovery (Bomber)",
                json!([]),
                json!([]),
            ),
        )
    } else {
        record(
            "actionspf2e",
            "Item",
            json!({
                "_id":"discoverybomber1", "name":"Off-class reaction", "type":"action",
                "system":{"actionType":{"value":"reaction"}}
            }),
        )
    };
    let alchemist = json!({
        "_id":"alchemistclass01", "name":"Alchemist", "type":"class", "system":{"items":{
            "alchemy":{"name":"Alchemy","uuid":"Compendium.pf2e.classfeatures.Item.alchemyfeature01","level":1},
            "field":{"name":"Research Field","uuid":"Compendium.pf2e.classfeatures.Item.researchfield001","level":1},
            "discovery":{"name":"Field Discovery","uuid":"Compendium.pf2e.classfeatures.Item.fielddiscovery01","level":5},
            "mastery":{"name":"Alchemical Mastery","uuid":"Compendium.pf2e.classfeatures.Item.classmastery0010","level":17},
            "missing":{"name":"Missing level","uuid":"Compendium.pf2e.classfeatures.Item.missinggrade0001"}
        }}
    });
    let mut gated = grant("conditional00001");
    gated["predicate"] = json!(["some:condition"]);
    let mut altered = grant("alteredfeature01");
    altered["alterations"] = json!([{"mode":"override","property":"badge-value","value":2}]);
    let mut fixture = input(
        vec![
            record("classes", "Item", alchemist),
            record(
                "classfeatures",
                "Item",
                feature(
                    "alchemyfeature01",
                    "Alchemy",
                    json!([]),
                    json!([
                        grant("advancedalche001"),
                        grant("quickalchefeat01"),
                        gated,
                        altered
                    ]),
                ),
            ),
            record(
                "classfeatures",
                "Item",
                feature("advancedalche001", "Advanced Alchemy", json!([]), json!([])),
            ),
            record(
                "feats-srd",
                "Item",
                json!({
                    "_id":"advancedarchet01","name":"Advanced Alchemy","type":"feat","system":{"category":"archetype"}
                }),
            ),
            record(
                "classfeatures",
                "Item",
                feature(
                    "conditional00001",
                    "Conditional grant",
                    json!([]),
                    json!([]),
                ),
            ),
            record(
                "classfeatures",
                "Item",
                feature("alteredfeature01", "Altered feature", json!([]), json!([])),
            ),
            record(
                "classfeatures",
                "Item",
                feature("missinggrade0001", "Missing level", json!([]), json!([])),
            ),
            record(
                "classfeatures",
                "Item",
                feature(
                    "quickalchefeat01",
                    "Quick Alchemy",
                    json!([]),
                    json!([
                        {"key":"GrantItem", "uuid":"Compendium.pf2e.actionspf2e.Item.quickalcheact001"}
                    ]),
                ),
            ),
            record(
                "actionspf2e",
                "Item",
                json!({
                    "_id":"quickalcheact001","name":"Quick Alchemy","type":"action",
                    "system":{"actionType":{"value":"action"},"actions":{"value":1}}
                }),
            ),
            record(
                "classfeatures",
                "Item",
                feature(
                    "researchfield001",
                    "Research Field",
                    json!([]),
                    json!([
                        {"key":"ChoiceSet","flag":"researchField","choices":{"filter":["item:tag:alchemist-research-field"]}},
                        {"key":"GrantItem","uuid":"{item|flags.system.rulesSelections.researchField}"}
                    ]),
                ),
            ),
            record(
                "classfeatures",
                "Item",
                feature(
                    "bomberfeature001",
                    "Bomber",
                    json!(["alchemist-research-field"]),
                    json!([binding]),
                ),
            ),
            record(
                "classfeatures",
                "Item",
                feature(
                    "toxicrole0000010",
                    "Toxicologist",
                    json!(["alchemist-research-field"]),
                    json!([]),
                ),
            ),
            record(
                "classfeatures",
                "Item",
                feature(
                    "fielddiscovery01",
                    "Field Discovery",
                    json!([]),
                    json!([
                        {"key":"GrantItem","uuid":"{actor|flags.system.alchemist.fieldDiscovery}"}
                    ]),
                ),
            ),
            record(
                "classfeatures",
                "Item",
                feature(
                    "classmastery0010",
                    "Alchemical Mastery",
                    json!([]),
                    json!([]),
                ),
            ),
            variant,
        ],
        false,
    );
    let (expected_entry_count, entry_keys_sha256) =
        reference_inventory_identity(std::iter::empty()).unwrap();
    fixture.context.reference_preparation = Some(ReferencePreparation {
        source_package: Some("pf2e".into()),
        pack_systems: Default::default(),
        recipe: "test/v1".into(),
        input_hash: hash(b"imported class features"),
        coverage: atlas_search::ReferenceCoverage::Complete,
        expected_entry_count,
        entry_keys_sha256,
    });
    open_input_fixture(fixture).unwrap()
}

fn sheet(
    retrieval: &AtlasRetrievalService,
    specials: &[&str],
    feats: Value,
    manual: Option<(&str, &str)>,
) -> CharacterSheetView {
    let json = json!({"success":true,"build":{
        "name":"Alchemist test","class":"Alchemist","level":20,
        "feats":feats,"specials":specials,"spellCasters":[]
    }})
    .to_string();
    let mut reference = crate::pathbuilder::preview(&json).unwrap().reference;
    for ability in &mut reference.abilities {
        ability.automatic = match (ability.kind, ability.label.as_str()) {
            (PcAbilityKind::Feat, "Alchemical Mastery") => {
                Some("classfeatures:classmastery0010".parse().unwrap())
            }
            _ => None,
        };
        if let Some((label, record)) = manual
            && ability.label == label
        {
            ability.manual = Some(record.parse().unwrap());
        }
    }
    let parsed = read_sheet(&json).unwrap();
    super::super::super::prepare_import(&parsed, &json, Some(&reference), Some(retrieval)).unwrap()
}

fn groups(sheet: &CharacterSheetView, section: SheetSectionKind) -> &[SheetGroupView] {
    &sheet
        .sections
        .iter()
        .find(|entry| entry.kind == section)
        .unwrap()
        .groups
}

fn rows<'a>(
    sheet: &'a CharacterSheetView,
    section: SheetSectionKind,
    label: &str,
) -> &'a [SheetRowView] {
    groups(sheet, section)
        .iter()
        .find(|group| group.label == label)
        .map_or(&[], |group| group.rows.as_slice())
}

fn destination(row: &SheetRowView) -> Option<&str> {
    row.navigation
        .as_ref()
        .map(|navigation| navigation.record_key.as_str())
}

#[test]
fn prepares_only_imported_features_with_checked_class_and_choice_grants() {
    let (retrieval, _artifact) = corpus(true, None);
    let sheet = sheet(
        &retrieval,
        &[
            "Bomber",
            "Advanced Alchemy",
            "Quick Alchemy",
            "Field Discovery",
            "Missing level",
            "Conditional grant",
            "Altered feature",
        ],
        json!([]),
        None,
    );
    let profile = rows(&sheet, SheetSectionKind::Profile, "Character details");
    let [_, field] = profile
        .windows(2)
        .find(|pair| pair[0].label == "Class")
        .unwrap()
    else {
        unreachable!()
    };
    assert_eq!(field.label, "Research field");
    assert_eq!(field.summary_value.as_deref(), Some("Bomber"));
    let level_one = rows(&sheet, SheetSectionKind::Progression, "Level 1");
    assert_eq!(level_one.len(), 1);
    assert_eq!(
        destination(&level_one[0]),
        Some("classfeatures:advancedalche001")
    );
    let action = &rows(&sheet, SheetSectionKind::Actions, "Actions")[0];
    assert_eq!(destination(action), Some("actionspf2e:quickalcheact001"));
    assert_eq!(action.action_cost.as_ref().unwrap().label, "1 action");
    let discovery = &rows(&sheet, SheetSectionKind::Progression, "Level 5")[0];
    assert_eq!(
        destination(discovery),
        Some("classfeatures:discoverybomber1")
    );
    let fallback = rows(
        &sheet,
        SheetSectionKind::Progression,
        "Other imported features",
    );
    assert_eq!(
        fallback
            .iter()
            .map(|row| row.label.as_str())
            .collect::<Vec<_>>(),
        ["Missing level", "Conditional grant", "Altered feature"],
    );
    assert!(rows(&sheet, SheetSectionKind::Progression, "Level 17").is_empty());
}

#[test]
fn discovery_uses_the_generic_rule_when_the_field_binding_is_unverified() {
    for (is_feat, predicate) in [(false, None), (true, Some("unknown:condition"))] {
        let (retrieval, _artifact) = corpus(is_feat, predicate);
        let sheet = sheet(&retrieval, &["Bomber", "Field Discovery"], json!([]), None);
        let discovery = &rows(&sheet, SheetSectionKind::Progression, "Level 5")[0];
        assert_eq!(
            destination(discovery),
            Some("classfeatures:fielddiscovery01")
        );
    }
    let (retrieval, _artifact) = corpus(true, None);
    for specials in [
        &["Field Discovery"][..],
        &["Bomber", "Toxicologist", "Field Discovery"][..],
    ] {
        let sheet = sheet(&retrieval, specials, json!([]), None);
        let discovery = &rows(&sheet, SheetSectionKind::Progression, "Level 5")[0];
        assert_eq!(
            destination(discovery),
            Some("classfeatures:fielddiscovery01")
        );
    }
}

#[test]
fn a_disagreeing_manual_link_keeps_the_imported_row_unplaced() {
    let (retrieval, _artifact) = corpus(true, None);
    let sheet = sheet(
        &retrieval,
        &["Bomber", "Field Discovery"],
        json!([]),
        Some(("Field Discovery", "classfeatures:classmastery0010")),
    );
    assert!(rows(&sheet, SheetSectionKind::Progression, "Level 5").is_empty());
    let unplaced = &rows(
        &sheet,
        SheetSectionKind::Progression,
        "Other imported features",
    )[0];
    assert_eq!(unplaced.label, "Field Discovery");
    assert_eq!(
        unplaced.record_key.as_ref().unwrap().to_string(),
        "classfeatures:classmastery0010"
    );
}

#[test]
fn preserves_repeated_occurrences_when_an_awarded_feat_already_exists() {
    let (retrieval, _artifact) = corpus(true, None);
    let feats = json!([["Alchemical Mastery", null, "Awarded Feat", 17]]);
    let repeated = sheet(
        &retrieval,
        &["Alchemical Mastery", "Alchemical Mastery"],
        feats.clone(),
        None,
    );
    let rows_at_level = rows(&repeated, SheetSectionKind::Progression, "Level 17");
    assert_eq!(
        rows_at_level
            .iter()
            .filter_map(|row| row.occurrence_id.as_deref())
            .collect::<Vec<_>>(),
        ["feat-0", "special-0", "special-1"],
    );
    let unique = sheet(&retrieval, &["Alchemical Mastery"], feats, None);
    assert_eq!(
        rows(&unique, SheetSectionKind::Progression, "Level 17").len(),
        1
    );
}

#[test]
fn unverified_dual_class_keeps_its_features_unplaced() {
    let (retrieval, _artifact) = corpus(true, None);
    let json = json!({"success":true,"build":{
        "name":"Dual class test","class":"Alchemist","dualClass":"Fighter","level":20,
        "feats":[],"specials":["Alchemical Mastery"],"spellCasters":[]
    }})
    .to_string();
    let parsed = read_sheet(&json).unwrap();
    let sheet =
        super::super::super::prepare_import(&parsed, &json, None, Some(&retrieval)).unwrap();
    let fallback = rows(
        &sheet,
        SheetSectionKind::Progression,
        "Other imported features",
    );
    assert_eq!(fallback[0].label, "Alchemical Mastery");
    assert!(rows(&sheet, SheetSectionKind::Progression, "Level 17").is_empty());
}
