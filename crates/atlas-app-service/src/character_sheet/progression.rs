use super::*;
use std::collections::{BTreeMap, HashSet};

pub(super) fn place_imported_actions(
    sections: &mut [SheetSectionView],
    definitions: Vec<SheetRowView>,
) -> Vec<SheetRowView> {
    if definitions.is_empty() {
        return definitions;
    }
    let by_ability: HashMap<_, _> = definitions
        .iter()
        .enumerate()
        .filter_map(|(index, row)| Some((row.ability_key.as_deref()?, index)))
        .collect();
    let mut used = HashSet::new();
    let mut actions = Vec::new();
    for section in sections
        .iter_mut()
        .filter(|section| section.kind == SheetSectionKind::Progression)
    {
        for group in section
            .groups
            .iter_mut()
            .filter(|group| group.kind == Some(SheetGroupKind::SpecialAbilities))
        {
            group.rows.retain(|entry| {
                let definition = entry
                    .ability_key
                    .as_deref()
                    .and_then(|key| by_ability.get(key));
                let Some(&index) = definition else {
                    return true;
                };
                let mut action = definitions[index].clone();
                action.label.clone_from(&entry.label);
                action.ability_key.clone_from(&entry.ability_key);
                action.occurrence_id.clone_from(&entry.occurrence_id);
                used.insert(index);
                actions.push(action);
                false
            });
        }
        section
            .groups
            .retain(|group| !group.rows.is_empty() || !group.spell_ranks.is_empty());
    }
    actions.extend(
        definitions
            .into_iter()
            .enumerate()
            .filter_map(|(index, row)| (!used.contains(&index)).then_some(row)),
    );
    actions
}

pub(super) fn groups(sheet: &PathbuilderSheet, keys: &AbilityKeys<'_>) -> Vec<SheetGroupView> {
    let mut levels = BTreeMap::<i64, Vec<SheetRowView>>::new();
    for (index, feat) in normalize::indexed_values(&sheet.feats) {
        let mut facts = vec![
            role_fact(SheetFactRole::Category, "Type", &feat.category),
            role_fact(
                SheetFactRole::AcquiredLevel,
                "Acquired at level",
                feat.level,
            ),
        ];
        add_role_facts(
            &mut facts,
            [(SheetFactRole::Choice, "Choice", feat.choice.clone())],
        );
        if let Some(slot) = value(&feat.slot).filter(|slot| !slot.is_empty()) {
            let mut fact = fact_value("Slot", slot);
            if value(&feat.selection_kind).is_some_and(|kind| kind == "childChoice")
                && let Some(detail) = value(&feat.selection_detail)
            {
                fact.display_value = separated_slot(slot, detail);
            }
            facts.push(fact);
        }
        add_facts(
            &mut facts,
            [
                (
                    "Selection",
                    source_label(&feat.selection_kind, feat_selection),
                ),
                ("Selection detail", shown(&feat.selection_detail)),
            ],
        );
        let kind = if feat.category == "Heritage" {
            PcAbilityKind::Heritage
        } else {
            PcAbilityKind::Feat
        };
        let mut row = ability_row(keys, kind, &feat.name, feat.choice.as_deref(), facts);
        row.occurrence_id = Some(format!("feat-{index}"));
        levels.entry(feat.level).or_default().push(row);
    }
    let specials = normalize::indexed_values(&sheet.specials).map(|(index, name)| {
        let mut row = ability_row(keys, PcAbilityKind::Special, name, None, Vec::new());
        row.occurrence_id = Some(format!("special-{index}"));
        row
    });
    let mut groups: Vec<_> = levels
        .into_iter()
        .map(|(level, rows)| {
            typed_group(SheetGroupKind::Advancement, format!("Level {level}"), rows)
        })
        .collect();
    groups.push(typed_group(
        SheetGroupKind::SpecialAbilities,
        "Special abilities",
        specials.collect(),
    ));
    if let Some(boosts) = value(&sheet.abilities).and_then(|abilities| value(&abilities.breakdown))
    {
        let mut facts = Vec::new();
        add_facts(
            &mut facts,
            [
                ("Free ancestry boosts", text_list(&boosts.ancestry_free)),
                ("Ancestry boosts", text_list(&boosts.ancestry_boosts)),
                ("Ancestry flaws", text_list(&boosts.ancestry_flaws)),
                ("Background boosts", text_list(&boosts.background_boosts)),
                ("Class boosts", text_list(&boosts.class_boosts)),
            ],
        );
        for (level, boosts) in value(&boosts.map_levelled_boosts).into_iter().flatten() {
            if let Some(boosts) = text_list(boosts) {
                facts.push(fact_value(format!("Level {level} boosts"), boosts));
            }
        }
        let mut boosts = summary("Ability boosts", facts);
        boosts.kind = Some(SheetGroupKind::AbilityBoosts);
        groups.push(boosts);
    }
    groups
}

// Some child choices append their separately supplied selection detail to the slot.
fn separated_slot(slot: &str, detail: &str) -> Option<String> {
    let prefix = slot.strip_suffix(detail)?;
    (prefix.ends_with(char::is_alphanumeric) && detail.starts_with(char::is_alphanumeric))
        .then(|| format!("{prefix} · {detail}"))
}

pub(super) fn imported_actions(
    reference: &PcReference,
    retrieval: &AtlasRetrievalService,
) -> AppServiceResult<Vec<SheetRowView>> {
    use atlas_foundry_model::FoundryDocumentSource;
    use atlas_record::source_content::{ContentReferenceResolution, ContentReferenceTarget};
    use atlas_record::source_record::ItemSourceView;
    use atlas_search::{SourceRelationshipDirection, SourceRelationshipRequest};

    let mut mapped: Vec<_> = reference
        .abilities
        .iter()
        .filter(|ability| matches!(ability.kind, PcAbilityKind::Special | PcAbilityKind::Feat))
        .filter_map(|ability| Some((ability, ability.record_key()?)))
        .filter(|(_, key)| retrieval.is_pf2e_record(key))
        .collect();
    mapped.sort_by_key(|(ability, _)| ability.kind != PcAbilityKind::Special);
    let keys: Vec<_> = mapped
        .iter()
        .map(|(_, key)| (*key).clone())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    let mut actions = HashMap::new();
    for batch in keys.chunks(256) {
        actions.extend(
            retrieval
                .read_source_records(batch)?
                .into_iter()
                .filter_map(|record| {
                    let FoundryDocumentSource::Item(item) = record.source() else {
                        return None;
                    };
                    let item = ItemSourceView::from(item.as_ref());
                    let cost = crate::presentation::item_action_cost(item).value;
                    (item.family() == "action"
                        || item.family() == "feat"
                            && cost.as_ref().is_some_and(|cost| cost.label != "passive"))
                    .then(|| (record.key().clone(), cost))
                }),
        );
    }
    if actions.is_empty() {
        return Ok(Vec::new());
    }

    let mut grantors: HashMap<RecordKey, Vec<atlas_app_model::SheetGrantView>> = HashMap::new();
    let mut checked = std::collections::HashSet::new();
    for feat in reference
        .abilities
        .iter()
        .filter(|entry| entry.kind == PcAbilityKind::Feat)
    {
        let Some(key) = feat
            .record_key()
            .filter(|key| retrieval.is_pf2e_record(key))
        else {
            continue;
        };
        if !checked.insert(key) {
            continue;
        }
        let links = retrieval.read_non_content_relationships(&SourceRelationshipRequest {
            record: key.clone(),
            owners: Some(Vec::new()),
            fields: Vec::new(),
            direction: SourceRelationshipDirection::Outgoing,
            limit: 64,
        })?;
        for edge in links
            .occurrences
            .into_iter()
            .filter(|edge| edge.kind == "DeclaredGrant")
        {
            let ContentReferenceResolution::Resolved(ContentReferenceTarget::Record {
                key: target,
            }) = edge.resolution
            else {
                continue;
            };
            if !actions.contains_key(&target) {
                continue;
            }
            let entries = grantors.entry(target).or_default();
            if !entries
                .iter()
                .any(|previous| previous.navigation.record_key == key.to_string())
            {
                entries.push(atlas_app_model::SheetGrantView {
                    label: feat.label.clone(),
                    navigation: crate::definitions::record_navigation(
                        key.clone(),
                        Vec::new(),
                        retrieval.source_fingerprint(),
                    ),
                });
            }
        }
    }
    let mut shown = std::collections::HashSet::new();
    Ok(mapped
        .into_iter()
        .filter_map(|(ability, key)| {
            let cost = actions.get(key)?;
            if !shown.insert((key, ability.choice.as_deref())) {
                return None;
            }
            let facts = ability
                .choice
                .iter()
                .map(|choice| role_fact(SheetFactRole::Choice, "Choice", choice))
                .collect();
            let mut action = row(&ability.label, facts);
            action.ability_key = Some(ability.key.clone());
            action.action_cost.clone_from(cost);
            action.record_key = Some(key.clone());
            if let Some([origin]) = grantors.get(key).map(Vec::as_slice) {
                action.granted_by = Some(origin.clone());
            }
            Some(action)
        })
        .collect())
}
