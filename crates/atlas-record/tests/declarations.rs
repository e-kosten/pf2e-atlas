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
use skills::STANDARD_SKILLS;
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
    assert!(compile("feats-srd", &clause.replace("Hunting", "Any")).is_err());
}
