//! Compile the contributor-maintained prerequisite mappings into the embedded catalog.

#[path = "src/progression/mappings.rs"]
mod mappings;
#[path = "src/progression/title.rs"]
mod title;

use atlas_domain::RecordKey;
use mappings::{PrerequisiteMappings, ScopedPrerequisiteMapping};
use serde::Deserialize;
use std::{collections::BTreeMap, error::Error, fs, io, path::PathBuf};

const SPELL_ACCESS: &str = "src/progression/spell_access.toml";
const COMPANIONS: &str = "src/progression/companions.toml";
const SOURCE: &str = "src/progression/mappings.toml";

fn main() {
    println!("cargo:rerun-if-changed={SOURCE}");
    println!("cargo:rerun-if-changed={COMPANIONS}");
    println!("cargo:rerun-if-changed={SPELL_ACCESS}");
    println!("cargo:rerun-if-changed=src/progression/title.rs");
    println!("cargo:rerun-if-changed=src/progression/mappings.rs");
    if let Err(error) = bundle_mappings() {
        eprintln!("{SOURCE}: {error}");
        std::process::exit(1);
    }
    if let Err(error) = bundle_catalog(COMPANIONS, "companion_acquisition.json") {
        eprintln!("{COMPANIONS}: {error}");
        std::process::exit(1);
    }
    if let Err(error) = bundle_catalog(SPELL_ACCESS, "spell_access.json") {
        eprintln!("{SPELL_ACCESS}: {error}");
        std::process::exit(1);
    }
}

fn bundle_catalog(source: &str, output: &str) -> Result<(), Box<dyn Error>> {
    let input = fs::read_to_string(source)?;
    let catalog: serde_json::Value = toml_edit::de::from_str(&input)?;
    let output = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?).join(output);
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
