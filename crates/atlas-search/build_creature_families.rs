use crate::creature_catalog::{CreatureCatalog, CreatureFamily};
use crate::creature_link_catalog::{CreatureAdaptation, CreatureCopyDeclaration};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
    path::{Path, PathBuf},
};

pub(super) fn bundle() -> Result<(), Box<dyn Error>> {
    let root = Path::new("families/creatures");
    println!("cargo:rerun-if-changed={}", root.display());
    println!("cargo:rerun-if-changed=build_creature_families.rs");
    println!("cargo:rerun-if-changed=src/creature_catalog.rs");
    let mut paths = Vec::new();
    super::family_files(root, &mut paths)?;
    paths.sort();
    let mut families = CreatureCatalog::new();
    let mut member_keys = BTreeSet::new();
    for path in paths {
        let id = path
            .file_stem()
            .and_then(|name| name.to_str())
            .filter(|id| super::catalog::valid_family_id(id))
            .ok_or_else(|| super::invalid(&path, "invalid family ID"))?;
        let family: CreatureFamily = super::read(&path)?;
        validate(&family).map_err(|error| super::invalid(&path, error))?;
        for member in &family.members {
            if !member_keys.insert(member.key.clone()) {
                return Err(
                    super::invalid(&path, format!("duplicate member {}", member.key)).into(),
                );
            }
        }
        if families.insert(id.to_owned(), family).is_some() {
            return Err(super::invalid(&path, "duplicate family ID").into());
        }
    }
    validate_named_bases(&families)?;
    let destination = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?)
        .join("creature_families.json");
    fs::write(destination, serde_json::to_vec(&families)?)?;
    Ok(())
}

fn validate_named_bases(families: &CreatureCatalog) -> Result<(), Box<dyn Error>> {
    let members: BTreeMap<_, _> = families
        .values()
        .flat_map(|family| &family.members)
        .map(|member| (&member.key, member))
        .collect();
    let mut base_names = BTreeMap::new();
    for member in members.values() {
        let Some(base) = &member.named_base else {
            continue;
        };
        if base.name.trim().is_empty()
            || base.key == member.key
            || members
                .get(&base.key)
                .is_some_and(|target| target.named_base.is_some() || target.name != base.name)
            || base_names
                .insert(&base.key, &base.name)
                .is_some_and(|name| name != &base.name)
        {
            return Err(format!(
                "invalid named-creature base {} for {}",
                base.key, member.key
            )
            .into());
        }
    }
    Ok(())
}

pub(super) fn bundle_copy_links() -> Result<(), Box<dyn Error>> {
    let root = Path::new("families/creature-copy-links");
    println!("cargo:rerun-if-changed={}", root.display());
    println!("cargo:rerun-if-changed=src/creature_link_catalog.rs");
    let mut paths = Vec::new();
    super::family_files(root, &mut paths)?;
    paths.sort();
    let mut declarations = Vec::new();
    let mut keys = BTreeSet::new();
    for path in paths {
        let declaration: CreatureCopyDeclaration = super::read(&path)?;
        if declaration.copies.is_empty() || declaration.source_note.trim().is_empty() {
            return Err(super::invalid(&path, "expected copies and a source note").into());
        }
        for record in std::iter::once(&declaration.canonical).chain(&declaration.copies) {
            if !keys.insert(record.key.clone()) {
                return Err(super::invalid(&path, format!("repeated key {}", record.key)).into());
            }
            if record.name.trim().is_empty() {
                return Err(super::invalid(
                    &path,
                    format!("expected exact name for {}", record.key),
                )
                .into());
            }
        }
        declarations.push(declaration);
    }
    let destination = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?)
        .join("creature_copy_links.json");
    fs::write(destination, serde_json::to_vec(&declarations)?)?;
    Ok(())
}

pub(super) fn bundle_adaptations() -> Result<(), Box<dyn Error>> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Catalog {
        adaptations: Vec<CreatureAdaptation>,
    }

    let path = Path::new("families/creature-adaptations.toml");
    println!("cargo:rerun-if-changed={}", path.display());
    println!("cargo:rerun-if-changed=src/creature_link_catalog.rs");
    let Catalog { adaptations } = super::read(path)?;
    let mut by_actor = BTreeMap::new();
    for entry in adaptations {
        let key = entry.adapted.key.clone();
        if key == entry.template.key {
            return Err(super::invalid(path, format!("self-link for {key}")).into());
        }
        if entry.adapted.name.trim().is_empty()
            || entry.template.name.trim().is_empty()
            || entry.source_note.trim().is_empty()
        {
            return Err(
                super::invalid(path, format!("missing title or evidence for {key}")).into(),
            );
        }
        if by_actor.insert(key.clone(), entry).is_some() {
            return Err(super::invalid(path, format!("repeated adapted actor {key}")).into());
        }
    }
    let destination = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?)
        .join("creature_adaptations.json");
    fs::write(destination, serde_json::to_vec(&by_actor)?)?;
    Ok(())
}

fn validate(family: &CreatureFamily) -> Result<(), String> {
    if family.name.trim().is_empty()
        || family.source_note.trim().is_empty()
        || family.members.len() < 2
        || family
            .members
            .iter()
            .all(|member| family.local_named_base(member).is_some())
    {
        return Err("a family needs a name, a source note and at least two records".into());
    }
    let minimum_axes = if family.peers.is_empty() { 2 } else { 1 };
    let axes = crate::family_axis_validation::ValidatedAxes::new(&family.axes, minimum_axes)?;
    if family.peers.is_empty() {
        if family.members.iter().any(|member| member.peer.is_some()) {
            return Err("peer assignments require peer declarations".into());
        }
        axes.validate_members(
            family
                .members
                .iter()
                .filter(|member| family.local_named_base(member).is_none())
                .map(|member| (&member.key, &member.coordinates)),
        )?;
    } else {
        let mut peer_ids = BTreeSet::new();
        for peer in &family.peers {
            if !super::catalog::valid_family_id(&peer.id)
                || peer.name.trim().is_empty()
                || !peer_ids.insert(peer.id.as_str())
            {
                return Err(format!("invalid or repeated peer {}", peer.id));
            }
            let blocks: Vec<_> = family
                .members
                .iter()
                .filter(|member| member.peer.as_deref() == Some(peer.id.as_str()))
                .map(|member| (&member.key, &member.coordinates))
                .collect();
            if blocks.is_empty() {
                return Err(format!("peer {} has no records", peer.id));
            }
            axes.validate_members(blocks)?;
        }
        for member in &family.members {
            if !member
                .peer
                .as_deref()
                .is_some_and(|id| peer_ids.contains(id))
            {
                return Err(format!("record {} needs a declared peer", member.key));
            }
        }
    }
    let members: BTreeMap<_, _> = family
        .members
        .iter()
        .map(|member| (&member.key, member))
        .collect();
    for member in &family.members {
        if (family.peers.is_empty()
            && family.local_named_base(member).is_some()
            && !member.coordinates.is_empty())
            || (!member.coordinates.is_empty() && member.qualifier.is_some())
        {
            return Err(format!(
                "invalid axis coordinates or qualifier for {}",
                member.key
            ));
        }
        if member.name.trim().is_empty()
            || member
                .label
                .as_ref()
                .is_some_and(|label| label.trim().is_empty())
        {
            return Err(format!("invalid title for {}", member.key));
        }
        if member.searchable_label
            && member.label.as_ref().is_none_or(|label| {
                atlas_domain::normalize_record_name(label).is_empty()
                    || atlas_domain::normalize_record_name(label)
                        == atlas_domain::normalize_record_name(&member.name)
            })
        {
            return Err(format!(
                "a searchable label needs a distinct name for {}",
                member.key
            ));
        }
        let mut uses = BTreeSet::new();
        for use_ in &member.uses {
            if !super::catalog::valid_family_id(&use_.id)
                || !uses.insert(&use_.id)
                || use_
                    .party_levels
                    .is_some_and(|[low, high]| low == 0 || low > high || high > 20)
                || use_.minimum_challenge_points == Some(0)
            {
                return Err(format!(
                    "invalid scenario use {} for {}",
                    use_.id, member.key
                ));
            }
        }
    }
    for (index, entry) in family.overrides.iter().enumerate() {
        let (Some(base), Some(target)) = (members.get(&entry.base), members.get(&entry.target))
        else {
            return Err("an override must reference two family members".into());
        };
        let Some(scope) = base.uses.iter().find(|use_| use_.id == entry.scenario_use) else {
            return Err(format!(
                "unknown override scenario use {}",
                entry.scenario_use
            ));
        };
        if family.local_named_base(base).is_some()
            || family.local_named_base(target).is_some()
            || base.peer != target.peer
            || entry.base == entry.target
            || entry.source_note.trim().is_empty()
            || !target.uses.iter().any(|use_| {
                use_.party_levels == scope.party_levels
                    && use_.minimum_challenge_points == scope.minimum_challenge_points
            })
            || family.overrides[..index].iter().any(|other| {
                other.base == entry.base
                    && other.adjustment == entry.adjustment
                    && other.scenario_use == entry.scenario_use
            })
        {
            return Err(format!(
                "invalid or conflicting override for {}",
                entry.base
            ));
        }
    }
    Ok(())
}
