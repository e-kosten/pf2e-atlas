//! Checked base-spell and casting-form facts for reference queries.

use atlas_foundry_model::{SourcePresence, generated::*};

use crate::source_record::SourceFieldView;

mod cast_actions;
pub use cast_actions::{CastAction, CastActions, merge_casting_time};

fn replace<T: Clone>(target: &mut SourcePresence<T>, patch: &SourcePresence<T>) {
    if !matches!(patch, SourcePresence::Missing) {
        *target = patch.clone();
    }
}

fn merge<T: Clone>(
    target: &mut SourcePresence<T>,
    patch: &SourcePresence<T>,
    apply: impl FnOnce(&mut T, &T),
) {
    match (target, patch) {
        (_, SourcePresence::Missing) => {}
        (SourcePresence::Value(target), SourcePresence::Value(patch)) => apply(target, patch),
        (target, patch) => *target = patch.clone(),
    }
}

pub fn merge_damage(
    target: &mut SourcePresence<SpellSystemSourceDamage>,
    patch: &SourcePresence<SpellSystemSourceDamage>,
) {
    merge(target, patch, |target, patch| {
        for (id, component) in &patch.entries {
            if let Some((_, target)) = target.entries.iter_mut().find(|(key, _)| key == id) {
                replace(&mut target.formula, &component.formula);
                replace(&mut target.r#type, &component.r#type);
                replace(&mut target.kinds, &component.kinds);
                replace(&mut target.category, &component.category);
                replace(&mut target.materials, &component.materials);
                replace(&mut target.apply_mod, &component.apply_mod);
            } else {
                target.entries.push((id.clone(), component.clone()));
            }
        }
    });
}

pub fn merge_defense(
    target: &mut SourcePresence<SpellDefenseSource>,
    patch: &SourcePresence<SpellDefenseSource>,
) {
    merge(target, patch, |target, patch| {
        merge(&mut target.save, &patch.save, |target, patch| {
            replace(&mut target.statistic, &patch.statistic);
            replace(&mut target.basic, &patch.basic);
        });
        merge(&mut target.passive, &patch.passive, |target, patch| {
            replace(&mut target.statistic, &patch.statistic);
        });
    });
}

#[derive(Clone, Copy)]
pub enum DurationKind {
    Fixed,
    Maximum,
    UntilNextTurn,
    UntilDailyPreparations,
    Instantaneous,
    Unlimited,
    Conditional,
    Unlisted,
}

impl DurationKind {
    pub const VALUES: &[&str] = &[
        "fixed",
        "maximum",
        "until_next_turn",
        "until_daily_preparations",
        "instantaneous",
        "unlimited",
        "conditional",
        "unlisted",
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Maximum => "maximum",
            Self::UntilNextTurn => "until_next_turn",
            Self::UntilDailyPreparations => "until_daily_preparations",
            Self::Instantaneous => "instantaneous",
            Self::Unlimited => "unlimited",
            Self::Conditional => "conditional",
            Self::Unlisted => "unlisted",
        }
    }
}

#[derive(Clone, Copy)]
pub struct SpellDuration {
    pub kind: DurationKind,
    pub seconds: Option<i64>,
    pub calendar: Option<(&'static str, i64)>,
}

impl SpellDuration {
    pub fn parse(text: &str) -> Self {
        let text = text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase();
        let named = match text.as_str() {
            "" => DurationKind::Unlisted,
            "instantaneous" => DurationKind::Instantaneous,
            "unlimited" => DurationKind::Unlimited,
            "until your next daily preparations"
            | "until the next time you make your daily preparations" => {
                DurationKind::UntilDailyPreparations
            }
            "until the start of your next turn"
            | "until the beginning of your next turn"
            | "until the end of your next turn"
            | "until the start of the target's next turn"
            | "until the end of the target's next turn" => DurationKind::UntilNextTurn,
            _ => DurationKind::Conditional,
        };
        let mut result = Self {
            kind: named,
            seconds: None,
            calendar: None,
        };
        let (bound, quantity) = text
            .strip_prefix("sustained up to ")
            .or_else(|| text.strip_prefix("up to "))
            .map_or((DurationKind::Fixed, text.as_str()), |text| {
                (DurationKind::Maximum, text)
            });
        let Some((amount, unit)) = quantity.split_once(' ') else {
            return result;
        };
        let Some(amount) = amount.parse::<i64>().ok().filter(|&amount| amount > 0) else {
            return result;
        };
        match unit {
            "month" | "months" => result.calendar = Some(("months", amount)),
            "year" | "years" => result.calendar = Some(("years", amount)),
            unit => {
                let Some(seconds) = elapsed_seconds(unit).and_then(|unit| amount.checked_mul(unit))
                else {
                    return result;
                };
                result.seconds = Some(seconds);
            }
        }
        result.kind = bound;
        result
    }
}

pub fn elapsed_seconds(unit: &str) -> Option<i64> {
    match unit {
        "round" | "rounds" => Some(6),
        "minute" | "minutes" => Some(60),
        "hour" | "hours" => Some(3600),
        "day" | "days" => Some(86400),
        "week" | "weeks" => Some(604800),
        _ => None,
    }
}

#[derive(Clone, Copy, Default)]
pub struct CastDefense {
    // Some(None) means the prepared field is known to be empty.
    save: Option<Option<SpellDefenseSourceSaveStatistic>>,
    passive: Option<Option<SpellDefenseSourcePassiveStatistic>>,
}

impl CastDefense {
    pub const VALUES: &[&str] = &["fortitude", "reflex", "will", "ac", "no_defense"];
    pub const SAVE_VALUES: &[&str] = &["fortitude", "reflex", "will", "no_save"];

    pub fn matches(self, value: &str) -> Option<bool> {
        use SpellDefenseSourceSaveStatistic::{Fortitude, Reflex, Will};
        match value {
            "ac" => self
                .passive
                .map(|passive| passive == Some(SpellDefenseSourcePassiveStatistic::Ac)),
            "fortitude" => self.save.map(|save| save == Some(Fortitude)),
            "reflex" => self.save.map(|save| save == Some(Reflex)),
            "will" => self.save.map(|save| save == Some(Will)),
            "no_save" => self.save.map(|save| save.is_none()),
            "no_defense" => match (self.save, self.passive) {
                (Some(Some(_)), _) | (_, Some(Some(_))) => Some(false),
                (Some(None), Some(None)) => Some(true),
                _ => None,
            },
            _ => None,
        }
    }
}

fn known_field<T: Copy>(view: SourceFieldView<'_, &T>) -> Option<Option<T>> {
    match view {
        SourceFieldView::Value(value) => Some(Some(*value)),
        SourceFieldView::Missing | SourceFieldView::Null => Some(None),
        _ => None,
    }
}

fn cast_defense(
    defense: &SourcePresence<SpellDefenseSource>,
    traits: SourceFieldView<'_, &ModularConfigTraits>,
) -> CastDefense {
    use SpellDefenseSourcePassiveStatistic as Passive;
    use SpellDefenseSourceSaveStatistic as Save;

    let defense = SourceFieldView::from(defense);
    let save = defense
        .and_then(|defense| SourceFieldView::from(&defense.save))
        .and_then(|save| SourceFieldView::from(&save.statistic));
    let passive = defense
        .and_then(|defense| SourceFieldView::from(&defense.passive))
        .and_then(|passive| SourceFieldView::from(&passive.statistic));
    let passive = match known_field(passive) {
        // Foundry prepareBaseData supplies AC for Attack spells with a nullish passive statistic.
        Some(None) => traits.value().map(|traits| {
            traits
                .iter()
                .any(|value| value == "attack")
                .then_some(Passive::Ac)
        }),
        Some(Some(Passive::Empty)) => Some(None),
        explicit => explicit,
    };
    CastDefense {
        save: known_field(save).map(|save| save.filter(|save| *save != Save::Empty)),
        passive,
    }
}

pub struct CastFacts {
    pub actions: CastActions,
    pub defense: CastDefense,
    pub damage: SourcePresence<SpellSystemSourceDamage>,
}

fn cast_facts(system: &SpellSystemSource, patch: Option<&SpellOverlaySystemPatch>) -> CastFacts {
    let mut defense = system.defense.clone();
    let mut damage = system.damage.clone();
    let mut traits = SourceFieldView::from(&system.traits)
        .and_then(|traits| SourceFieldView::from(&traits.value));
    if let Some(patch) = patch {
        merge_defense(&mut defense, &patch.defense);
        merge_damage(&mut damage, &patch.damage);
        match &patch.traits {
            SourcePresence::Missing => {}
            SourcePresence::Value(patch) if matches!(patch.value, SourcePresence::Missing) => {}
            _ => {
                traits = SourceFieldView::from(&patch.traits)
                    .and_then(|traits| SourceFieldView::from(&traits.value))
            }
        }
    }
    CastFacts {
        actions: CastActions::from_time(&system.time, patch.map(|patch| &patch.time)),
        defense: cast_defense(&defense, traits),
        damage,
    }
}

/// Visit base mechanics and the entry-level changes of each base-rank authored override.
/// An unavailable form is reported separately so established positive matches survive.
pub fn visit_cast_facts(
    system: &SpellSystemSource,
    mut visit: impl FnMut(Option<&str>, Option<CastFacts>),
) {
    visit(None, Some(cast_facts(system, None)));
    match &system.overlays {
        SourcePresence::Value(overlays) => {
            for (key, overlay) in &overlays.entries {
                let facts = if matches!(
                    overlay.overlay_type.as_value(),
                    Some(PatchSpellOverlayOverrideOverlayType::Override)
                ) {
                    overlay
                        .system
                        .as_value()
                        .map(|patch| cast_facts(system, Some(patch)))
                } else {
                    None
                };
                visit(Some(key), facts);
            }
        }
        SourcePresence::Missing | SourcePresence::Null => {}
        SourcePresence::Invalid(_) => visit(None, None),
    }
}
