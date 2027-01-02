//! A permanent choice may be made by more than one provider. Each
//! provider must agree on the effect of every answer.
use super::*;
use crate::progression::RuleInputs;
use atlas_foundry_model::{
    RuleSource,
    generated::{SourceFromSchemaChoiceSetSchemaChoices as Choices, StringOrNumberOrObject},
};

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Prompt {
    flag: String,
    options: BTreeMap<String, SpellTradition>,
}

/// The two resolved description links are in the same order as the
/// ChoiceSet. SpellTarget also verifies the slug against each answer.
pub(super) fn font(rules: &RuleInputs<'_>) -> Option<Vec<(atlas_domain::DivineFont, GuardTest)>> {
    use atlas_domain::DivineFont;
    use atlas_foundry_model::generated::{PredicateInput, PredicateStatement};
    let (producer, prompt) = rules.prompt("divineFont")?;
    let Choices::Array(entries) = prompt.choices.as_value()? else {
        return None;
    };
    if entries.len() != 2 {
        return None;
    }
    entries
        .iter()
        .enumerate()
        .map(|(option, entry)| {
            let StringOrNumberOrObject::String(value) = entry.value.as_value()? else {
                return None;
            };
            let PredicateInput::Array(atoms) = entry.predicate.as_value()? else {
                return None;
            };
            let [PredicateStatement::String(atom)] = atoms.as_slice() else {
                return None;
            };
            let font = [DivineFont::Heal, DivineFont::Harm][option];
            if value != font.as_str() || *atom != format!("deity:primary:font:{value}") {
                return None;
            }
            Some((
                font,
                GuardTest::Choice {
                    producer,
                    option,
                    value: value.clone(),
                    label_token: entry.label.as_value().cloned(),
                    label: None,
                    parent: None,
                },
            ))
        })
        .collect()
}

pub(super) fn prompt(rules: &RuleInputs<'_>, flag: &str) -> Option<Prompt> {
    let mut prompts = rules.indexed().filter_map(|(_, rule)| match rule {
        RuleSource::ChoiceSet(choice) if choice.roll_option.as_value()?.as_str() == flag => {
            Some(choice)
        }
        _ => None,
    });
    let Choices::Array(entries) = prompts.next()?.choices.as_value()? else {
        return None;
    };
    let mut options = BTreeMap::new();
    for entry in entries {
        let StringOrNumberOrObject::String(value) = entry.value.as_value()? else {
            return None;
        };
        let tradition = match entry.label.as_value()?.strip_prefix("PF2E.Trait")? {
            "Divine" => SpellTradition::Divine,
            "Primal" => SpellTradition::Primal,
            "Arcane" => SpellTradition::Arcane,
            "Occult" => SpellTradition::Occult,
            _ => return None,
        };
        if options.insert(value.clone(), tradition).is_some() {
            return None;
        }
    }
    (prompts.next().is_none() && options.len() > 1).then(|| Prompt {
        flag: flag.into(),
        options,
    })
}

pub(super) fn upgrade(rules: &RuleInputs<'_>) -> Result<Option<(String, Vec<String>)>, ()> {
    let mut choices = rules.indexed().filter_map(|(_, rule)| match rule {
        RuleSource::ChoiceSet(choice) => Some(choice),
        _ => None,
    });
    let Some(prompt) = choices.next() else {
        return Ok(None);
    };
    let flag = prompt.flag.as_value().ok_or(())?;
    if choices.next().is_some() || rules.prompt(flag).is_none() {
        return Err(());
    }
    let Choices::Array(entries) = prompt.choices.as_value().ok_or(())? else {
        return Err(());
    };
    let values = entries
        .iter()
        .map(|entry| match entry.value.as_value() {
            Some(StringOrNumberOrObject::String(v)) => Ok(v.clone()),
            _ => Err(()),
        })
        .collect::<Result<_, _>>()?;
    Ok(Some((flag.clone(), values)))
}

/// Only clauses in a reviewed, digest-checked source are considered. No
/// member is inferred from the spell’s own (possibly multiple) traditions.
pub(super) fn clauses(text: &str) -> Vec<String> {
    let mut branches = Vec::new();
    for clause in text.to_ascii_lowercase().split("if you're a ").skip(1) {
        if let Some((name, body)) = clause.split_once(',') {
            branches.extend(std::iter::repeat_n(
                name.to_owned(),
                body.matches("@uuid[compendium.pf2e.spells-srd.item.")
                    .count(),
            ));
        }
    }
    branches
}

pub(super) fn bind(row: &mut SourceRule, prompts: &BTreeMap<RecordKey, Prompt>) -> bool {
    let Some(prompt) = row.branch_providers.first().and_then(|k| prompts.get(k)) else {
        return false;
    };
    if row.branch.as_ref() != Some(&prompt.flag)
        || !row
            .branch_providers
            .iter()
            .all(|k| prompts.get(k) == Some(prompt))
        || row.resolved.spells.len() != row.branches.len()
        || !prompt.options.keys().all(|v| row.branches.contains(v))
        || row.requirement.is_some()
        || !row.overrides.is_empty()
    {
        return false;
    }
    for (i, branch) in row.branches.iter().enumerate() {
        let Some(&tradition) = prompt.options.get(branch) else {
            return false;
        };
        row.overrides.push(MemberTerms {
            position: i + 1,
            level: None,
            cast_rank: None,
            requirement: None,
            tradition: Some(tradition),
        });
    }
    true
}
