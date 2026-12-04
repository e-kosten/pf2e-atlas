use super::*;
use std::collections::BTreeMap;

pub(super) fn groups(sheet: &PathbuilderSheet, keys: &AbilityKeys<'_>) -> Vec<SheetGroupView> {
    let mut levels = BTreeMap::<i64, Vec<SheetRowView>>::new();
    for feat in values(&sheet.feats) {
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
        levels.entry(feat.level).or_default().push(ability_row(
            keys,
            kind,
            &feat.name,
            feat.choice.as_deref(),
            facts,
        ));
    }
    let specials = values(&sheet.specials)
        .map(|name| ability_row(keys, PcAbilityKind::Special, name, None, Vec::new()));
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
    use atlas_record::source_content::{ContentReferenceResolution, ContentReferenceTarget};
    use atlas_search::{GetRecordsRequest, SourceRelationshipDirection, SourceRelationshipRequest};

    let specials: Vec<_> = reference
        .abilities
        .iter()
        .filter(|ability| ability.kind == PcAbilityKind::Special)
        .filter_map(|ability| Some((ability, ability.record_key()?)))
        .collect();
    if specials.is_empty() {
        return Ok(Vec::new());
    }
    let keys: Vec<_> = specials.iter().map(|(_, key)| (*key).clone()).collect();
    let action_keys: std::collections::HashSet<_> = retrieval
        .get_records(GetRecordsRequest { record_keys: &keys })?
        .records
        .into_iter()
        .filter(|record| {
            retrieval.is_pf2e_record(&record.key)
                && record
                    .source_type
                    .as_value()
                    .is_some_and(|kind| kind == "action")
        })
        .map(|record| record.key)
        .collect();
    if action_keys.is_empty() {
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
            if !action_keys.contains(&target) {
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
    Ok(specials
        .into_iter()
        .filter(|(_, key)| action_keys.contains(*key))
        .map(|(ability, key)| {
            let mut action = row(&ability.label, Vec::new());
            action.ability_key = Some(ability.key.clone());
            action.record_key = Some(key.clone());
            if let Some([origin]) = grantors.get(key).map(Vec::as_slice) {
                action.granted_by = Some(origin.clone());
            }
            action
        })
        .collect())
}
