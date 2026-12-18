//! The only authoring boundary for record-specific progression declarations.
use super::{STANDARD_SKILLS, types as grants};
use atlas_domain::RecordKey;
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    error::Error,
    fs,
    path::{Path, PathBuf},
};

#[path = "src/progression/outcomes/evidence/types.rs"]
mod types;
use types::{Review, Rule};
#[path = "src/progression/outcomes/evidence/validation.rs"]
mod validation;

#[derive(Default)]
pub struct Catalogs {
    pub grants: grants::Catalog,
    pub evidence: types::Catalog,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Declaration {
    owner: RecordKey,
    grant: Option<grants::Review>,
    evidence: Option<Review>,
    training: Option<types::Training>,
}

fn children(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_name().as_encoded_bytes().starts_with(b".") {
            paths.push(entry.path());
        }
    }
    paths.sort();
    Ok(paths)
}

pub fn load(root: &Path) -> Result<Catalogs, Box<dyn Error>> {
    let mut result = Catalogs::default();
    let mut titles = BTreeSet::new();
    for pack in children(root)? {
        for path in children(&pack)? {
            let Declaration {
                owner,
                grant,
                evidence,
                training,
            } = toml_edit::de::from_str(&fs::read_to_string(&path)?)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            if path
                != root
                    .join(owner.pack().as_str())
                    .join(format!("{}.toml", owner.id()))
            {
                return Err(format!("{}: expected path for {owner}", path.display()).into());
            }
            let has_evidence = evidence.is_some() || training.is_some();
            if !has_evidence && grant.is_none() {
                return Err(format!("empty declaration for {owner}").into());
            }
            if let Some(grant) = grant {
                if has_evidence || !grant.valid() {
                    return Err(format!("invalid or overlapping reviewed grant for {owner}").into());
                }
                result.grants.insert(owner.clone(), grant);
            }
            if let Some(review) = &evidence {
                if let Rule::LoreIncreases { title, .. } = &review.rule
                    && !titles.insert(title.clone())
                {
                    return Err(format!("ambiguous grant reference: {title}").into());
                }
                if !review.valid(&owner) {
                    return Err(format!("invalid progression evidence for {owner}").into());
                }
            }
            if let Some(awards) = &training
                && (!matches!(
                    owner.pack().as_str(),
                    "feats-srd" | "classfeatures" | "heritages" | "boons-and-curses"
                ) || !awards.valid())
            {
                return Err(format!("invalid training evidence for {owner}").into());
            }
            if has_evidence {
                result.evidence.insert(
                    owner,
                    types::Entry {
                        review: evidence,
                        training,
                    },
                );
            }
        }
    }
    Ok(result)
}
