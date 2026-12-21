//! Compare raw fields to the actual published prerequisite expressions.
//! Only the production pipeline decides which names and references resolve.
use super::{Fixture, build_artifact};
use crate::{BuildArtifactOptions, CapturedBuildInputs};
use atlas_domain::{RecordKey, normalize_record_name};
use atlas_record::progression::{
    CastingRequirement, EntryCondition as Expr, PrerequisiteClause, PrerequisiteEvidence as Proof,
    prerequisite_mappings,
};
use atlas_record::progression::{EntryConditionExt, EntryTest};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::PathBuf};

fn check_claims(key: &RecordKey, fields: &[(&str, &PrerequisiteClause)]) -> Result<usize, String> {
    let catalog = prerequisite_mappings().unwrap();
    let mut aliases = 0;
    for claim in &catalog.records[key] {
        let mut matches = fields.iter().filter(|(text, _)| *text == claim.clause);
        let Some((text, field)) = matches.next() else {
            return Err(format!("{key} missing clause {:?}", claim.clause));
        };
        let path = &field.locator.field;
        if matches.next().is_some() {
            return Err(format!("{key} duplicate clause at {path}"));
        }
        let mut typed = false;
        let mut uses = Vec::new();
        field.visit_nodes(0, |node, _, _, _| {
            if !matches!(
                node,
                Expr::Test(EntryTest::Unresolved { .. }) | Expr::All(_) | Expr::Any(_)
            ) {
                typed = true;
            }
            let Some((target, Some(range))) = node.linked_record() else {
                return;
            };
            let qualified = match node {
                Expr::Test(EntryTest::Record {
                    evidence: Proof::QualifiedIdentity,
                    ..
                }) => target.pack().as_str() == "feats-srd",
                Expr::Test(EntryTest::Record {
                    evidence: Proof::QualifiedTitle,
                    ..
                }) => target.pack().as_str() == "classfeatures",
                Expr::Test(EntryTest::Casting {
                    requirement: CastingRequirement::NamedSpell { .. },
                    ..
                }) => target.pack().as_str() == "spells-srd",
                _ => false,
            };
            if qualified && let Some(span) = text.get(range.start..range.end) {
                uses.push((normalize_record_name(&span.replace('’', "'")), target));
            }
        });
        if !typed {
            return Err(format!("{key} {path} fell back to text"));
        }
        for (phrase, alias) in &claim.aliases {
            let count = uses
                .iter()
                .filter(|(name, target)| name == phrase && *target == &alias.target)
                .count();
            if count != 1 {
                return Err(format!(
                    "{key} {path} {phrase:?} → {} has {count} uses",
                    alias.target
                ));
            }
            aliases += 1;
        }
    }
    Ok(aliases)
}

#[test]
#[ignore = "requires ATLAS_AUDIT_SOURCE and ATLAS_AUDIT_INDEX from the same private build"]
fn audit_prerequisite_declarations() {
    let path = |name| PathBuf::from(std::env::var_os(name).expect(name));
    let index = path("ATLAS_AUDIT_INDEX");
    let reader = atlas_index::test_support::open_reader(&index).unwrap();
    let ctx = reader.context();
    let options = BuildArtifactOptions {
        source_root: path("ATLAS_AUDIT_SOURCE"),
        output_path: index,
        manifest_path: None,
        locale: ctx.indexing_locale.clone(),
        search_profiles: vec![],
        reuse_passage_layouts: true,
        embedding_batch_size: 16,
    };
    let inputs = CapturedBuildInputs::capture(options).unwrap();
    assert_eq!(ctx.source_fingerprint, inputs.fingerprint().value);
    assert_eq!(ctx.source_file_count, inputs.fingerprint().file_count);
    assert_eq!(ctx.progression_recipe, atlas_index::PROGRESSION_RECIPE);
    let preparation = ctx.reference_preparation.as_ref().unwrap();
    assert_eq!(
        preparation.coverage,
        atlas_index::ReferenceCoverage::Complete
    );
    assert_eq!(preparation.recipe, crate::REFERENCE_PREPARATION_RECIPE);
    assert_eq!(
        preparation.input_hash,
        inputs.reference_inputs_identity(),
        "refresh the private workspace with the current declarations"
    );

    // Independent denominator. Keep the field sequence before looking up claims.
    let source = inputs.source();
    source.require_complete_packs().unwrap();
    let mut owners = BTreeMap::new();
    let mut excluded = BTreeMap::new();
    for pack in &source.manifest().manifest.packs {
        if pack.document_type != "Item" {
            continue;
        }
        for file in source.paths(&source.pack(&pack.path).0) {
            if file.extension().is_none_or(|e| e != "json")
                || file.file_name().is_some_and(|n| n == "_folders.json")
            {
                continue;
            }
            let raw: Value = serde_json::from_slice(&source.read(&file).unwrap()).unwrap();
            let id = raw["_id"]
                .as_str()
                .unwrap_or_else(|| panic!("missing ID in {}", file.display()));
            let key = RecordKey::parse(&format!("{}:{id}", pack.name)).unwrap();
            let mut count = raw
                .pointer("/system/prerequisites/value")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            if count > 0 && raw["type"] != "feat" {
                *excluded
                    .entry(raw["type"].as_str().unwrap().to_owned())
                    .or_insert(0) += count;
                count = 0;
            }
            assert!(
                owners.insert(key, count).is_none(),
                "duplicate owner in {}",
                file.display()
            );
        }
    }
    let keys = owners.keys().cloned().collect::<Vec<_>>();
    let prepared = reader.read_progressions(&keys).unwrap();
    for (key, count) in &owners {
        let rows = prepared
            .get(key)
            .map(|p| p.requirements.as_slice())
            .unwrap_or_default();
        assert_eq!(rows.len(), *count, "{key}");
        for (i, row) in rows.iter().enumerate() {
            assert_eq!(row.locator.record, *key);
            assert!(row.locator.owners.is_empty(), "{key}");
            assert_eq!(
                row.locator.field,
                format!("/system/prerequisites/value/{i}/value"),
                "{key}"
            );
        }
    }
    let claims = &prerequisite_mappings().unwrap().records;
    let mut aliases = 0;
    for key in claims.keys() {
        let owner = reader
            .read_source_record(key)
            .unwrap()
            .unwrap_or_else(|| panic!("missing owner {key}"));
        let fields = prepared
            .get(key)
            .unwrap_or_else(|| panic!("missing fields for {key}"))
            .requirements
            .iter()
            .map(|row| {
                (
                    owner.authored_content_at(&row.locator).value().unwrap(),
                    row,
                )
            })
            .collect::<Vec<_>>();
        aliases += check_claims(key, &fields).unwrap();
    }
    assert_eq!(
        excluded,
        BTreeMap::from([("campaignFeature".to_owned(), 10)])
    );
    assert_eq!(
        (
            owners.values().filter(|&&count| count > 0).count(),
            owners.values().sum::<usize>(),
            claims.values().map(Vec::len).sum::<usize>(),
            aliases
        ),
        (4075, 4838, 73, 37),
        "review the source and declaration changes"
    );
}

#[test]
fn a_new_namesake_in_another_pack_is_visible_in_the_prepared_audit() {
    let fixture = Fixture::new();
    let options = fixture.options();
    let owner = RecordKey::parse("feats-srd:wteuGNhOXLvBudRQ").unwrap();
    let clause = "animal companion, Pet, or Bonded Animal";
    let packs = ["feats-srd", "backgrounds"].map(|name| {
        fs::create_dir_all(fixture.0.join("packs").join(name)).unwrap();
        json!({"name":name,"label":name,"type":"Item","path":format!("packs/{name}")})
    });
    fs::write(fixture.0.join("module.json"),json!({"id":"pf2e","version":atlas_foundry_model::generated::REFERENCE_SOURCE_VERSION,"packs":packs}).to_string()).unwrap();
    let add = |pack: &str, id: &str, name: &str, kind: &str, system: Value| {
        fs::write(
            fixture.0.join(format!("packs/{pack}/{id}.json")),
            json!({"_id":id,"name":name,"type":kind,"system":system}).to_string(),
        )
        .unwrap();
    };
    add(
        "feats-srd",
        owner.id().as_str(),
        "Ferocious Beasts",
        "feat",
        json!({"prerequisites":{"value":[{"value":clause}]}}),
    );
    add("feats-srd", "6yPrvbSDaa8glLjn", "Pet", "feat", json!({}));
    add(
        "feats-srd",
        "pLjvgeqwHrYdg411",
        "Bonded Animal",
        "feat",
        json!({}),
    );
    let check = || {
        build_artifact(fixture.options()).unwrap();
        let reader = atlas_index::test_support::open_reader(&options.output_path).unwrap();
        let result = reader.read_progression(&owner).unwrap().unwrap();
        check_claims(&owner, &[(clause, &result.requirements[0])])
    };
    check().unwrap();
    add(
        "backgrounds",
        "cccccccccccccccc",
        "Pet",
        "background",
        json!({}),
    );
    assert!(check().unwrap_err().contains("fell back"));
}

#[test]
fn an_alias_match_in_another_field_cannot_hide_fallback() {
    use atlas_record::progression::TextRange;
    use atlas_record::source_content::SourceContentLocator;
    let key = RecordKey::parse("feats-srd:IMPP5pa8AmvCby4W").unwrap();
    let row = |i, expression| PrerequisiteClause {
        locator: SourceContentLocator {
            record: key.clone(),
            owners: vec![],
            field: format!("/system/prerequisites/value/{i}/value"),
        },
        expression,
    };
    let good = row(
        1,
        Expr::Test(EntryTest::Record {
            record_key: RecordKey::parse("feats-srd:EpBG4CFMNSZQx7vI").unwrap(),
            evidence: Proof::QualifiedIdentity,
            label: "Counterspell".into(),
            text_range: Some(TextRange { start: 0, end: 12 }),
        }),
    );
    assert_eq!(check_claims(&key, &[("Counterspell", &good)]), Ok(1));
    let mut bad = good.clone();
    if let Expr::Test(EntryTest::Record {
        ref mut evidence, ..
    }) = bad.expression
    {
        *evidence = Proof::ExactTitle;
    }
    assert!(check_claims(&key, &[("Counterspell", &bad), ("Counterspell.", &good)]).is_err());
    let missing = row(
        0,
        Expr::Test(EntryTest::Unresolved {
            text: "Counterspell".into(),
        }),
    );
    assert!(check_claims(&key, &[("Counterspell", &missing)]).is_err());
}
