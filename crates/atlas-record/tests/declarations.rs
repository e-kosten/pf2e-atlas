//! Exercise the build compiler on isolated, intentionally invalid declarations.
#[path = "../declarations.rs"]
mod declarations;
#[path = "../src/progression/mappings.rs"]
mod mappings;
#[path = "../src/progression/skills.rs"]
mod skills;
#[path = "../src/progression/title.rs"]
mod title;
#[path = "../src/progression/outcomes/catalog/types.rs"]
mod types;
#[path = "../src/progression/outcomes/catalog/validation.rs"]
mod validation;
use mappings::PrerequisiteMappings;
use skills::{STANDARD_SKILLS, is_named_lore};
use std::{error::Error, fs};

fn compile(pack: &str, section: &str) -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let folder = dir.path().join(pack);
    fs::create_dir(&folder)?;
    fs::write(
        folder.join("7UDWeLq8OAL04gHR.toml"),
        format!("owner = \"{pack}:7UDWeLq8OAL04gHR\"\n{section}"),
    )?;
    let catalogs = declarations::load(dir.path())?;
    declarations::validate(&PrerequisiteMappings {
        mappings: toml_edit::de::from_str(include_str!("../src/progression/mappings.toml"))?,
        records: catalogs.records,
    })
}

#[test]
fn reviewed_grants_require_supported_sources() {
    let grant = include_str!("../src/progression/records/feats-srd/7UDWeLq8OAL04gHR.toml");
    let section = &grant[grant.find("[grant]").unwrap()..];
    compile("feats-srd", section).unwrap();
    assert!(
        compile("spells-srd", section)
            .unwrap_err()
            .to_string()
            .contains("reviewed grant")
    );
}

#[test]
fn binding_checks_the_same_fragment_as_the_parser() {
    let clause = r#"
[[prerequisite]]
clause = "Connections."
aliases.connections = { target = "feats-srd:iCv8KTZ5PcF4GqeV", title = "Leverage Connections" }
require = { kind = "alias", phrase = "Connections", at_start = true }
"#;
    compile("feats-srd", clause).unwrap();
    let beyond_end = clause
        .replace("Connections.", "Connections .")
        .replace("phrase = \"Connections\"", "phrase = \"Connections \"");
    assert!(
        compile("feats-srd", &beyond_end)
            .unwrap_err()
            .to_string()
            .contains("operand")
    );
    let global = r#"
[[prerequisite]]
clause = "Shield Block."
require = { kind = "skill", skill = "Acrobatics", minimum = "trained" }
"#;
    assert!(
        compile("feats-srd", global)
            .unwrap_err()
            .to_string()
            .contains("prerequisite")
    );
}

#[test]
fn declared_lore_must_be_a_specific_subject() {
    let clause = r#"
[[prerequisite]]
clause = "trained in Hunting Lore"
require = { kind = "skill", skill = "Hunting Lore", minimum = "trained" }
"#;
    compile("feats-srd", clause).unwrap();
    compile("feats-srd", &clause.replace("Hunting", "Plane of Air")).unwrap();
    for qualifier in ["Any", " ", "Any ", " Hunting", "Hunting "] {
        assert!(
            compile("feats-srd", &clause.replace("Hunting", qualifier)).is_err(),
            "{qualifier:?}"
        );
    }
}

#[test]
fn grants_and_requirements_accept_the_same_named_lore() {
    let award = include_str!("../src/progression/records/classfeatures/ZvsiPWL9mVZk5Tz1.toml");
    let section = &award[award.find("[training]").unwrap()..];
    compile("classfeatures", &section.replace("Warfare", "Plane of Air")).unwrap();
    for invalid in ["Any", " ", " Warfare", "Warfare ", "one of these"] {
        assert!(compile("classfeatures", &section.replace("Warfare", invalid)).is_err());
    }
}

#[test]
fn partial_aliases_need_an_explicit_operand() {
    let bare = r#"
[[prerequisite]]
clause = "Connections"
aliases.connections = { target = "feats-srd:iCv8KTZ5PcF4GqeV", title = "Leverage Connections" }
"#;
    compile("feats-srd", bare).unwrap();
    assert!(
        compile(
            "feats-srd",
            &bare.replacen("Connections\"", "Connections or Pet\"", 1)
        )
        .is_err()
    );
    let spell = bare.replace("feats-srd:iCv8KTZ5PcF4GqeV", "spells-srd:iCv8KTZ5PcF4GqeV");
    assert!(compile("feats-srd", &spell).is_err());
    compile(
        "feats-srd",
        &spell.replacen("Connections\"", "ability to cast Connections\"", 1),
    )
    .unwrap();
}

// Exercise the same compiler and canonical products as the build. Hold the
// other declarations in place so that a change cannot hide behind a count.
#[test]
fn compiled_reference_inputs_track_independent_declaration_changes() {
    let root = tempfile::tempdir().unwrap();
    let pack = root.path().join("feats-srd");
    fs::create_dir(&pack).unwrap();
    let cases = [
        ("0YjetnLVIUz9zQt5", "8b2f2c20", "ab2f2c20", 1),
        (
            "BocFD2KV0qgUC76x",
            "reason = \"",
            "reason = \"Reviewed. ",
            1,
        ),
        (
            "7UDWeLq8OAL04gHR",
            "reason = \"",
            "reason = \"Reviewed. ",
            2,
        ),
        (
            "IMPP5pa8AmvCby4W",
            "Counterspell (Prepared)",
            "Counterspell (Revised)",
            0,
        ),
        (
            "uD8J9wAE3KB2w0Cf",
            "minimum = \"trained\"",
            "minimum = \"expert\"",
            0,
        ),
    ];
    let path = |id: &str| pack.join(format!("{id}.toml"));
    let source = |id: &str| {
        fs::read_to_string(format!("src/progression/records/feats-srd/{id}.toml")).unwrap()
    };
    let products = || {
        let catalogs = declarations::load(root.path()).unwrap();
        let mappings = PrerequisiteMappings {
            mappings: Default::default(),
            records: catalogs.records,
        };
        declarations::validate(&mappings).unwrap();
        [
            serde_json::to_string(&mappings).unwrap(),
            serde_json::to_string(&catalogs.evidence).unwrap(),
            serde_json::to_string(&catalogs.grants).unwrap(),
        ]
    };
    for (id, ..) in cases {
        fs::write(path(id), source(id)).unwrap();
    }
    let baseline = products();
    for (id, from, to, changed) in cases {
        let original = source(id);
        fs::write(path(id), original.replacen(from, to, 1)).unwrap();
        let edited = products();
        for (i, value) in baseline.iter().enumerate() {
            assert_eq!(edited[i] != *value, i == changed, "{id}, product {i}");
        }
        // Pactbinder also grants training. Remove only its prerequisite.
        if let Some((_, training)) = original.split_once("[training]")
            && original.contains("[[prerequisite]]")
        {
            fs::write(
                path(id),
                format!("owner = \"feats-srd:{id}\"\n[training]{training}"),
            )
            .unwrap();
        } else {
            fs::remove_file(path(id)).unwrap();
        }
        let removed = products();
        for (i, value) in baseline.iter().enumerate() {
            assert_eq!(removed[i] != *value, i == changed, "{id}, product {i}");
        }
        fs::write(path(id), format!("# comment\n{original}")).unwrap();
    }
    assert_eq!(products(), baseline);
    for (id, ..) in cases {
        fs::remove_file(path(id)).unwrap();
    }
    for (id, ..) in cases.into_iter().rev() {
        fs::write(path(id), source(id)).unwrap();
    }
    assert_eq!(products(), baseline);
}

#[test]
fn reference_inputs_include_each_compiled_product_in_fingerprint_order() {
    use atlas_record::progression::REFERENCE_INPUTS;
    assert_eq!(
        REFERENCE_INPUTS,
        [
            include_str!(concat!(env!("OUT_DIR"), "/companion_acquisition.json")),
            include_str!(concat!(env!("OUT_DIR"), "/prerequisite_mappings.json")),
            include_str!(concat!(env!("OUT_DIR"), "/grant_evidence.json")),
            include_str!(concat!(env!("OUT_DIR"), "/grants.json")),
            include_str!("../src/progression/decisions.json"),
            include_str!("../src/progression/feat_slots.json"),
            include_str!("../src/progression/spell_advancement/sources.json"),
            include_str!("../src/progression/spell_advancement/domains.json"),
        ]
    );
}

#[test]
fn only_original_pool_providers_can_be_declared() {
    let pool = include_str!("../src/progression/records/feats-srd/D3SuA5MaKucO1flE.toml");
    let entry = &pool[pool.find("[selection]").unwrap()..];
    compile("feats-srd", entry).unwrap();
    assert!(compile("classfeatures", entry).is_err());
    assert!(
        compile(
            "classfeatures",
            &entry.replace("general_training", "improved_flexibility_second")
        )
        .is_err()
    );
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("feats-srd");
    fs::create_dir(&folder).unwrap();
    for id in ["D3SuA5MaKucO1flE", "7UDWeLq8OAL04gHR"] {
        fs::write(
            folder.join(format!("{id}.toml")),
            pool.replace("D3SuA5MaKucO1flE", id),
        )
        .unwrap();
    }
    assert!(
        declarations::load(dir.path())
            .err()
            .unwrap()
            .to_string()
            .contains("duplicate selection pool")
    );
}

#[test]
fn empty_restrictions_and_conflicting_schedule_authorities_are_invalid() {
    let entry = r#"
[capability]
kind = "sense"
sense = "darkvision"
clause = "When active, you gain darkvision."
condition = { restriction = { text = "When active." } }
"#;
    compile("feats-srd", entry).unwrap();
    assert!(compile("feats-srd", &entry.replace("When active.", " ")).is_err());
    let schedule = include_str!("../src/progression/records/feats-srd/BocFD2KV0qgUC76x.toml");
    let binding = r#"
[lore.inherit]
clause = "You gain Additional Lore for Hunting Lore."
via = "grant"
topics = ["Hunting Lore"]
"#;
    let entry = &schedule[schedule.find("[evidence]").unwrap()..];
    compile("feats-srd", entry).unwrap();
    compile("feats-srd", binding).unwrap();
    assert!(compile("feats-srd", &format!("{entry}{binding}")).is_err());
}
