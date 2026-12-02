use super::{
    content_field, damage, fact, fact_string, known_value, line, list_text, number, number_text,
    optional_number, optional_text, text, unavailable,
};
use crate::commands::record::args::TerminalDetail;
use atlas_app_model::{
    ActorActivityKindView, ActorActivityView, ActorPresentationView, EmbeddedReadingEntryView,
    FactView, IwrEntryView, NumberFactView,
};
use atlas_domain::QueryFieldState;

pub(in crate::commands::record) fn render(
    out: &mut String,
    actor: &ActorPresentationView,
    hazard: Option<&atlas_app_model::HazardPresentationView>,
    reading: &[EmbeddedReadingEntryView],
    width: super::TerminalLayout,
    detail: TerminalDetail,
) -> Result<(), String> {
    defenses(out, actor, hazard);
    optional_text(out, "Size", &actor.size);
    number(out, "Perception", &actor.perception, true, "");
    optional_text(out, "Perception details", &actor.perception_details);
    fact(out, "Senses", &actor.senses, |senses| {
        if senses.is_empty() {
            return String::new();
        }
        senses
            .iter()
            .map(|sense| {
                let mut parts = vec![fact_string(&sense.sense, |value| value.label.clone())];
                if sense.acuity.state != QueryFieldState::Missing {
                    parts.push(fact_string(&sense.acuity, Clone::clone));
                }
                if sense.range_feet.state != QueryFieldState::Missing {
                    parts.push(number_text(&sense.range_feet, false, " feet"));
                }
                parts.join(" ")
            })
            .collect::<Vec<_>>()
            .join(", ")
    });
    fact(out, "Languages", &actor.languages, |v| list_text(v));
    optional_text(out, "Language details", &actor.language_details);
    if let Some(abilities) = collection(out, "Ability modifiers", &actor.abilities) {
        line(
            out,
            abilities
                .iter()
                .map(|v| format!("{} {}", v.label, number_text(&v.modifier, true, "")))
                .collect::<Vec<_>>()
                .join("; "),
        );
    }
    if let Some(skills) = collection(out, "Skills", &actor.skills) {
        for skill in skills {
            let mut summary = format!(
                "{}: {}",
                skill.label,
                number_text(&skill.modifier, true, "")
            );
            if let Some(conditional) = &skill.conditional.value {
                for value in conditional {
                    summary.push_str(&format!(
                        "; {} {}",
                        number_text(&value.modifier, true, ""),
                        fact_string(&value.label, Clone::clone)
                    ));
                }
            } else if !matches!(
                skill.conditional.state,
                QueryFieldState::Missing | QueryFieldState::NotApplicable | QueryFieldState::Value
            ) {
                summary.push_str(&format!(
                    "; conditional modifiers {}",
                    unavailable(skill.conditional.state)
                ));
            }
            line(out, summary);
            optional_text(out, "  Context", &skill.note);
            if let Some(conditional) = &skill.conditional.value {
                for value in conditional {
                    if detail == TerminalDetail::Full
                        || value.qualification.state == QueryFieldState::Invalid
                    {
                        optional_text(out, "  Condition details", &value.qualification);
                    }
                }
            }
        }
    }
    line(out, "");
    line(out, "");
    optional_text(out, "Movement details", &actor.movement_details);
    if actor.land_speed.state == QueryFieldState::NotApplicable
        && actor.movement.value.as_ref().is_some_and(Vec::is_empty)
    {
        line(out, "No speed listed");
    } else {
        optional_number(out, "Speed", &actor.land_speed, false, " feet");
    }
    if let Some(movements) = collection(out, "Other speeds", &actor.movement) {
        for movement in movements {
            line(
                out,
                format!(
                    "Speed ({}): {}",
                    fact_string(&movement.movement_type, Clone::clone),
                    number_text(&movement.feet, false, " feet")
                ),
            );
        }
    }
    optional_number(out, "Ritual DC", &actor.ritual_difficulty_class, false, "");
    let Some(activities) = collection(out, "Owned entries", &actor.activities) else {
        return Ok(());
    };
    for (kind, heading) in [
        (ActorActivityKindView::Strike, "Strikes"),
        (ActorActivityKindView::Ability, "Abilities"),
        (ActorActivityKindView::CastingEntry, "Spellcasting"),
        (ActorActivityKindView::Lore, "Lore"),
        (ActorActivityKindView::Gear, "Gear"),
        (ActorActivityKindView::Other, "Other embedded entries"),
    ] {
        if detail == TerminalDetail::Full && kind != ActorActivityKindView::Ability {
            continue;
        }
        if kind == ActorActivityKindView::CastingEntry {
            spellcasting(out, activities, true);
            continue;
        }
        let group = activities
            .iter()
            .filter(|v| v.kind == kind)
            .collect::<Vec<_>>();
        if group.is_empty() {
            continue;
        }
        line(out, format!("\n{heading}"));
        for activity in group {
            line(out, "");
            activity_facts(out, activity, true);
            if let Some(entry) = reading
                .iter()
                .find(|entry| entry.navigation == activity.navigation)
            {
                super::render_prerequisites(out, &entry.content, width)?;
                for field in entry.content.iter().filter(|f| f.role != "prerequisite") {
                    content_field(out, field, width, field.role != "description")?;
                }
            }
        }
    }
    Ok(())
}

pub(in crate::commands::record) fn defenses(
    out: &mut String,
    actor: &ActorPresentationView,
    hazard: Option<&atlas_app_model::HazardPresentationView>,
) {
    if hazard.is_none_or(|h| h.defense_block.value != Some(false)) {
        defense(
            out,
            "AC",
            &actor.armor_class,
            &actor.defense_notes.armor_class,
            false,
        );
        defense(
            out,
            "HP",
            &actor.maximum_hp,
            &actor.defense_notes.hit_points,
            false,
        );
        if let Some(hazard) = hazard {
            optional_number(out, "Broken Threshold", &hazard.broken_threshold, false, "");
            number(out, "Hardness", &hazard.hardness, false, "");
        } else {
            optional_number(out, "Hardness", &actor.hardness, false, "");
        }
    } else {
        line(out, "No primary defenses.");
        optional_text(out, "AC details", &actor.defense_notes.armor_class);
        optional_text(out, "HP details", &actor.defense_notes.hit_points);
    }
    if hazard.is_none_or(|h| h.show_saves) {
        defense(
            out,
            "Fortitude",
            &actor.saves.fortitude,
            &actor.defense_notes.fortitude,
            true,
        );
        defense(
            out,
            "Reflex",
            &actor.saves.reflex,
            &actor.defense_notes.reflex,
            true,
        );
        defense(
            out,
            "Will",
            &actor.saves.will,
            &actor.defense_notes.will,
            true,
        );
    } else {
        line(out, "No saving throws.");
        optional_text(out, "Fortitude details", &actor.defense_notes.fortitude);
        optional_text(out, "Reflex details", &actor.defense_notes.reflex);
        optional_text(out, "Will details", &actor.defense_notes.will);
    }
    optional_text(out, "All saves", &actor.defense_notes.all_saves);
    iwr(out, "Immunities", &actor.immunities);
    iwr(out, "Weaknesses", &actor.weaknesses);
    iwr(out, "Resistances", &actor.resistances);
}

pub(in crate::commands::record) fn activity_facts(
    out: &mut String,
    activity: &ActorActivityView,
    show_identity: bool,
) {
    if let Some(effect) = &activity.spell_effect {
        super::effect::statistics(out, effect);
    }
    if activity
        .first_level_only
        .as_ref()
        .is_some_and(|value| value.value == Some(true))
    {
        line(out, "Selection: At 1st level only");
    }
    if show_identity {
        line(
            out,
            format!(
                "{}{}",
                activity.title,
                activity
                    .action_cost
                    .value
                    .as_ref()
                    .map(|v| format!(" — {}", v.label))
                    .or_else(|| activity.usage.as_ref().map(|v| format!(" — {v}")))
                    .unwrap_or_default()
            ),
        );
        if !activity.traits.is_empty() {
            line(
                out,
                format!(
                    "  Traits: {}",
                    activity
                        .traits
                        .iter()
                        .map(|v| v.label.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            );
        }
    } else if let Some(usage) = &activity.usage {
        line(out, format!("Usage: {usage}"));
    }
    if let Some(duration) = known_value(&activity.effect_duration) {
        text(out, "Duration", &duration.duration);
        if known_value(&duration.sustained) != Some(&false) {
            fact(out, "Sustained", &duration.sustained, |_| "Yes".into());
        }
        optional_text(out, "Expires", &duration.expiry);
    } else {
        fact(out, "Duration", &activity.effect_duration, |_| {
            String::new()
        });
    }
    if !matches!(
        activity.frequency.state,
        QueryFieldState::Missing | QueryFieldState::NotApplicable
    ) {
        fact(out, "Frequency", &activity.frequency, |frequency| {
            format!(
                "{} per {}",
                number_text(&frequency.maximum, false, ""),
                fact_string(&frequency.interval, Clone::clone)
            )
        });
    }
    if activity.action_cost.state != atlas_domain::QueryFieldState::NotApplicable
        && (!show_identity || activity.action_cost.state != QueryFieldState::Value)
    {
        fact(out, "Action cost", &activity.action_cost, |v| {
            v.label.clone()
        });
    }
    let attack_label = if activity.kind == ActorActivityKindView::CastingEntry {
        "  Spell attack"
    } else {
        "  Attack"
    };
    optional_number(out, attack_label, &activity.attack, true, "");
    if let Some(range) = &activity.strike_range.value {
        optional_number(out, "  Range increment", &range.increment, false, " feet");
        optional_number(out, "  Maximum range", &range.maximum, false, " feet");
    } else if activity.strike_range.state == QueryFieldState::Invalid {
        fact(out, "  Range", &activity.strike_range, |_| String::new());
    }
    optional_number(out, "  DC", &activity.difficulty_class, false, "");
    optional_number(out, "  Lore modifier", &activity.lore_modifier, true, "");
    optional_text(out, "  Tradition", &activity.casting_tradition);
    optional_text(out, "  Preparation", &activity.preparation);
    optional_number(out, "  Focus capacity", &activity.focus_capacity, false, "");
    if activity.kind == ActorActivityKindView::Strike
        || !matches!(
            activity.damage.state,
            QueryFieldState::Missing | QueryFieldState::NotApplicable
        )
    {
        damage(out, &activity.damage);
    }
    if !matches!(
        activity.strike_effects.state,
        QueryFieldState::Missing | QueryFieldState::NotApplicable
    ) {
        fact(
            out,
            "  Attack effects",
            &activity.strike_effects,
            |effects| {
                effects
                    .iter()
                    .map(|effect| fact_string(&effect.name, Clone::clone))
                    .collect::<Vec<_>>()
                    .join(", ")
            },
        );
    }
    if !matches!(
        activity.self_effect.state,
        QueryFieldState::Missing | QueryFieldState::NotApplicable
    ) {
        fact(out, "  Self effect", &activity.self_effect, |effect| {
            let name = fact_string(&effect.name, Clone::clone);
            if effect.navigation.is_some() {
                name
            } else {
                format!("{name} (reference unavailable)")
            }
        });
    }
    optional_number(out, "  Rank", &activity.base_rank, false, "");
    optional_number(out, "  Cast rank", &activity.authored_cast_rank, false, "");
    if let Some(context) = &activity.casting_context {
        line(out, format!("Spellcasting for {}", context.parent_title));
        if let Some(spells) = &context.spells.value {
            spell_roster(out, spells.iter());
        } else {
            fact(out, "Associated spells", &context.spells, |_| String::new());
        }
    }
    for note in &activity.notes {
        line(out, format!("  {}: {}", note.label, note.reason));
    }
}

pub(in crate::commands::record) fn spellcasting(
    out: &mut String,
    activities: &[ActorActivityView],
    heading: bool,
) {
    let entries = activities
        .iter()
        .filter(|a| a.kind == ActorActivityKindView::CastingEntry)
        .collect::<Vec<_>>();
    if heading && !entries.is_empty() {
        line(out, "\nSpellcasting");
    }
    for entry in &entries {
        line(out, "");
        activity_facts(out, entry, true);
        spell_roster(
            out,
            activities.iter().filter(|spell| {
                spell.kind == ActorActivityKindView::Spell
                    && spell.casting_entry.as_ref() == Some(&entry.navigation)
            }),
        );
    }
    let unassociated = activities
        .iter()
        .filter(|spell| {
            spell.kind == ActorActivityKindView::Spell
                && !entries
                    .iter()
                    .any(|entry| spell.casting_entry.as_ref() == Some(&entry.navigation))
        })
        .collect::<Vec<_>>();
    if !unassociated.is_empty() {
        line(out, "\nSpells");
        spell_roster(out, unassociated.into_iter());
    }
}

fn spell_roster<'a>(out: &mut String, spells: impl Iterator<Item = &'a ActorActivityView>) {
    let mut ranks = std::collections::BTreeMap::<(i64, String), Vec<&str>>::new();
    for spell in spells {
        if spell.casting_ranks.is_empty() {
            ranks
                .entry((i64::MAX, "Rank unavailable".into()))
                .or_default()
                .push(&spell.title);
        }
        for rank in &spell.casting_ranks {
            let cantrip = spell.traits.iter().any(|t| t.value == "cantrip");
            let label = if cantrip {
                format!("Cantrips (rank {rank})")
            } else {
                format!("Rank {rank}")
            };
            ranks
                .entry((if cantrip { 0 } else { i64::from(*rank) }, label))
                .or_default()
                .push(&spell.title);
        }
    }
    for ((_, rank), titles) in ranks {
        line(out, format!("  {rank}: {}", titles.join(", ")));
    }
}

fn collection<'a, T>(
    out: &mut String,
    label: &str,
    value: &'a FactView<Vec<T>>,
) -> Option<&'a [T]> {
    if let Some(values) = known_value(value) {
        if values.is_empty() {
            return None;
        }
        Some(values)
    } else {
        if value.state != QueryFieldState::NotApplicable {
            line(out, format!("{label}: {}", unavailable(value.state)));
        }
        None
    }
}

pub(super) fn iwr(out: &mut String, label: &str, value: &FactView<Vec<IwrEntryView>>) {
    fact(out, label, value, |entries| {
        if entries.is_empty() {
            return String::new();
        }
        entries
            .iter()
            .map(|entry| {
                let mut value = fact_string(&entry.damage_type, |value| value.label.clone());
                if entry.magnitude.state != QueryFieldState::NotApplicable {
                    value.push_str(&format!(" {}", number_text(&entry.magnitude, false, "")));
                }
                for (label, qualifiers) in [
                    ("except", &entry.exceptions),
                    ("double against", &entry.double_against),
                ] {
                    if qualifiers.state == QueryFieldState::Value {
                        if let Some(values) = &qualifiers.value
                            && !values.is_empty()
                        {
                            value.push_str(&format!(" ({label} {})", values.join(", ")));
                        }
                    } else if !matches!(
                        qualifiers.state,
                        QueryFieldState::Missing | QueryFieldState::NotApplicable
                    ) {
                        value.push_str(&format!(" ({label} {})", unavailable(qualifiers.state)));
                    }
                }
                value
            })
            .collect::<Vec<_>>()
            .join("; ")
    });
}

fn defense(
    out: &mut String,
    label: &str,
    value: &NumberFactView,
    qualifier: &FactView<String>,
    signed: bool,
) {
    if value.state == QueryFieldState::NotApplicable {
        optional_text(out, &format!("{label} details"), qualifier);
        return;
    }
    let detail = match qualifier.state {
        QueryFieldState::Missing | QueryFieldState::NotApplicable => String::new(),
        _ => fact_string(qualifier, Clone::clone),
    };
    let number = number_text(value, signed, "");
    if detail.trim().is_empty() {
        line(out, format!("{label}: {number}"));
    } else {
        line(out, format!("{label}: {number} {detail}"));
    }
}
