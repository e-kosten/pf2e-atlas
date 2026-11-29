//! Compile the contributor-maintained prerequisite mappings into the embedded catalog.

#[path = "src/progression/title.rs"]
mod title;

use atlas_domain::RecordKey;
use std::{collections::BTreeMap, error::Error, fs, io, path::PathBuf};

const COMPANIONS: &str = "src/progression/companions.toml";
const SOURCE: &str = "src/progression/mappings.toml";

fn main() {
    println!("cargo:rerun-if-changed={SOURCE}");
    println!("cargo:rerun-if-changed={COMPANIONS}");
    println!("cargo:rerun-if-changed=src/progression/title.rs");
    if let Err(error) = bundle_mappings() {
        eprintln!("{SOURCE}: {error}");
        std::process::exit(1);
    }
    if let Err(error) = bundle_companions() {
        eprintln!("{COMPANIONS}: {error}");
        std::process::exit(1);
    }
}

fn bundle_companions() -> Result<(), Box<dyn Error>> {
    let input = fs::read_to_string(COMPANIONS)?;
    let catalog: serde_json::Value = toml_edit::de::from_str(&input)?;
    let output = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?)
        .join("companion_acquisition.json");
    fs::write(output, serde_json::to_vec(&catalog)?)?;
    Ok(())
}

fn bundle_mappings() -> Result<(), Box<dyn Error>> {
    let input = fs::read_to_string(SOURCE)?;
    let mappings: BTreeMap<String, RecordKey> = toml_edit::de::from_str(&input)?;
    for phrase in mappings.keys() {
        if phrase.is_empty() || phrase.ends_with('.') || title::normalize_title(phrase) != *phrase {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("prerequisite mapping phrase must be normalized: {phrase:?}"),
            )
            .into());
        }
    }
    let output = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?)
        .join("prerequisite_mappings.json");
    fs::write(output, serde_json::to_vec(&mappings)?)?;
    Ok(())
}
