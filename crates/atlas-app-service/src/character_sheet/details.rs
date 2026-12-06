use super::source_details::{source_details, source_fields};
use super::*;
use crate::{AppServiceError, pathbuilder};
use atlas_app_model::{
    ImportChangesView, ImportCollectionKind, ImportDetailsView, ImportFieldView,
    ImportSectionChangesView,
};
use std::collections::{BTreeMap, HashSet};

impl AtlasAppService {
    pub fn character_import_details(
        &self,
        key: &str,
        expected_revision: i64,
    ) -> AppServiceResult<ImportDetailsView> {
        self.with_state(|session| {
            let characters = session.local_state()?.characters();
            characters.get_at_revision(key, expected_revision)?;
            let fields = characters
                .pathbuilder_source(key)?
                .map(|source| source_fields(source.json()))
                .transpose()?
                .unwrap_or_default();
            Ok(ImportDetailsView {
                fields,
                previous_fields: None,
            })
        })
    }

    pub fn preview_import_details(
        &self,
        json: &str,
        character_key: Option<&str>,
        expected_revision: Option<i64>,
    ) -> AppServiceResult<ImportDetailsView> {
        pathbuilder::preview(json)?;
        let fields = source_fields(json)?;
        let previous_fields = if let Some(key) = character_key {
            self.with_state(|session| {
                let characters = session.local_state()?.characters();
                let revision = expected_revision.ok_or_else(|| {
                    AppServiceError::invalid_request(
                        "Review the import again to see the previous build.",
                    )
                })?;
                characters.get_at_revision(key, revision)?;
                characters
                    .pathbuilder_source(key)?
                    .map(|source| source_fields(source.json()))
                    .transpose()
            })?
        } else {
            None
        };
        Ok(ImportDetailsView {
            fields,
            previous_fields,
        })
    }
}

pub(crate) fn compare_imports(
    incoming: &import_report::ImportExport<'_>,
    reference: &PcReference,
    previous: Option<&import_report::ImportExport<'_>>,
    previous_reference: Option<&PcReference>,
) -> AppServiceResult<ImportChangesView> {
    let mut sections = Vec::new();
    if let Some(before) = previous {
        let before_sections = import_report::comparison_sections(&before.parsed)?;
        let incoming_sections = import_report::comparison_sections(&incoming.parsed)?;
        for incoming_section in &incoming_sections {
            let empty = SheetSectionView {
                kind: incoming_section.kind,
                groups: Vec::new(),
            };
            let previous = before_sections
                .iter()
                .find(|previous| previous.kind == incoming_section.kind)
                .unwrap_or(&empty);
            let label = match incoming_section.kind {
                SheetSectionKind::Stats => "Stats",
                SheetSectionKind::Profile => continue,
                SheetSectionKind::Actions => "Actions",
                SheetSectionKind::Progression => "Progression",
                SheetSectionKind::Magic => "Magic",
                SheetSectionKind::Inventory => "Inventory",
                SheetSectionKind::Companions => "Companions",
                SheetSectionKind::Proficiencies => "Proficiencies",
            };
            let mut changes = if incoming_section.kind == SheetSectionKind::Magic {
                let expanded = |section: &SheetSectionView| {
                    let mut section = section.clone();
                    for group in &mut section.groups {
                        group
                            .rows
                            .extend(magic::comparison_rows(&group.spell_ranks));
                    }
                    section
                };
                compare_groups(
                    &expanded(previous).groups,
                    &expanded(incoming_section).groups,
                )
            } else if incoming_section.kind == SheetSectionKind::Stats {
                // The import summary compares the same source fields even when the sheet
                // presents the profile on its own tab.
                compare_groups(
                    previous
                        .groups
                        .iter()
                        .chain(profile_groups(&before_sections)),
                    incoming_section
                        .groups
                        .iter()
                        .chain(profile_groups(&incoming_sections)),
                )
            } else {
                compare_groups(&previous.groups, &incoming_section.groups)
            };
            if incoming_section.kind == SheetSectionKind::Inventory {
                changes
                    .changed
                    .extend(container_renames(&before.parsed, &incoming.parsed));
            }
            if incoming_section.kind == SheetSectionKind::Stats {
                if before.parsed.name.trim() != incoming.parsed.name.trim() {
                    changes.changed.push("Imported name".into());
                }
                if before.parsed.level != incoming.parsed.level {
                    changes.changed.push("Imported level".into());
                }
            }
            insert_changes(&mut sections, label, changes);
        }
    }
    if let Some(previous) = previous_reference {
        let prior = previous
            .abilities
            .iter()
            .map(|ability| ability.key.as_str())
            .collect::<HashSet<_>>();
        let next = reference
            .abilities
            .iter()
            .map(|ability| ability.key.as_str())
            .collect::<HashSet<_>>();
        let describe = |ability: &atlas_local_state::PcAbility| {
            ability.choice.as_ref().map_or_else(
                || ability.label.clone(),
                |choice| format!("{} ({choice})", ability.label),
            )
        };
        let removed = previous
            .abilities
            .iter()
            .filter(|ability| !next.contains(ability.key.as_str()))
            .map(describe)
            .collect();
        let added = reference
            .abilities
            .iter()
            .filter(|ability| !prior.contains(ability.key.as_str()))
            .map(describe)
            .collect();
        insert_changes(
            &mut sections,
            "Rules reference",
            ImportSectionChangesView {
                added,
                removed,
                ..Default::default()
            },
        );
    }
    let mut removed_corrections = Vec::new();
    let mut retained_corrections = 0;
    let current: HashSet<_> = reference
        .abilities
        .iter()
        .map(|ability| ability.key.as_str())
        .collect();
    for ability in previous_reference
        .into_iter()
        .flat_map(|reference| &reference.abilities)
    {
        if ability.manual.is_some() {
            if current.contains(ability.key.as_str()) {
                retained_corrections += 1;
            } else {
                removed_corrections.push(ability.choice.as_ref().map_or_else(
                    || ability.label.clone(),
                    |choice| format!("{} ({choice})", ability.label),
                ));
            }
        }
    }
    Ok(ImportChangesView {
        had_sheet: previous.is_some(),
        sections,
        removed_corrections,
        retained_corrections,
        additional_fields_changed: previous
            .map(|previous| changed_source_fields(previous.json, incoming.json))
            .transpose()?
            .unwrap_or_default(),
    })
}

fn container_renames(previous: &PathbuilderSheet, incoming: &PathbuilderSheet) -> Vec<String> {
    let Some(previous) = value(&previous.equipment_containers) else {
        return Vec::new();
    };
    value(&incoming.equipment_containers)
        .into_iter()
        .flatten()
        .filter_map(|(id, container)| {
            let before = name(
                &value(previous.get(id)?)?.container_name,
                "Unnamed container",
            );
            let after = name(&value(container)?.container_name, "Unnamed container");
            (before != after).then(|| format!("Container · {before} → {after}"))
        })
        .collect()
}

fn insert_changes(
    sections: &mut Vec<ImportSectionChangesView>,
    label: &str,
    mut changes: ImportSectionChangesView,
) {
    if !(changes.added.is_empty() && changes.changed.is_empty() && changes.removed.is_empty()) {
        changes.label = label.to_owned();
        sections.push(changes);
    }
}

fn profile_groups(sections: &[SheetSectionView]) -> impl Iterator<Item = &SheetGroupView> {
    sections
        .iter()
        .filter(|section| section.kind == SheetSectionKind::Profile)
        .flat_map(|section| &section.groups)
}

fn compare_groups<'a>(
    previous: impl IntoIterator<Item = &'a SheetGroupView>,
    incoming: impl IntoIterator<Item = &'a SheetGroupView>,
) -> ImportSectionChangesView {
    type RowFacts<'a> = (Option<&'a str>, Vec<&'a SheetFactView>);
    type Rows<'a> = BTreeMap<(Option<&'a str>, &'a str, &'a str), (&'a str, Vec<RowFacts<'a>>)>;
    fn rows<'a>(groups: impl IntoIterator<Item = &'a SheetGroupView>) -> Rows<'a> {
        let mut rows = Rows::new();
        for group in groups {
            for row in &group.rows {
                let container = group.container_id.as_deref();
                let display = match group.kind {
                    Some(SheetGroupKind::Advancement) => "Feats",
                    Some(SheetGroupKind::Attributes) => "Ability scores",
                    _ if group.label == "Character details" && row.label == "Key ability" => {
                        "Ability scores"
                    }
                    _ => &group.label,
                };
                let group_key = if container.is_some() { "" } else { display };
                rows.entry((container, group_key, &row.label))
                    .or_insert_with(|| (display, Vec::new()))
                    .1
                    .push((
                        row.summary_value.as_deref(),
                        row.facts
                            .iter()
                            .filter(|fact| fact.role != Some(SheetFactRole::ItemDefinition))
                            .collect(),
                    ));
            }
        }
        rows
    }
    let mut before = rows(previous);
    let mut changes = ImportSectionChangesView::default();
    let describe = |group: &str, label: &str| format!("{group} · {label}");
    for ((container, group_key, label), (group, incoming)) in rows(incoming) {
        let (old_group, previous) = before
            .remove(&(container, group_key, label))
            .unwrap_or((group, Vec::new()));
        let mut unchanged = HashMap::new();
        for facts in &previous {
            *unchanged.entry(facts).or_insert(0usize) += 1;
        }
        let mut matched = 0;
        for facts in &incoming {
            if let Some(count) = unchanged.get_mut(facts).filter(|count| **count > 0) {
                *count -= 1;
                matched += 1;
            }
        }
        let old_count = previous.len() - matched;
        let new_count = incoming.len() - matched;
        let changed = old_count.min(new_count);
        changes
            .changed
            .extend((0..changed).map(|_| describe(group, label)));
        changes
            .removed
            .extend((changed..old_count).map(|_| describe(old_group, label)));
        changes
            .added
            .extend((changed..new_count).map(|_| describe(group, label)));
    }
    for ((_, _, label), (group, rows)) in before {
        changes
            .removed
            .extend(rows.into_iter().map(|_| describe(group, label)));
    }
    changes
}

fn changed_source_fields(previous: &str, incoming: &str) -> AppServiceResult<Vec<String>> {
    fn collect(fields: Vec<ImportFieldView>) -> BTreeMap<String, Vec<ImportFieldView>> {
        let mut by_label = BTreeMap::<String, Vec<ImportFieldView>>::new();
        for mut field in fields {
            canonicalize(&mut field);
            by_label.entry(field.label.clone()).or_default().push(field);
        }
        by_label
    }
    fn canonicalize(field: &mut ImportFieldView) {
        for child in &mut field.children {
            canonicalize(child);
        }
        if field.collection == Some(ImportCollectionKind::Object) {
            field.children.sort_by(|a, b| a.label.cmp(&b.label));
        }
    }
    let previous = source_details(previous)?;
    let incoming = source_details(incoming)?;
    let mut changed = Vec::new();
    for (prefix, before, after) in [
        ("", previous.build, incoming.build),
        ("Export metadata · ", previous.metadata, incoming.metadata),
    ] {
        let mut previous = collect(before);
        for (label, incoming) in collect(after) {
            if previous.remove(&label).as_ref() != Some(&incoming) {
                changed.push(format!("{prefix}{label}"));
            }
        }
        changed.extend(previous.into_keys().map(|label| format!("{prefix}{label}")));
    }
    changed.sort();
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn additional_changes_distinguish_scalar_types_and_source_locations() {
        let prior = r#"{"success":true,"build":{"future":false,"moved":0}}"#;
        let next = r#"{"success":true,"moved":0,"build":{"future":"false"}}"#;
        assert_eq!(
            changed_source_fields(prior, next).unwrap(),
            ["Export metadata · moved", "future", "moved"],
        );
    }
}
