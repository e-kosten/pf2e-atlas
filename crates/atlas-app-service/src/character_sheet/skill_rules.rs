mod equipment;
mod sources;

use super::{SheetFactRole, SheetFactView, fact_value, normalize_record_name, role_fact};
use atlas_app_model::SheetFactNavigationView;
use atlas_foundry_model::{
    SourcePresence,
    generated::{
        AdjustModifierRule, FlatModifierRule, JSONValue, PredicateStatement, RawModifierType,
        RollOptionRule, SourceFromSchemaAdjustModifierSchemaSelectors as Selectors,
        SourceFromSchemaRollOptionSchemaToggleable as Toggleable,
    },
};
use atlas_record::{
    source_content::{FormulaContext, evaluate_modifier_formula},
    source_record::ItemSourceView,
};
use equipment::{Activation, Armor};
use std::collections::BTreeMap;

pub(super) use sources::collect;

#[derive(Default)]
pub(super) struct Rules {
    modifiers: Vec<Modifier>,
    armor: Armor,
    armor_options: Vec<RollOptionRule>,
    armor_adjustments: Vec<AdjustModifierRule>,
}

struct Modifier {
    rule: Box<FlatModifierRule>,
    kind: RawModifierType,
    source: String,
    navigation: Option<SheetFactNavigationView>,
    slug: String,
    activation: Activation,
    equipment_use_unverified: bool,
    value: Option<i64>,
    order: usize,
}

impl Modifier {
    fn outranks(&self, other: &Self) -> bool {
        (
            self.value.map(i64::unsigned_abs),
            std::cmp::Reverse(self.order),
        ) > (
            other.value.map(i64::unsigned_abs),
            std::cmp::Reverse(other.order),
        )
    }
}

pub(super) struct Skill<'a> {
    pub(super) slug: &'a str,
    pub(super) attribute: usize,
    pub(super) rank: i64,
    pub(super) lore: bool,
}

impl Skill<'_> {
    fn matches(&self, selector: &str) -> bool {
        let attr = ["str", "dex", "con", "int", "wis", "cha"][self.attribute];
        matches!(selector, "all" | "check" | "skill-check")
            || (self.lore && selector == "lore-skill-check")
            || self.slug == selector
            || selector.strip_suffix("-check") == Some(self.slug)
            || selector.strip_suffix("-based") == Some(attr)
            || selector.strip_suffix("-skill-check") == Some(attr)
    }

    fn predicate(&self, predicates: &SourcePresence<Vec<PredicateStatement>>) -> Applicability {
        predicate(predicates, &|option| self.option(option))
    }

    fn option(&self, option: &str) -> Option<bool> {
        if option == "attack" {
            return Some(false);
        }
        let expected = match option.strip_prefix("proficiency:")? {
            "untrained" => 0,
            "trained" => 2,
            "expert" => 4,
            "master" => 6,
            "legendary" => 8,
            _ => return None,
        };
        Some(expected == self.rank)
    }
}

#[derive(Default)]
pub(super) struct Modifiers<'a> {
    pub(super) proficiency: Option<i64>,
    pub(super) proficiency_source: Option<&'a str>,
    item_bonus: Option<(&'a str, i64)>,
    item_penalty: Option<(&'a str, i64)>,
    armor_penalty: Option<(&'a str, i64)>,
    unresolved: Vec<Unresolved<'a>>,
}

struct Unresolved<'a> {
    source: &'a str,
    reason: &'static str,
    navigation: Option<&'a SheetFactNavigationView>,
}

pub(super) struct Total {
    pub(super) value: i64,
    pub(super) subtotal: bool,
}

impl<'a> Modifiers<'a> {
    fn apply(&mut self, modifier: &'a Modifier) {
        let Some(value) = modifier.value else { return };
        let attributed = (modifier.source.as_str(), value);
        match modifier.kind {
            RawModifierType::Proficiency if self.proficiency.is_some_and(|base| value > base) => {
                self.proficiency = Some(value);
                self.proficiency_source = Some(&modifier.source);
            }
            RawModifierType::Item if value > self.item_bonus.map_or(0, |(_, bonus)| bonus) => {
                self.item_bonus = Some(attributed);
            }
            RawModifierType::Item
                if value < self.item_penalty.map_or(0, |(_, penalty)| penalty) =>
            {
                self.item_penalty = Some(attributed);
            }
            _ => {}
        }
    }

    fn stacked_value(&self) -> i128 {
        i128::from(self.proficiency.unwrap_or_default())
            + i128::from(self.item_bonus.map_or(0, |(_, value)| value))
            + i128::from(self.item_penalty.map_or(0, |(_, value)| value))
    }

    pub(super) fn total(&self, base: i64) -> Option<Total> {
        let total = [self.item_bonus, self.item_penalty, self.armor_penalty]
            .into_iter()
            .flatten()
            .try_fold(base, |total, (_, value)| total.checked_add(value))?;
        Some(Total {
            value: total,
            subtotal: !self.unresolved.is_empty(),
        })
    }

    pub(super) fn contributions(&self) -> Vec<SheetFactView> {
        let mut facts = Vec::new();
        for (label, contribution) in [
            ("Item bonus", self.item_bonus),
            ("Item penalty", self.item_penalty),
            ("Armor check penalty", self.armor_penalty),
        ] {
            if let Some((source, value)) = contribution {
                let mut fact = fact_value(label, format!("{value:+}"));
                fact.note = Some(source.to_owned());
                facts.push(fact);
            }
        }
        facts
    }

    pub(super) fn uncertainties(&self) -> impl Iterator<Item = SheetFactView> + '_ {
        self.unresolved.iter().map(|issue| {
            let mut fact = role_fact(SheetFactRole::State, issue.reason, issue.source);
            fact.navigation = issue.navigation.cloned();
            fact
        })
    }

    fn add_uncertainty(
        &mut self,
        source: &'a str,
        reason: &'static str,
        navigation: Option<&'a SheetFactNavigationView>,
    ) {
        if let Some(existing) = self
            .unresolved
            .iter_mut()
            .find(|issue| issue.source == source && issue.reason == reason)
        {
            // A shared visible name can only link if all its sources agree.
            if existing.navigation != navigation {
                existing.navigation = None;
            }
        } else {
            self.unresolved.push(Unresolved {
                source,
                reason,
                navigation,
            });
        }
    }
}

impl Rules {
    pub(super) fn evaluate(
        &self,
        skill: Skill<'_>,
        base_proficiency: Option<i64>,
        strength: Option<i64>,
        exported_item_bonus: Option<i64>,
    ) -> Modifiers<'_> {
        let mut result = Modifiers {
            proficiency: base_proficiency,
            ..Default::default()
        };
        let mut eligible = BTreeMap::<&str, &Modifier>::new();
        let mut unresolved = Vec::new();
        let matching = self.modifiers.iter().filter(|modifier| {
            selector_matches(&modifier.rule.selector, |selector| skill.matches(selector))
                && skill.predicate(&modifier.rule.predicate) == Applicability::Applies
        });
        let corroborated_count = matching
            .clone()
            .filter(|modifier| {
                modifier.kind == RawModifierType::Item
                    && modifier.value.is_some()
                    && modifier.value == exported_item_bonus
                    && modifier.activation != Activation::Inactive
            })
            .count();

        for modifier in matching {
            let confirmed_export = modifier.activation == Activation::ExportedInvestment
                && modifier.kind == RawModifierType::Item
                && modifier.value.is_some_and(|value| value > 0)
                && modifier.value == exported_item_bonus
                && corroborated_count == 1;
            match (modifier.activation, modifier.value) {
                (Activation::Inactive, _) => {}
                (Activation::Active, Some(_)) => add_modifier(&mut eligible, modifier),
                (_, Some(_)) if confirmed_export => add_modifier(&mut eligible, modifier),
                _ => unresolved.push(modifier),
            }
        }
        for modifier in eligible.values() {
            result.apply(modifier);
        }
        for modifier in unresolved {
            let material = match (
                eligible.get(modifier.slug.as_str()),
                modifier.kind,
                modifier.value,
            ) {
                (_, _, None) => true,
                (Some(winner), _, _) if !modifier.outranks(winner) => false,
                (Some(_), _, _) => {
                    let mut alternative = Modifiers {
                        proficiency: base_proficiency,
                        ..Default::default()
                    };
                    for other in eligible
                        .values()
                        .filter(|other| other.slug != modifier.slug)
                    {
                        alternative.apply(other);
                    }
                    alternative.apply(modifier);
                    result.stacked_value() != alternative.stacked_value()
                }
                (None, RawModifierType::Proficiency, Some(value)) => {
                    result.proficiency.is_some_and(|base| value > base)
                }
                (None, RawModifierType::Item, Some(value)) => {
                    value > result.item_bonus.map_or(0, |(_, v)| v)
                        || value < result.item_penalty.map_or(0, |(_, v)| v)
                }
                _ => false,
            };
            let reason = if modifier.activation == Activation::Active {
                "Modifier value unverified"
            } else if modifier.equipment_use_unverified {
                "Atlas couldn’t verify whether the character had equipped"
            } else {
                "Atlas couldn’t verify the bonus from"
            };
            if material {
                result.add_uncertainty(
                    &modifier.source,
                    reason,
                    if modifier.activation == Activation::Active {
                        None
                    } else {
                        modifier.navigation.as_ref()
                    },
                );
            }
        }
        self.armor_adjustment(&skill, strength, &mut result);
        result
    }

    fn armor_adjustment<'a>(
        &'a self,
        skill: &Skill<'_>,
        strength: Option<i64>,
        result: &mut Modifiers<'a>,
    ) {
        if skill.attribute > 1 {
            return;
        }
        let ignore_penalty = self.armor_option(skill, "armor:ignore-check-penalty");
        if ignore_penalty == Some(true) {
            return;
        }
        let (label, penalty, required, traits) = match &self.armor {
            Armor::None | Armor::PossibleZero => return,
            Armor::Unknown => {
                result.add_uncertainty("Worn armor", "Armor check penalty unverified", None);
                return;
            }
            Armor::Worn {
                label,
                penalty,
                strength,
                traits,
            } => (label, *penalty, *strength, traits.as_ref()),
        };
        if penalty == 0 {
            return;
        }
        let meets_strength = strength.map(|strength| strength >= required);
        let flexible = traits.map(|traits| traits.flexible);
        let noisy = traits.map(|traits| traits.noisy);
        let applies = match skill.slug {
            "acrobatics" | "athletics" => not(any([meets_strength, flexible])),
            "stealth" => any([
                not(meets_strength),
                all([
                    noisy,
                    not(self.armor_option(skill, "armor:ignore-noisy-penalty")),
                ]),
            ]),
            _ => not(meets_strength),
        };
        if applies == Some(false) {
            return;
        }
        let adjusting = self.armor_adjustments.iter().any(|rule| {
            if !rule
                .selector
                .as_value()
                .is_some_and(|selector| skill.matches(selector))
                && !selector_matches(&rule.selectors, |selector| skill.matches(selector))
            {
                return false;
            }
            predicate(&rule.predicate, &|option| match option {
                "armor:trait:noisy" => noisy,
                "armor:trait:flexible" => flexible,
                "armor:strength-requirement-met" => meets_strength,
                _ => skill.option(option),
            })
            .ordinary_check()
                != Some(false)
        });
        if applies != Some(true) || adjusting || ignore_penalty.is_none() {
            result.add_uncertainty(label, "Armor check penalty unverified", None);
        } else {
            result.armor_penalty = Some((label, penalty));
        }
    }

    fn armor_option(&self, skill: &Skill<'_>, option: &str) -> Option<bool> {
        any(self
            .armor_options
            .iter()
            .filter(|rule| {
                rule.option.as_value().is_some_and(|value| value == option)
                    && rule
                        .domain
                        .as_value()
                        .is_none_or(|domain| skill.matches(domain))
            })
            .map(|rule| {
                let applies = skill.predicate(&rule.predicate).ordinary_check();
                if applies == Some(false) {
                    return applies;
                }
                if !matches!(
                    rule.toggleable,
                    SourcePresence::Missing | SourcePresence::Value(Toggleable::Boolean(false))
                ) || !matches!(rule.suboptions, SourcePresence::Missing)
                    || !matches!(rule.disabled_if, SourcePresence::Missing)
                {
                    return None;
                }
                match &rule.value {
                    SourcePresence::Missing | SourcePresence::Value(JSONValue::Boolean(true)) => {
                        applies
                    }
                    SourcePresence::Value(JSONValue::Boolean(false)) => Some(false),
                    _ => None,
                }
            }))
    }
}

fn add_modifier<'a>(eligible: &mut BTreeMap<&'a str, &'a Modifier>, modifier: &'a Modifier) {
    eligible
        .entry(&modifier.slug)
        .and_modify(|old| {
            if modifier.outranks(old) {
                *old = modifier;
            }
        })
        .or_insert(modifier);
}

fn selector_matches(selectors: &SourcePresence<Selectors>, matches: impl Fn(&str) -> bool) -> bool {
    match selectors.as_value() {
        Some(Selectors::String(selector)) => matches(selector),
        Some(Selectors::Array(selectors)) => selectors.iter().any(|selector| matches(selector)),
        None => false,
    }
}

fn bool_field(field: &SourcePresence<bool>, default: bool) -> Option<bool> {
    match field {
        SourcePresence::Missing | SourcePresence::Null => Some(default),
        SourcePresence::Value(value) => Some(*value),
        SourcePresence::Invalid(_) => None,
    }
}

fn number(field: &SourcePresence<JSONValue>, context: &FormulaContext) -> Option<i64> {
    match field.as_value()? {
        JSONValue::Number(value) => value.as_i64(),
        JSONValue::String(formula) => evaluate_modifier_formula(formula, context),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Applicability {
    Applies,
    DoesNotApply,
    RequiresCheckContext,
    Unknown,
}

impl Applicability {
    fn ordinary_check(self) -> Option<bool> {
        match self {
            Self::Applies => Some(true),
            Self::DoesNotApply | Self::RequiresCheckContext => Some(false),
            Self::Unknown => None,
        }
    }

    fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::DoesNotApply, _) | (_, Self::DoesNotApply) => Self::DoesNotApply,
            (Self::RequiresCheckContext, _) | (_, Self::RequiresCheckContext) => {
                Self::RequiresCheckContext
            }
            (Self::Unknown, _) | (_, Self::Unknown) => Self::Unknown,
            _ => Self::Applies,
        }
    }

    fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::Applies, _) | (_, Self::Applies) => Self::Applies,
            (Self::Unknown, _) | (_, Self::Unknown) => Self::Unknown,
            (Self::RequiresCheckContext, _) | (_, Self::RequiresCheckContext) => {
                Self::RequiresCheckContext
            }
            _ => Self::DoesNotApply,
        }
    }

    fn negate(self) -> Self {
        match self {
            Self::Applies => Self::DoesNotApply,
            Self::DoesNotApply => Self::Applies,
            unresolved => unresolved,
        }
    }
}

fn predicate(
    terms: &SourcePresence<Vec<PredicateStatement>>,
    fact: &impl Fn(&str) -> Option<bool>,
) -> Applicability {
    match terms {
        SourcePresence::Missing => Applicability::Applies,
        SourcePresence::Value(terms) => terms
            .iter()
            .map(|term| statement(term, fact))
            .fold(Applicability::Applies, Applicability::and),
        _ => Applicability::Unknown,
    }
}

fn statement(term: &PredicateStatement, fact: &impl Fn(&str) -> Option<bool>) -> Applicability {
    match term {
        PredicateStatement::String(option) => match fact(option) {
            Some(true) => Applicability::Applies,
            Some(false) => Applicability::DoesNotApply,
            None if option.starts_with("action:") || option.starts_with("target:") => {
                Applicability::RequiresCheckContext
            }
            None => Applicability::Unknown,
        },
        PredicateStatement::Negation(value) if value.additional_fields.fields().is_empty() => {
            value.not.as_value().map_or(Applicability::Unknown, |term| {
                statement(term, fact).negate()
            })
        }
        PredicateStatement::Conjunction(value) if value.additional_fields.fields().is_empty() => {
            value
                .and
                .as_value()
                .map_or(Applicability::Unknown, |terms| {
                    terms
                        .iter()
                        .map(|term| statement(term, fact))
                        .fold(Applicability::Applies, Applicability::and)
                })
        }
        PredicateStatement::Disjunction(value) if value.additional_fields.fields().is_empty() => {
            value.or.as_value().map_or(Applicability::Unknown, |terms| {
                terms
                    .iter()
                    .map(|term| statement(term, fact))
                    .fold(Applicability::DoesNotApply, Applicability::or)
            })
        }
        _ => Applicability::Unknown,
    }
}

fn all(values: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
    let mut result = Some(true);
    for value in values {
        match value {
            Some(false) => return Some(false),
            None => result = None,
            Some(true) => {}
        }
    }
    result
}

fn not(value: Option<bool>) -> Option<bool> {
    value.map(|value| !value)
}

fn any(values: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
    not(all(values.into_iter().map(not)))
}

#[cfg(test)]
mod tests;
