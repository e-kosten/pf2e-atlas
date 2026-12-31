//! Initial and advanced grants come from separate columns of the same
//! source pages. The feat supplies timing and the single selection.
use super::{DOMAINS, RecordKey};
use atlas_domain::{SpellDomain, SpellLimit};
use serde::Deserialize;
use std::{collections::BTreeSet, sync::LazyLock};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Book {
    pub journal: RecordKey,
    pub digest: String,
    pub domains: Vec<SpellDomain>,
}

pub(super) fn catalog() -> Result<&'static Book, String> {
    static BOOK: LazyLock<Result<Book, String>> = LazyLock::new(|| {
        let book: Book = serde_json::from_str(DOMAINS).map_err(|e| e.to_string())?;
        let mut spells = BTreeSet::new();
        let mut pages = BTreeSet::new();
        let mut slugs = BTreeSet::new();
        for row in &book.domains {
            if !pages.insert(&row.page)
                || !slugs.insert(&row.slug)
                || !spells.insert(&row.initial)
                || !spells.insert(&row.advanced)
            {
                return Err(format!("Ambiguous domain spell page {}", row.page));
            }
        }
        Ok(book)
    });
    BOOK.as_ref().map_err(Clone::clone)
}

pub(super) fn member(key: &RecordKey, limit: SpellLimit) -> Option<&'static SpellDomain> {
    let advanced = match limit {
        SpellLimit::DomainSpell | SpellLimit::AlternateDomain => false,
        SpellLimit::AdvancedDomain => true,
        _ => return None,
    };
    catalog().ok()?.domains.iter().find(|d| {
        if advanced {
            &d.advanced == key
        } else {
            &d.initial == key
        }
    })
}
