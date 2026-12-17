//! Build-time checks. Source clauses and effect inputs are checked again
//! against admitted records during preparation and replay.
mod types;
mod validation;

use crate::STANDARD_SKILLS;
use types::{Catalog, Review, Rule};

pub fn parse(input: &str) -> Result<Catalog, Box<dyn std::error::Error>> {
    let catalog: Catalog = toml_edit::de::from_str(input)?;
    let mut titles = std::collections::BTreeSet::new();
    for (owner, review) in &catalog {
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
