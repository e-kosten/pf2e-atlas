//! Recheck the reviewed source roles and the exact automation that feeds a
//! particular decision. A broken archetype prompt leaves the class roster intact.
use super::super::single;
use super::{
    CATALOG, ContributionMember, FLAG, Input, ItemSourceView, Member, POOL, Pool, PsiRoster,
    Psychic, RuleInputs, SourceNodeView, SourcePresence, access, foundry_slug,
};
use crate::source_record::class_choices;
use atlas_foundry_model::{
    RuleSource, SourceValue,
    generated::{
        ChoiceSetPackQueryItemType as ItemType, FeatSystemSourceCategory as Category,
        ItemAlterationRule, JSONValue, PredicateStatement as Statement,
        SourceFromSchemaAELikeSchemaMode as Mode,
        SourceFromSchemaChoiceSetSchemaChoices as Choices,
        SourceFromSchemaItemAlterationSchemaProperty as Property,
    },
};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

const ARCHETYPE: &str = "feat:psychic-dedication";
const SELECTED: &str = "selected-psi-cantrip";
const SELECTED_SPELL: &str = "item:slug:{item|flags.system.rulesSelections.dedicationCantrip}";

pub(super) fn checked_input(rules: &RuleInputs<'_>, review: &'static Psychic) -> Option<Input> {
    let record = rules.record();
    let SourceNodeView::Item(ItemSourceView::FeatSource(feat)) =
        SourceNodeView::from(record.source())
    else {
        return None;
    };
    let system = feat.system.as_value()?;
    let (category, level, digest) = match review {
        Psychic::Dedication { description } => (Category::Class, 2, description),
        Psychic::Development { description, .. }
        | Psychic::ParallelBreakthrough { description } => (Category::Class, 6, description),
        Psychic::Mind { description, .. } | Psychic::ConsciousMind { description } => {
            (Category::Classfeature, 1, description)
        }
    };
    let text = access::description_text(record)?;
    if system.category.as_value()? != &category
        || access::feat_level(system)? != level
        || format!("{:x}", Sha256::digest(text)) != *digest
    {
        return None;
    }
    let traits = system.traits.as_value()?.value.as_value()?;
    match review {
        Psychic::ConsciousMind { .. } => {
            if !traits.iter().any(|t| t == "psychic")
                || rules.class_option()?.1 != "psychic-conscious-mind"
            {
                return None;
            }
            mind_choice(rules, false)?;
            Some(Input::ConsciousMind {
                description: text.into(),
            })
        }
        Psychic::ParallelBreakthrough { .. } => {
            if !traits.iter().any(|t| t == "psychic") {
                return None;
            }
            Some(Input::ParallelBreakthrough {
                selector: parallel_selector(rules)?,
            })
        }
        Psychic::Dedication { .. } => {
            if !["archetype", "dedication", "multiclass"]
                .iter()
                .all(|required| traits.iter().any(|t| t == required))
            {
                return None;
            }
            mind_choice(rules, true)?;
            Some(Input::Dedication)
        }
        Psychic::Development { dedication, .. } => {
            if !traits.iter().any(|t| t == "archetype") {
                return None;
            }
            Some(Input::Development {
                dedication,
                selector: cantrip_selector(rules, false)?,
            })
        }
        Psychic::Mind { roster, .. } => {
            let (tags, classes) = access::native_option(record)?;
            if !tags.iter().any(|t| t == "psychic-conscious-mind")
                || !classes.iter().any(|t| t == "psychic")
            {
                return None;
            }
            if !printed_roster(text, roster) {
                return None;
            }
            let dedication = cantrip_selector(rules, true).and_then(|prompt| {
                Some(Pool {
                    prompt,
                    entries: pool_members(rules, prompt, roster)?,
                })
            });
            Some(Input::Mind {
                name: feat.name.as_value()?.clone(),
                roster,
                dedication,
            })
        }
    }
}

fn printed_roster(text: &str, roster: &PsiRoster) -> bool {
    let ranks = [
        "1st", "2nd", "3rd", "4th", "5th", "6th", "7th", "8th", "9th",
    ];
    ranks
        .iter()
        .zip(&roster.repertoire)
        .all(|(rank, s)| text.contains(&format!("<li>{rank}: @UUID[{}]</li>", s.uuid())))
        && roster
            .standard
            .iter()
            .all(|s| text.contains(&format!("<p>@UUID[{}]</p>", s.uuid())))
        && [
            ("surface", &roster.surface),
            ("deeper", &roster.deeper),
            ("deepest", &roster.deepest),
        ]
        .iter()
        .all(|(role, s)| text.contains(&format!("<p>{role}: @UUID[{}]</p>", s.uuid())))
}

fn mind_choice(rules: &RuleInputs<'_>, archetype: bool) -> Option<()> {
    let (selector, choice) = rules.granted_choice("consciousMind")?;
    let Choices::ChoiceSetPackQuery(query) = choice.choices.as_value()? else {
        return None;
    };
    let [Statement::String(tag), rest @ ..] = query.filter.as_value()?.as_slice() else {
        return None;
    };
    let filter = if archetype {
        matches!(rest, [Statement::Negation(excluded)]
            if matches!(excluded.not.as_value(), Some(Statement::String(s)) if s == "item:tag:class-archetype")
            && excluded.additional_fields.fields().is_empty())
    } else {
        rest.is_empty()
    };
    if !filter
        || tag != "item:tag:psychic-conscious-mind"
        || !matches!(query.pack, SourcePresence::Missing)
        || !matches!(
            query.item_type,
            SourcePresence::Missing | SourcePresence::Value(ItemType::Feat)
        )
        || query.slugs_as_values.as_value() == Some(&true)
        || !query.additional_fields.fields().is_empty()
        || !matches!(choice.allowed_drops, SourcePresence::Missing)
        || !choice.additional_fields.fields().is_empty()
    {
        return None;
    }
    let mut grants = rules.indexed().filter_map(|(i, rule)| match rule {
        RuleSource::GrantItem(g)
            if g.uuid
                .as_value()
                .is_some_and(|u| u == "{item|flags.system.rulesSelections.consciousMind}") =>
        {
            Some((i, g))
        }
        _ => None,
    });
    let (index, grant) = grants.next()?;
    (grants.next().is_none()
        && index > selector
        && class_choices::unaltered_grant(grant)
        && grant.reevaluate_on_update.as_value() != Some(&true)
        && matches!(grant.spinoff, SourcePresence::Missing))
    .then_some(())
}

/// Both prompts use the same actor property and flag. Keep them separate by
/// checking the host and the local alteration that consumes the selection.
fn cantrip_selector(rules: &RuleInputs<'_>, on_mind: bool) -> Option<usize> {
    let (index, choice) = rules.prompt(FLAG)?;
    if !class_choices::pending_on_branch(choice)
        || !matches!(choice.choices.as_value()?, Choices::String(path) if path == POOL)
        || choice.roll_option.as_value()? != SELECTED
        || !matches!(choice.allowed_drops, SourcePresence::Missing)
        || !choice.additional_fields.fields().is_empty()
        || if on_mind {
            !matches!(choice.predicate.as_value()?.as_slice(), [Statement::String(s)] if s == ARCHETYPE)
        } else {
            !class_choices::pending_choice(choice) || rules.conflicting_write(index, POOL)
        }
    {
        return None;
    }
    let mut consumers = rules.indexed().filter_map(|(i, rule)| match rule {
        RuleSource::ItemAlteration(a)
            if a.predicate
                .as_value()?
                .iter()
                .any(|s| matches!(s, Statement::String(v) if v == SELECTED_SPELL)) =>
        {
            Some((i, a))
        }
        _ => None,
    });
    let (i, alteration) = consumers.next()?;
    let [
        Statement::String(feat),
        Statement::String(tradition),
        Statement::String(spell),
    ] = alteration.predicate.as_value()?.as_slice()
    else {
        return None;
    };
    (i > index
        && consumers.next().is_none()
        && feat == ARCHETYPE
        && tradition == "spellcasting:tradition:occult"
        && spell == SELECTED_SPELL
        && tag_alteration(alteration)?)
    .then_some(index)
}

fn tag_alteration(alteration: &ItemAlterationRule) -> Option<bool> {
    Some(
        alteration.item_type.as_value()? == &ItemType::Spell
            && alteration.property.as_value()? == &Property::OtherTags
            && alteration.mode.as_value()? == &Mode::Add
            && alteration.priority.as_value()?.as_u64()? == 19
            && matches!(alteration.value.as_value()?, JSONValue::String(s) if s == "psi-cantrip")
            && class_choices::unconditional(
                &alteration.ignored,
                &SourcePresence::Missing,
                &alteration.requires_equipped,
                &alteration.requires_investment,
            )
            && matches!(alteration.item_id, SourcePresence::Missing)
            && matches!(alteration.spinoff, SourcePresence::Missing)
            && alteration.additional_fields.fields().is_empty(),
    )
}

/// Foundry's broad trait branch includes deeper and deepest spells. Verify
/// its exact inputs here, then admit only the written standard/surface roles.
fn parallel_selector(rules: &RuleInputs<'_>) -> Option<usize> {
    let (index, choice) = rules.pending("spell")?;
    let Choices::ChoiceSetPackQuery(query) = choice.choices.as_value()? else {
        return None;
    };
    let [Statement::Disjunction(group)] = query.filter.as_value()?.as_slice() else {
        return None;
    };
    if !matches!(query.pack, SourcePresence::Missing)
        || query.item_type.as_value()? != &ItemType::Spell
        || !*query.slugs_as_values.as_value()?
        || !query.additional_fields.fields().is_empty()
        || !group.additional_fields.fields().is_empty()
        || !matches!(choice.allowed_drops, SourcePresence::Missing)
        || !choice.additional_fields.fields().is_empty()
    {
        return None;
    }
    let mut expected = BTreeSet::from(["item:trait:psychic".to_owned()]);
    for review in CATALOG.as_ref().ok()?.values() {
        if let Some(Psychic::Mind { roster, .. }) = &review.psychic {
            expected.extend(
                roster
                    .standard
                    .iter()
                    .map(|s| format!("item:slug:{}", foundry_slug(&s.name))),
            );
        }
    }
    for branch in group.or.as_value()? {
        if !matches!(branch, Statement::String(s) if expected.remove(s)) {
            return None;
        }
    }
    let mut consumers = rules.indexed().filter_map(|(i, rule)| match rule {
        RuleSource::ItemAlteration(a) if a.property.as_value()? == &Property::OtherTags => {
            Some((i, a))
        }
        _ => None,
    });
    let (i, alteration) = consumers.next()?;
    let [
        Statement::Disjunction(owners),
        Statement::String(tradition),
        Statement::String(spell),
    ] = alteration.predicate.as_value()?.as_slice()
    else {
        return None;
    };
    (expected.is_empty()
        && i > index
        && consumers.next().is_none()
        && tag_alteration(alteration)?
        && owners.additional_fields.fields().is_empty()
        && matches!(owners.or.as_value()?.as_slice(),
            [Statement::String(class), Statement::String(feat)] if class == "class:psychic" && feat == ARCHETYPE)
        && tradition == "spellcasting:tradition:occult"
        && spell == "item:slug:{item|flags.system.rulesSelections.spell}")
    .then_some(index)
}

fn pool_members(
    rules: &RuleInputs<'_>,
    prompt: usize,
    roster: &'static PsiRoster,
) -> Option<Vec<Member>> {
    let (index, writer) = rules.indexed().find_map(|(i, rule)| match rule {
        RuleSource::ActiveEffectLike(a) if a.path.as_value()? == POOL => Some((i, a)),
        _ => None,
    })?;
    let JSONValue::Object(SourceValue::Array(entries)) = writer.value.as_value()? else {
        return None;
    };
    if index >= prompt
        || rules.conflicting_write(index, POOL)
        || writer.mode.as_value()? != &Mode::Override
        || writer.priority.as_value()?.as_u64()? != 10
        || !matches!(writer.predicate.as_value()?.as_slice(), [Statement::String(s)] if s == ARCHETYPE)
        || !class_choices::unconditional(
            &writer.ignored,
            &SourcePresence::Missing,
            &writer.requires_equipped,
            &writer.requires_investment,
        )
        || writer.merge.as_value() == Some(&true)
        || !matches!(writer.phase, SourcePresence::Missing)
        || !matches!(writer.test_domains, SourcePresence::Missing)
        || !matches!(writer.spinoff, SourcePresence::Missing)
        || !writer.additional_fields.fields().is_empty()
        || entries.len() != roster.standard.len() + 1
    {
        return None;
    }
    let mut seen = BTreeSet::new();
    let mut members = Vec::new();
    for (i, value) in entries.iter().enumerate() {
        let SourceValue::Object(entry) = value else {
            return None;
        };
        let SourceValue::String(slug) = single(entry, "value")? else {
            return None;
        };
        let SourceValue::Array(predicate) = single(entry, "predicate")? else {
            return None;
        };
        if !seen.insert(slug)
            || entry.fields().len() != 3
            || !matches!(single(entry, "label")?, SourceValue::String(s) if !s.is_empty())
        {
            return None;
        }
        let (kind, source) = match predicate.as_slice() {
            [SourceValue::Object(negative)]
                if negative.fields().len() == 1
                    && matches!(single(negative, "not")?, SourceValue::String(v) if v == &format!("{SELECTED}:{slug}")) =>
            {
                (
                    ContributionMember::Standard,
                    roster
                        .standard
                        .iter()
                        .find(|s| foundry_slug(&s.name) == *slug)?,
                )
            }
            [SourceValue::String(feat)]
                if feat == "feat:psi-development"
                    && foundry_slug(&roster.surface.name) == *slug =>
            {
                (ContributionMember::Surface, &roster.surface)
            }
            _ => return None,
        };
        members.push(Member {
            source,
            field: format!("/system/rules/{index}/value/{i}/value"),
            kind,
        });
    }
    Some(members)
}
