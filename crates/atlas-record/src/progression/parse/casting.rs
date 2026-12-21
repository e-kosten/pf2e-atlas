use crate::progression::{CastingEvidence, EntryConditionExt, EntryTest};
mod qualified;

use super::super::{CastingRequirement, NamedSpellAccess, SpellQualification};
use super::{ClauseParser, Expression, Fragment, Operator, normalize_title};
use std::collections::BTreeSet;

use super::super::title::CAST_PREFIX;

impl ClauseParser<'_> {
    pub(super) fn casting(
        &self,
        fragment: Fragment<'_>,
        group: Option<&(Operator, Vec<Fragment<'_>>)>,
    ) -> Option<Expression> {
        if self.has_reviewed_mapping(fragment)
            || fragment
                .text
                .contains(['<', '>', '@', '[', ']', '{', '}', '(', ')', ';'])
        {
            return None;
        }
        if let Some(atom) = self.casting_atom(fragment) {
            return Some(atom);
        }
        let (operator, parts) = group?;
        if parts.iter().any(|part| self.has_reviewed_mapping(*part)) {
            return None;
        }
        self.shared_casting_prefix(parts)
            .or_else(|| {
                if *operator != Operator::Or {
                    return None;
                }
                let [first, second] = parts.as_slice() else {
                    return None;
                };
                match (self.casting_atom(*first), self.casting_atom(*second)) {
                    (Some(cast), None) => {
                        // A bare name after a casting prefix belongs to the shared spell list.
                        Some(vec![cast, super::attribute_minimum(second.text)?])
                    }
                    (None, Some(cast)) => Some(vec![self.casting_alternative(*first)?, cast]),
                    _ => None,
                }
            })
            .map(|children| operator.group(children))
    }

    fn casting_alternative(&self, fragment: Fragment<'_>) -> Option<Expression> {
        self.atom(fragment).filter(|atom| {
            matches!(
                atom,
                Expression::Test(EntryTest::Record { .. })
                    | Expression::Test(EntryTest::AttributeMinimum { .. })
            )
        })
    }

    fn shared_casting_prefix(&self, parts: &[Fragment<'_>]) -> Option<Vec<Expression>> {
        let (first, rest) = parts.split_first()?;
        let name = strip_prefix(*first, CAST_PREFIX)?;
        let mut seen = BTreeSet::new();
        std::iter::once((*first, name))
            .chain(rest.iter().map(|part| (*part, *part)))
            .map(|(operand, name)| {
                let spell = self.named_spell(operand, name, None)?;
                let (key, _) = spell.linked_record()?;
                seen.insert(key.clone()).then_some(spell)
            })
            .collect()
    }

    fn casting_atom(&self, operand: Fragment<'_>) -> Option<Expression> {
        use CastingRequirement::*;
        let requirement = match normalize_title(operand.text).as_str() {
            "focus pool" | "you have a focus pool" => FocusPool,
            "ability to cast spells from spell slots"
            | "ability to cast spells from slots"
            | "able to cast spells using spell slots" => SpellSlots,
            "ability to cast spells" | "able to cast spells" | "you're able to cast spells" => {
                Spells
            }
            "ability to cast focus spells" => FocusSpells,
            "spellcasting class feature" | "you have a spellcasting class feature" => {
                SpellcastingClassFeature
            }
            _ => {
                if let Some(name) = strip_prefix(operand, "ability to cast the ")
                    .or_else(|| strip_prefix(operand, "you can cast the "))
                    .and_then(|tail| strip_suffix(tail, " cantrip"))
                {
                    return self.named_spell(operand, name, Some(SpellQualification::Cantrip));
                }
                if let Some(name) = strip_suffix(operand, " focus spell") {
                    return self.named_spell(operand, name, Some(SpellQualification::Focus));
                }
                let name = strip_prefix(operand, CAST_PREFIX)?;
                return self.named_spell(operand, name, None);
            }
        };
        Some(Expression::Test(EntryTest::Casting {
            requirement,
            evidence: CastingEvidence::Standard,
        }))
    }

    fn named_spell(
        &self,
        operand: Fragment<'_>,
        name: Fragment<'_>,
        qualification: Option<SpellQualification>,
    ) -> Option<Expression> {
        self.resolved_spell(operand, name, qualification, None, None)
    }

    pub(super) fn resolved_spell(
        &self,
        operand: Fragment<'_>,
        name: Fragment<'_>,
        qualification: Option<SpellQualification>,
        access: Option<NamedSpellAccess>,
        label: Option<String>,
    ) -> Option<Expression> {
        let mapping = self.alias(name.text);
        let candidate = self
            .index
            .resolve_spell(mapping, name.text, qualification)?;
        let label = label.or_else(|| mapping.map(|_| operand.text.to_owned()));
        (&candidate.key != self.owner).then(|| {
            Expression::Test(EntryTest::Casting {
                requirement: CastingRequirement::NamedSpell {
                    record_key: candidate.key.clone(),
                    qualification,
                    access,
                },
                evidence: CastingEvidence::NamedSpell {
                    name: candidate.name.clone(),
                    operand_range: operand.range(),
                    text_range: name.range(),
                    label,
                },
            })
        })
    }
}

fn strip_prefix<'a>(fragment: Fragment<'a>, prefix: &str) -> Option<Fragment<'a>> {
    fragment
        .text
        .get(..prefix.len())?
        .eq_ignore_ascii_case(prefix)
        .then(|| fragment.sub(prefix.len(), fragment.text.len()))
}

fn strip_suffix<'a>(fragment: Fragment<'a>, suffix: &str) -> Option<Fragment<'a>> {
    let end = fragment.text.len().checked_sub(suffix.len())?;
    fragment
        .text
        .get(end..)?
        .eq_ignore_ascii_case(suffix)
        .then(|| fragment.sub(0, end))
}
