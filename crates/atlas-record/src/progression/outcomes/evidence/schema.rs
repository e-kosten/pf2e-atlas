//! Build-time checks. Source clauses and effect inputs are checked again
//! against admitted records during preparation and replay.
mod types;
mod validation;

use crate::STANDARD_SKILLS;
use types::{Catalog, Review, Rule};

pub fn parse(input: &str, root: &std::path::Path) -> Result<Catalog, Box<dyn std::error::Error>> {
    let reviews: std::collections::BTreeMap<atlas_domain::RecordKey, Review> =
        toml_edit::de::from_str(input)?;
    let mut catalog: Catalog = reviews
        .into_iter()
        .map(|(owner, review)| {
            (
                owner,
                types::Entry {
                    review: Some(review),
                    training: None,
                },
            )
        })
        .collect();
    training(&mut catalog, root)?;
    let mut titles = std::collections::BTreeSet::new();
    for (owner, entry) in &catalog {
        let Some(review) = &entry.review else {
            continue;
        };
        if let Rule::LoreIncreases { title, .. } = &review.rule
            && !titles.insert(title)
        {
            return Err(format!("ambiguous grant reference: {title}").into());
        }
        if !review.valid(owner) {
            return Err(format!("invalid progression evidence for {owner}").into());
        }
    }
    Ok(catalog)
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Owner {
    owner: atlas_domain::RecordKey,
    digest: String,
    review: Option<Review>,
    award: Vec<types::Award>,
}

fn training(
    catalog: &mut Catalog,
    root: &std::path::Path,
) -> Result<(), Box<dyn std::error::Error>> {
    use std::fs;
    for dir in fs::read_dir(root)? {
        let dir = dir?.path();
        if dir
            .file_name()
            .is_some_and(|name| name.as_encoded_bytes().starts_with(b"."))
        {
            continue;
        }
        for file in fs::read_dir(&dir)? {
            let path = file?.path();
            if path
                .file_name()
                .is_some_and(|name| name.as_encoded_bytes().starts_with(b"."))
            {
                continue;
            }
            let Owner {
                owner,
                digest,
                review,
                award,
            } = toml_edit::de::from_str(&fs::read_to_string(&path)?)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            let expected = owner.to_string().replace(':', "/") + ".toml";
            let training = types::Training { digest, award };
            if path != root.join(expected)
                || catalog.contains_key(&owner)
                || !matches!(
                    owner.pack().as_str(),
                    "feats-srd" | "classfeatures" | "heritages" | "boons-and-curses"
                )
                || !training.valid()
            {
                return Err(format!(
                    "invalid or duplicate training evidence in {}",
                    path.display()
                )
                .into());
            }
            catalog.insert(
                owner,
                types::Entry {
                    review,
                    training: Some(training),
                },
            );
        }
    }
    Ok(())
}
