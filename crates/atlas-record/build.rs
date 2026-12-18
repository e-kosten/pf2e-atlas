//! Compile the contributor-maintained progression catalogs.

mod declarations;
#[path = "src/progression/skills.rs"]
mod skills;
#[path = "src/progression/outcomes/catalog/types.rs"]
mod types;
#[path = "src/progression/outcomes/catalog/validation.rs"]
mod validation;
use skills::STANDARD_SKILLS;
#[path = "src/progression/mappings.rs"]
mod mappings;
#[path = "src/progression/title.rs"]
mod title;

use atlas_domain::RecordKey;
use mappings::{PrerequisiteMappings, ScopedPrerequisiteMapping};
use serde::Deserialize;
use std::{collections::BTreeMap, error::Error, fs, io, path::PathBuf};

const COMPANIONS: &str = "src/progression/companions.toml";
const SOURCE: &str = "src/progression/mappings.toml";

const RECORDS: &str = "src/progression/records";

fn main() -> Result<(), Box<dyn Error>> {
    // Watching the directory includes additions, removals and renames.
    for path in [
        RECORDS,
        SOURCE,
        COMPANIONS,
        "declarations.rs",
        "build.rs",
        "src/progression/outcomes/evidence/types.rs",
        "src/progression/outcomes/evidence/validation.rs",
        "src/progression/outcomes/catalog/types.rs",
        "src/progression/outcomes/catalog/validation.rs",
        "src/progression/mappings.rs",
        "src/progression/title.rs",
        "src/progression/skills.rs",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?);
    let catalogs = declarations::load(std::path::Path::new(RECORDS))?;
    fs::write(
        out.join("grants.json"),
        serde_json::to_vec(&catalogs.grants)?,
    )?;
    fs::write(
        out.join("grant_evidence.json"),
        serde_json::to_vec(&catalogs.evidence)?,
    )?;
    bundle_companions()?;
    bundle_mappings()
}

fn bundle_companions() -> Result<(), Box<dyn Error>> {
    let input = fs::read_to_string(COMPANIONS)?;
    let catalog: serde_json::Value = toml_edit::de::from_str(&input)?;
    let output = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?)
        .join("companion_acquisition.json");
    fs::write(output, serde_json::to_vec(&catalog)?)?;
    Ok(())
}

#[derive(Deserialize)]
struct MappingSource {
    #[serde(default)]
    scoped: BTreeMap<RecordKey, BTreeMap<String, ScopedPrerequisiteMapping>>,
    #[serde(flatten)]
    mappings: BTreeMap<String, RecordKey>,
}

fn bundle_mappings() -> Result<(), Box<dyn Error>> {
    let input = fs::read_to_string(SOURCE)?;
    let MappingSource { mappings, scoped } = toml_edit::de::from_str(&input)?;
    for phrase in mappings
        .keys()
        .chain(scoped.values().flat_map(BTreeMap::keys))
    {
        if phrase.is_empty() || phrase.ends_with('.') || title::normalize_title(phrase) != *phrase {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("prerequisite mapping phrase must be normalized: {phrase:?}"),
            )
            .into());
        }
    }
    for (owner, entries) in &scoped {
        for (phrase, entry) in entries {
            if owner.pack().as_str() != "feats-srd"
                || !matches!(
                    entry.target.pack().as_str(),
                    "feats-srd" | "classfeatures" | "spells-srd"
                )
                || owner == &entry.target
                || title::normalize_title(&entry.title).is_empty()
                || mappings.contains_key(phrase)
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("invalid scoped prerequisite mapping for {owner}: {phrase:?}"),
                )
                .into());
            }
        }
    }
    let output = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?)
        .join("prerequisite_mappings.json");
    fs::write(
        output,
        serde_json::to_vec(&PrerequisiteMappings { mappings, scoped })?,
    )?;
    Ok(())
}
