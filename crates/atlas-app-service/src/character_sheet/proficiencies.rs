use super::*;

#[derive(Default)]
struct RecordedCategory<'a> {
    rank: Option<String>,
    specific: Vec<&'a str>,
}

const GROUP_LABELS: [&str; 4] = [
    "Weapons & unarmed",
    "Armor",
    "Class & spellcasting",
    "Other",
];

pub(super) fn groups(
    actor: &CharacterSource,
    imported: Option<&PathbuilderSheet>,
) -> Vec<SheetGroupView> {
    let mut categories = BTreeMap::<&str, RecordedCategory<'_>>::new();
    if let Some(attacks) = actor
        .system
        .as_value()
        .and_then(|system| system.proficiencies.as_value())
        .and_then(|proficiencies| proficiencies.attacks.as_value())
    {
        for (key, proficiency) in &attacks.entries {
            let label = proficiency
                .rank
                .as_value()
                .and_then(serde_json::Number::as_i64)
                .filter(|rank| (0..=4).contains(rank))
                .map_or_else(|| "Unavailable".into(), |value| rank(value * 2));
            categories.entry(key).or_default().rank = Some(label);
        }
    }
    if let Some(sheet) = imported {
        for (key, score) in stats::other_proficiency_ranks(sheet) {
            categories
                .entry(key)
                .or_default()
                .rank
                .get_or_insert_with(|| rank(score));
        }
        for (key, entries) in value(&sheet.specific_proficiencies).into_iter().flatten() {
            categories.entry(key).or_default().specific.extend(
                values(entries)
                    .map(String::as_str)
                    .filter(|entry| !entry.trim().is_empty()),
            );
        }
    }

    let mut entries: Vec<_> = categories
        .into_iter()
        .map(|(key, category)| (key, category_label(key), category))
        .collect();
    entries.sort_by_cached_key(|(key, label, _)| (normalize_record_name(label), *key));

    let mut rows: [Vec<SheetRowView>; GROUP_LABELS.len()] = Default::default();
    for (key, label, category) in entries {
        let group = &mut rows[group_index(key)];
        let has_rank = category.rank.is_some();
        if let Some(rank) = category.rank {
            group.push(compact_row(&label, Some(rank), Vec::new()));
        }
        group.extend(category.specific.into_iter().map(|entry| {
            let mut context = role_fact(SheetFactRole::Category, "Specific to", &label);
            // The preceding rank row supplies the visible category. Keep it for Find.
            context.display_value = has_rank.then(String::new);
            row(entry, vec![context])
        }));
    }
    GROUP_LABELS
        .into_iter()
        .zip(rows)
        .filter(|(_, rows)| !rows.is_empty())
        .map(|(label, rows)| typed_group(SheetGroupKind::Proficiencies, label, rows))
        .collect()
}

fn group_index(key: &str) -> usize {
    match key {
        "unarmed" | "simple" | "martial" | "advanced" => 0,
        "unarmored" | "light" | "medium" | "heavy" => 1,
        "classDC" | "castingArcane" | "castingDivine" | "castingOccult" | "castingPrimal" => 2,
        key if key.starts_with("weapon-group-") || key.starts_with("weapon-base-") => 0,
        _ => 3,
    }
}

fn category_label(key: &str) -> String {
    if let Some(group) = key.strip_prefix("weapon-group-") {
        format!("{} group", crate::physical_labels::base_type(group))
    } else if let Some(base) = key.strip_prefix("weapon-base-") {
        crate::physical_labels::base_type(base)
    } else {
        match key {
            "occult" => "Occult".into(),
            "alchemicalbombs" => "Alchemical bombs".into(),
            _ => stats::proficiency_label(key),
        }
    }
}
