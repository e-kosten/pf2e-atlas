//! Read the two independent columns of each domain page. The granting
//! feature supplies the selection, stage and timing.
use super::*;
use atlas_domain::{FocusSpell, SpellDomain};
use sources::{Kind, SourceRule};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const JOURNAL: &str = "journals:EEZvDB1Z7ezwaxIr";

pub(super) fn page(
    record: &SourceBackedRecord,
    locator: &SourceContentLocator,
    spells: &[RecordKey],
) -> Result<SpellDomain, String> {
    let [
        OwnedContentLocator {
            identity: OwnedContentIdentity::Stable(page),
            ..
        },
    ] = locator.owners.as_slice()
    else {
        return Err("Unstable domain page".into());
    };
    let [initial, advanced] = spells else {
        return Err(format!("Unexpected domain roster on {page}"));
    };
    let node = record
        .node_at(&locator.owners)
        .ok_or("Missing domain page")?;
    let name = node.name().value().ok_or("Missing domain name")?;
    let body = record
        .authored_content_at(locator)
        .value()
        .ok_or("Missing domain description")?;
    let (_, after) = body
        .split_once("<strong>Domain Spell</strong>")
        .ok_or("Missing domain spell heading")?;
    let (first, second) = after
        .split_once("<strong>Advanced Domain Spell</strong>")
        .ok_or("Missing advanced domain heading")?;
    if ![first, second]
        .iter()
        .all(|s| s.matches("@UUID[Compendium.pf2e.spells-srd.").count() == 1)
    {
        return Err(format!("Ambiguous domain spells on {page}"));
    }
    Ok(SpellDomain {
        slug: crate::source_record::foundry_slug(
            name.strip_suffix(" Domain")
                .ok_or("Unexpected domain page title")?,
        ),
        page: page.clone(),
        initial: initial.clone(),
        advanced: advanced.clone(),
    })
}

pub(super) fn expand(
    domains: &mut [SpellDomain],
    rules: &mut BTreeMap<RecordKey, SourceRule>,
    ranks: &BTreeMap<RecordKey, u8>,
) -> Result<(), String> {
    domains.sort_by(|a, b| a.slug.cmp(&b.slug));
    let mut seen = BTreeSet::new();
    let mut slugs = BTreeSet::new();
    for d in domains.iter() {
        if !slugs.insert(&d.slug)
            || !seen.insert(&d.initial)
            || !seen.insert(&d.advanced)
            || ranks.get(&d.initial) != Some(&1)
            || ranks.get(&d.advanced) != Some(&4)
        {
            return Err(format!("Invalid domain spell page {}", d.page));
        }
    }
    let mystery_domains: BTreeSet<_> = rules
        .values()
        .filter(|r| r.kind == Kind::Mystery)
        .flat_map(|r| r.domains.iter().cloned())
        .collect();
    for row in rules.values_mut().filter(|r| r.kind == Kind::Domain) {
        if row.mystery_domains {
            row.domains = mystery_domains.iter().cloned().collect();
        }
        if row.domains.iter().any(|slug| !slugs.contains(slug)) {
            return Err(format!("Unknown spell domain on {}", row.resolved.name));
        }
        let advanced = match row.domain_limit {
            Some(FocusSpell::DomainSpell | FocusSpell::AlternateDomain) => false,
            Some(FocusSpell::AdvancedDomain) => true,
            _ => return Err(format!("Invalid domain stage on {}", row.resolved.name)),
        };
        for d in domains
            .iter()
            .filter(|d| row.domains.is_empty() || row.domains.contains(&d.slug))
        {
            let target = if advanced { &d.advanced } else { &d.initial };
            row.resolved
                .domains_by_spell
                .insert(target.clone(), d.clone());
            row.resolved.spells.push(target.clone());
            row.resolved.printed_ranks.push(ranks[target]);
        }
    }
    Ok(())
}
