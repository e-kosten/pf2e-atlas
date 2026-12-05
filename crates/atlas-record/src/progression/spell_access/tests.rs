use super::*;
use crate::{
    source_content::{ContentAudience, ContentVisibilityRule},
    source_record::prepare_record_content,
};
use atlas_foundry_model::{SourceContext, admit_document_source};
use std::path::{Path, PathBuf};

fn read_pinned_records(
    directory: &Path,
    pack: &str,
    family: &str,
    records: &mut Vec<(SourceBackedRecord, String)>,
) {
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            read_pinned_records(&path, pack, family, records);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "json")
            && path.file_name().is_some_and(|name| name != "_folders.json")
        {
            let body = std::fs::read(&path).unwrap();
            let admission = admit_document_source(
                family,
                SourceContext::new(pack, path.to_string_lossy(), "$"),
                &body,
            )
            .unwrap();
            if let Some(model) = admission.model
                && let Ok(record) = SourceBackedRecord::new(pack, model)
            {
                records.push((record, format!("{:x}", Sha256::digest(body))));
            }
        }
    }
}

#[test]
#[ignore = "requires ATLAS_PF2E_SOURCE pointing at the pinned PF2e export"]
fn pinned_spell_access_routes_and_base_schedules() {
    let packs = PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let mut records = Vec::new();
    for (directory, pack, family) in [
        ("classes", "classes", "Item"),
        ("class-features", "classfeatures", "Item"),
        ("feats", "feats-srd", "Item"),
        ("spells", "spells-srd", "Item"),
        ("deities", "deities", "Item"),
        ("journals", "journals", "JournalEntry"),
    ] {
        read_pinned_records(&packs.join(directory), pack, family, &mut records);
    }
    let catalog = catalog().unwrap();
    let reviewed = catalog
        .mind
        .iter()
        .map(|mind| &mind.key)
        .chain(catalog.rule.iter().map(|rule| &rule.key))
        .collect::<BTreeSet<_>>();
    let mut resolver = SourceReferenceIndex::default();
    for (record, _) in &records {
        resolver.insert_source(record.key(), record.source());
    }
    let mut preparation = SpellAccessPreparation::default();
    for (record, hash) in &records {
        let content = if reviewed.contains(record.key()) {
            prepare_record_content(
                record,
                ContentAudience {
                    include_gm: false,
                    include_owner: false,
                    implicit_check_dc: ContentVisibilityRule::None,
                },
                None,
                Some(&resolver),
            )
        } else {
            Vec::new()
        };
        preparation
            .observe(record, hash, &content, &resolver)
            .unwrap();
    }
    let routes = preparation.routes(true).unwrap();
    let has_spell = |provider: &str, spell: &str| {
        routes.iter().any(|route| {
            route.provider.to_string() == provider
                && matches!(&route.mechanism, SpellAccessMechanism::Spell { spell: target, .. }
                    if target.to_string() == spell)
        })
    };
    let imaginary_weapon = "spells-srd:sUr5KCpeE6AXfvPp";
    let astral_rain = "spells-srd:nUSi2B7RhIKjaiXQ";
    assert!(has_spell("feats-srd:HkbP5zbN2meRiP7w", imaginary_weapon));
    assert!(!has_spell("feats-srd:KgD26HpSrKyciB8f", astral_rain));
    assert!(has_spell(
        "deities:BNycwu3I21dTh4D9",
        "spells-srd:sxQZ6yqTn0czJxVd"
    ));

    let base_schedules = routes
        .iter()
        .filter_map(|route| match &route.mechanism {
            SpellAccessMechanism::Casting {
                class: Some(class),
                schedule: Some(schedule),
                ..
            } => Some((class.to_string(), schedule)),
            _ => None,
        })
        .collect::<BTreeMap<_, _>>();
    assert_eq!(base_schedules.len(), 12);
    assert!(
        base_schedules
            .values()
            .all(|schedule| schedule.rows.len() == 20)
    );
    assert_eq!(
        base_schedules["classes:HQBA9Yx2s8ycvz3C"].rows[19]
            .cells
            .len(),
        10
    );
    assert_eq!(
        base_schedules["classes:YtOm245r8GFSFYeD"].rows[19]
            .cells
            .len(),
        10
    );
    let psychic = base_schedules["classes:Inq4gH3P5PYjSQbD"];
    assert_eq!(psychic.rows[19].cells[10].slots, Some(1));
    assert!(
        psychic
            .witnesses
            .iter()
            .any(|witness| witness.label == "Mind Over Matter")
    );
    let animist = base_schedules["classes:9KiqZVG9r5g8mC4V"];
    assert_eq!(animist.rows[19].cells[10].slots, Some(0));
    assert_eq!(animist.rows[19].cells[10].apparition, Some(1));
    assert!(!base_schedules.contains_key("classes:8zn3cD6GSmoo1LW4"));
}
