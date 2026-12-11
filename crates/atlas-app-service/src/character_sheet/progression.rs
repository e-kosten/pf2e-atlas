pub(super) mod imported_features;

use super::*;
use std::collections::BTreeMap;

pub(super) fn groups(sheet: &PathbuilderSheet, keys: &AbilityKeys<'_>) -> Vec<SheetGroupView> {
    let mut levels = BTreeMap::<i64, Vec<SheetRowView>>::new();
    let mut unlevelled = Vec::new();
    for (index, feat) in crate::pathbuilder_sheet::indexed_values(&sheet.feats) {
        let authored = &feat.authored;
        let mut row = ability_row(
            keys,
            authored.kind(),
            &authored.name,
            authored.choice.as_deref(),
            feat_facts(feat),
        );
        row.occurrence_id = Some(format!("feat-{index}"));
        if let Some(level) = authored.acquired_level() {
            levels.entry(level).or_default().push(row);
        } else {
            unlevelled.push(row);
        }
    }
    let specials =
        crate::pathbuilder_sheet::indexed_values(&sheet.specials).map(|(index, name)| {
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
    if !unlevelled.is_empty() {
        groups.push(group("Feats & features", unlevelled));
    }
    groups.push(typed_group(
        SheetGroupKind::SpecialAbilities,
        "Special abilities",
        specials.collect(),
    ));
    if let Some(boosts) = exported_boosts(sheet) {
        fn raw_choice(choice: &str) -> &str {
            choice
        }
        let mut facts = boost_origins(boosts, raw_choice);
        for (level, choices) in value(&boosts.map_levelled_boosts).into_iter().flatten() {
            if let Some(choices) = boost_choices(choices, raw_choice) {
                facts.push(fact_value(format!("Level {level} boosts"), choices));
            }
        }
        let mut group = summary("Ability boosts", facts);
        group.kind = Some(SheetGroupKind::AbilityBoosts);
        groups.push(group);
    }
    groups
}

pub(super) fn feat_facts(feat: &crate::pathbuilder_sheet::ImportedFeat) -> Vec<SheetFactView> {
    let authored = &feat.authored;
    let mut facts = vec![role_fact(
        SheetFactRole::Category,
        "Type",
        &authored.category,
    )];
    if let Some(level) = authored.acquired_level() {
        facts.push(role_fact(
            SheetFactRole::AcquiredLevel,
            "Acquired at level",
            level,
        ));
    }
    add_role_facts(
        &mut facts,
        [(SheetFactRole::Choice, "Choice", authored.choice.clone())],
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
    facts
}

pub(super) fn boost_rows(
    actor: &CharacterSource,
    imported: Option<&PathbuilderSheet>,
) -> Vec<SheetRowView> {
    let exported = imported.and_then(exported_boosts);
    let mut facts = exported.map_or_else(Vec::new, |boosts| boost_origins(boosts, ability_label));
    let mut levels = BTreeMap::new();

    if let Some(boosts) = actor.system.as_value().and_then(|system| {
        system
            .build
            .as_value()?
            .attributes
            .as_value()?
            .boosts
            .as_value()
    }) {
        for (level, source) in [
            ("1", &boosts._1),
            ("5", &boosts._5),
            ("10", &boosts._10),
            ("15", &boosts._15),
            ("20", &boosts._20),
        ] {
            if let Some(choices) = source.as_value().filter(|choices| !choices.is_empty()) {
                let labels = choices
                    .iter()
                    .map(|attribute| checks::ATTRIBUTE_LABELS[pregen::attribute_index(*attribute)])
                    .collect::<Vec<_>>();
                levels.insert(level, labels.join(", "));
            }
        }
    }
    if let Some(raw_levels) = exported.and_then(|boosts| value(&boosts.map_levelled_boosts)) {
        for (level, choices) in raw_levels {
            if let std::collections::btree_map::Entry::Vacant(entry) = levels.entry(level.as_str())
                && let Some(choices) = boost_choices(choices, ability_label)
            {
                entry.insert(choices);
            }
        }
    }
    let mut levels = levels.into_iter().collect::<Vec<_>>();
    levels.sort_unstable_by_key(|(level, _)| {
        let number = level.parse::<u64>().ok();
        (number.is_none(), number, *level)
    });
    facts.extend(
        levels
            .into_iter()
            .map(|(level, choices)| fact_value(format!("Level {level} boosts"), choices)),
    );
    summary("Ability boosts", facts).rows
}

fn exported_boosts(sheet: &PathbuilderSheet) -> Option<&crate::pathbuilder_sheet::ImportedBoosts> {
    value(&value(&sheet.abilities)?.breakdown)
}

fn boost_choices(
    list: &ImportedField<Vec<ImportedField<String>>>,
    label: impl Fn(&str) -> &str,
) -> Option<String> {
    let labels = values(list).map(|choice| label(choice)).collect::<Vec<_>>();
    (!labels.is_empty()).then(|| labels.join(", "))
}

fn boost_origins(
    boosts: &crate::pathbuilder_sheet::ImportedBoosts,
    label: impl Fn(&str) -> &str + Copy,
) -> Vec<SheetFactView> {
    let mut facts = Vec::new();
    add_facts(
        &mut facts,
        [
            (
                "Free ancestry boosts",
                boost_choices(&boosts.ancestry_free, label),
            ),
            (
                "Ancestry boosts",
                boost_choices(&boosts.ancestry_boosts, label),
            ),
            (
                "Ancestry flaws",
                boost_choices(&boosts.ancestry_flaws, label),
            ),
            (
                "Background boosts",
                boost_choices(&boosts.background_boosts, label),
            ),
            ("Class boosts", boost_choices(&boosts.class_boosts, label)),
        ],
    );
    facts
}

fn ability_label(choice: &str) -> &str {
    ["str", "dex", "con", "int", "wis", "cha"]
        .into_iter()
        .zip(checks::ATTRIBUTE_LABELS)
        .find(|(key, label)| {
            let text = choice.trim();
            text.eq_ignore_ascii_case(key) || text.eq_ignore_ascii_case(label)
        })
        .map_or(choice, |(_, label)| label)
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
    normalized: &normalize::NormalizedImport,
) -> AppServiceResult<Vec<SheetRowView>> {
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
    let actions: HashMap<_, _> = mapped
        .iter()
        .filter_map(|(_, key)| {
            let item = ItemSourceView::from(normalized.checked_item(key)?);
            let cost = crate::presentation::item_action_cost(item).value;
            (item.family() == "action"
                || item.family() == "feat"
                    && cost.as_ref().is_some_and(|cost| cost.label != "passive"))
            .then(|| ((*key).clone(), cost))
        })
        .collect();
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
