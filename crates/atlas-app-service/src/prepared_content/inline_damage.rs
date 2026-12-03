use super::PreparedContentContext;
use atlas_app_model::{EncounterInlineDamageView, InlineDamageLabelView};
use atlas_record::source_content::{
    ContentInteraction, ContentInteractionLabel, LiteralDamageComponent, LiteralDamageKind,
};
use std::collections::BTreeMap;

pub(super) fn project(
    interaction: &ContentInteraction,
    formula: &str,
    options: &BTreeMap<String, String>,
    context: &PreparedContentContext<'_>,
    parts: &mut Option<Vec<LiteralDamageComponent>>,
) -> Option<EncounterInlineDamageView> {
    let runtime = context.actor_runtime()?;
    let level_changed = formula.contains("@actor.level")
        && context.evaluated_formula().actor_level != context.formula.actor_level;
    match adjusted(
        interaction,
        options,
        context,
        runtime.npc_damage_delta,
        level_changed,
        parts,
    ) {
        Ok(view) => view,
        Err(reason) => {
            *parts = None;
            Some(EncounterInlineDamageView {
                label: None,
                unavailable_reason: Some(reason.into()),
                immediate_damage_types: vec![],
            })
        }
    }
}

fn adjusted(
    interaction: &ContentInteraction,
    options: &BTreeMap<String, String>,
    context: &PreparedContentContext<'_>,
    variant: Option<i64>,
    level_changed: bool,
    parts: &mut Option<Vec<LiteralDamageComponent>>,
) -> Result<Option<EncounterInlineDamageView>, &'static str> {
    let unresolved = "The encounter formula is unavailable.";
    let Some(parts) = parts.as_mut() else {
        return if variant == Some(0) && !level_changed {
            Ok(None)
        } else {
            Err(unresolved)
        };
    };
    let first = parts.first_mut().ok_or(unresolved)?;
    let mut delta = 0;
    let mut crosses_minimum = false;
    if first.kind != LiteralDamageKind::Healing {
        delta = variant.ok_or("The creature adjustment is unavailable.")?;
        if delta != 0 {
            let limited = ["options", "traits"]
                .into_iter()
                .filter_map(|key| options.get(key))
                .flat_map(|value| value.split(','))
                .any(|option| option.trim() == "item:frequency:limited");
            if limited
                || context
                    .limited_damage
                    .ok_or("The ability's usage limit is unavailable.")?
            {
                delta *= 2;
            }
            let formula = format!("{}{delta:+}", first.formula);
            let roll = atlas_dice::prepare(&formula).map_err(|_| unresolved)?;
            crosses_minimum = roll.bounds().0 < 1;
            first.expression = roll.preview_expression().map_err(|_| unresolved)?;
            first.formula = formula;
        }
    }
    if delta == 0 && !level_changed {
        return Ok(None);
    }
    let immediate_pool = delta != 0
        && parts
            .iter()
            .all(|part| part.kind == LiteralDamageKind::Damage && !part.persistent);
    if crosses_minimum && !immediate_pool {
        return Err("Resolve this adjusted damage pool at the table.");
    }
    let label = matches!(
        interaction.label,
        ContentInteractionLabel::Damage | ContentInteractionLabel::HealingPoints
    )
    .then(|| label(parts, options.contains_key("shortLabel")));
    Ok(Some(EncounterInlineDamageView {
        label,
        unavailable_reason: None,
        immediate_damage_types: if immediate_pool {
            parts.iter().map(|part| part.damage_type.clone()).collect()
        } else {
            vec![]
        },
    }))
}

fn label(parts: &[LiteralDamageComponent], short: bool) -> InlineDamageLabelView {
    let primary = parts.iter().position(|part| part.has_dice).unwrap_or(0);
    let mut before = String::new();
    let mut after = String::new();
    for (index, part) in parts.iter().enumerate() {
        let destination = if index < primary {
            &mut before
        } else {
            &mut after
        };
        if index != primary {
            destination.push_str(&part.formula);
        }
        if !short && !part.inline_label.is_empty() {
            destination.push(' ');
            destination.push_str(&part.inline_label);
        }
        if index + 1 < parts.len() {
            destination.push_str(" + ");
        }
    }
    InlineDamageLabelView {
        before,
        formula: parts[primary].formula.clone(),
        after,
    }
}
