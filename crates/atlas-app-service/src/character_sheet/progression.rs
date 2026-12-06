use super::*;
use std::collections::BTreeMap;

pub(super) fn groups(sheet: &PathbuilderSheet, keys: &AbilityKeys<'_>) -> Vec<SheetGroupView> {
    let mut levels = BTreeMap::<i64, Vec<SheetRowView>>::new();
    for (index, feat) in normalize::indexed_values(&sheet.feats) {
        let facts = feat_facts(feat);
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
    let mut boosts = summary(
        "Ability boosts",
        boost_facts(sheet, |_| false, |choice| choice),
    );
    boosts.kind = Some(SheetGroupKind::AbilityBoosts);
    if value(&sheet.abilities)
        .and_then(|abilities| value(&abilities.breakdown))
        .is_some()
    {
        groups.push(boosts);
    }
    groups
}

pub(super) fn feat_facts(feat: &crate::pathbuilder_sheet::ImportedFeat) -> Vec<SheetFactView> {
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
    facts
}

pub(super) fn boost_rows(
    sheet: &PathbuilderSheet,
    actor: &atlas_foundry_model::generated::CharacterSource,
) -> Vec<SheetRowView> {
    let typed_boosts = actor.system.as_value().and_then(|system| {
        system
            .build
            .as_value()?
            .attributes
            .as_value()?
            .boosts
            .as_value()
    });
    summary(
        "Ability boosts",
        boost_facts(
            sheet,
            |level| {
                let Some(typed) = typed_boosts else {
                    return false;
                };
                match level {
                    "1" => typed._1.as_value(),
                    "5" => typed._5.as_value(),
                    "10" => typed._10.as_value(),
                    "15" => typed._15.as_value(),
                    "20" => typed._20.as_value(),
                    _ => None,
                }
                .is_some_and(|values| !values.is_empty())
            },
            ability_label,
        ),
    )
    .rows
}

fn boost_facts(
    sheet: &PathbuilderSheet,
    has_typed_level: impl Fn(&str) -> bool,
    display_choice: impl Fn(&str) -> &str,
) -> Vec<SheetFactView> {
    let Some(boosts) = value(&sheet.abilities).and_then(|abilities| value(&abilities.breakdown))
    else {
        return Vec::new();
    };
    let choices = |list: &ImportedField<Vec<ImportedField<String>>>| {
        let labels: Vec<_> = values(list).map(|choice| display_choice(choice)).collect();
        (!labels.is_empty()).then(|| labels.join(", "))
    };
    let mut facts = Vec::new();
    add_facts(
        &mut facts,
        [
            ("Free ancestry boosts", choices(&boosts.ancestry_free)),
            ("Ancestry boosts", choices(&boosts.ancestry_boosts)),
            ("Ancestry flaws", choices(&boosts.ancestry_flaws)),
            ("Background boosts", choices(&boosts.background_boosts)),
            ("Class boosts", choices(&boosts.class_boosts)),
        ],
    );
    for (level, boosts) in value(&boosts.map_levelled_boosts).into_iter().flatten() {
        if !has_typed_level(level)
            && let Some(boosts) = choices(boosts)
        {
            facts.push(fact_value(format!("Level {level} boosts"), boosts));
        }
    }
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
