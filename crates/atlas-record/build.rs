//! Compile the contributor-maintained progression catalogs.

mod declarations;
#[path = "src/progression/skills.rs"]
mod skills;
#[path = "src/progression/outcomes/catalog/types.rs"]
mod types;
#[path = "src/progression/outcomes/catalog/validation.rs"]
mod validation;
use skills::{STANDARD_SKILLS, is_named_lore};
#[path = "src/progression/mappings.rs"]
mod mappings;
#[path = "src/progression/title.rs"]
mod title;

use mappings::PrerequisiteMappings;
use std::{error::Error, fs, path::PathBuf};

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
        "src/progression/outcomes/evidence/lore.rs",
        "src/progression/outcomes/evidence/admission.rs",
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
    let catalog = PrerequisiteMappings {
        mappings: toml_edit::de::from_str(&fs::read_to_string(SOURCE)?)?,
        records: catalogs.records,
    };
    declarations::validate(&catalog)?;
    fs::write(
        out.join("prerequisite_mappings.json"),
        serde_json::to_vec(&catalog)?,
    )?;
    Ok(())
}

fn bundle_companions() -> Result<(), Box<dyn Error>> {
    let input = fs::read_to_string(COMPANIONS)?;
    let catalog: serde_json::Value = toml_edit::de::from_str(&input)?;
    let output = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?)
        .join("companion_acquisition.json");
    fs::write(output, serde_json::to_vec(&catalog)?)?;
    Ok(())
}
