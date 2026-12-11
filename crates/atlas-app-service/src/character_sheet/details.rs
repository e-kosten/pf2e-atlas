use super::source_details::{source_details, source_fields};
use super::*;
use crate::{AppServiceError, pathbuilder};
use atlas_app_model::{
    ImportChangesView, ImportCollectionKind, ImportDetailsView, ImportFieldView,
    ImportSectionChangesView,
};
use std::collections::{BTreeMap, HashSet};

mod inventory;
mod magic;
mod progression;
mod stats;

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
        let (before, after) = (&before.parsed, &incoming.parsed);
        for (label, changes) in [
            ("Stats", stats::compare(before, after)),
            ("Progression", progression::compare(before, after)),
            ("Magic", magic::compare(before, after)),
            ("Inventory", inventory::compare(before, after)),
            ("Companions", progression::compare_companions(before, after)),
            ("Proficiencies", stats::compare_proficiencies(before, after)),
        ] {
            insert_changes(&mut sections, label, changes.0);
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

#[derive(Default)]
struct Changes(ImportSectionChangesView);

impl Changes {
    fn field<T: Eq>(
        &mut self,
        before: Option<T>,
        after: Option<T>,
        label: impl FnOnce() -> String,
    ) {
        if before != after {
            match (before, after) {
                (None, Some(_)) => self.0.added.push(label()),
                (Some(_), None) => self.0.removed.push(label()),
                _ => self.0.changed.push(label()),
            }
        }
    }

    fn occurrences<K: Ord, V: Ord>(
        &mut self,
        before: impl IntoIterator<Item = (K, V)>,
        after: impl IntoIterator<Item = (K, V)>,
        label: impl Fn(&K, bool) -> String,
    ) {
        for (key, (before, after)) in occurrence_groups(before, after) {
            let mut counts = BTreeMap::<V, (usize, usize)>::new();
            for value in before {
                counts.entry(value).or_default().0 += 1;
            }
            for value in after {
                counts.entry(value).or_default().1 += 1;
            }
            let (old, new) = counts
                .into_values()
                .fold((0, 0), |(old, new), (left, right)| {
                    (
                        old + left.saturating_sub(right),
                        new + right.saturating_sub(left),
                    )
                });
            let changed = old.min(new);
            self.0
                .changed
                .extend((0..changed).map(|_| label(&key, true)));
            self.0
                .removed
                .extend((changed..old).map(|_| label(&key, false)));
            self.0
                .added
                .extend((changed..new).map(|_| label(&key, true)));
        }
    }

    fn len(&self) -> usize {
        self.0.added.len() + self.0.changed.len() + self.0.removed.len()
    }
}

type OccurrenceGroups<K, V> = BTreeMap<K, (Vec<V>, Vec<V>)>;

fn occurrence_groups<K: Ord, V>(
    before: impl IntoIterator<Item = (K, V)>,
    after: impl IntoIterator<Item = (K, V)>,
) -> OccurrenceGroups<K, V> {
    let mut groups = OccurrenceGroups::<K, V>::new();
    for (key, occurrence) in before {
        groups.entry(key).or_default().0.push(occurrence);
    }
    for (key, occurrence) in after {
        groups.entry(key).or_default().1.push(occurrence);
    }
    groups
}

fn field(field: &ImportedField<String>) -> Option<&str> {
    value(field)
        .map(String::as_str)
        .filter(|text| !text.is_empty())
}

fn strings(list: &ImportedField<Vec<ImportedField<String>>>) -> Option<Vec<&str>> {
    let strings: Vec<_> = values(list).map(String::as_str).collect();
    (!strings.is_empty()).then_some(strings)
}

fn unordered_strings(list: &ImportedField<Vec<ImportedField<String>>>) -> Option<Vec<&str>> {
    let mut strings = strings(list)?;
    strings.sort_unstable();
    Some(strings)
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
