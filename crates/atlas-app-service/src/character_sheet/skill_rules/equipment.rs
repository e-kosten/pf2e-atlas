use super::*;
use crate::character_sheet::{inventory, owned};
use atlas_foundry_model::generated::EquippedDataCarryType as Carry;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Activation {
    Active,
    Inactive,
    Unknown,
    // The export can corroborate a supported passive bonus for an invested
    // worn item in the main inventory. Container listings do not prove wear.
    ExportedInvestment,
}

#[derive(Clone, Copy)]
enum Usage {
    Worn { slot: bool },
    Held(i64),
    Carried,
}

pub(super) struct Equipment<'a> {
    pub(super) navigation: Option<SheetFactNavigationView>,
    state: inventory::PhysicalFacts<'a>,
    usage: Option<Usage>,
    invested_trait: bool,
    potential_invested: bool,
    positive_quantity: Option<bool>,
    imported: bool,
    nested: bool,
    worn: Option<bool>,
}

impl<'a> Equipment<'a> {
    pub(super) fn read(
        entry: &'a owned::Occurrence<'a>,
        owned: ItemSourceView<'a>,
        definition: ItemSourceView<'a>,
        imported: bool,
        containers: &HashMap<&str, (bool, Option<&str>)>,
        navigation: Option<SheetFactNavigationView>,
    ) -> Self {
        let mut state = inventory::physical(owned);
        if !imported {
            // Foundry prepares the effective carry state from all stowing ancestors.
            let mut parent = state.parent;
            for _ in 0..containers.len() {
                let Some(&(stowing, next)) = parent.and_then(|id| containers.get(id)) else {
                    break;
                };
                if stowing {
                    state.carry = Some(Carry::Stowed);
                    break;
                }
                parent = next;
            }
            if state.identification_omitted {
                state.identified = Some(true);
            }
        }
        let traits = owned
            .traits()
            .value()
            .or_else(|| definition.traits().value());
        let invested_trait = traits.is_some_and(|traits| traits.iter().any(|t| t == "invested"));
        let rune_invested = match owned {
            ItemSourceView::ArmorSource(item) => item
                .system
                .as_value()
                .and_then(|system| system.runes.as_value())
                .is_some_and(|runes| {
                    runes
                        .potency
                        .as_value()
                        .and_then(serde_json::Number::as_i64)
                        .unwrap_or(0)
                        > 0
                        || runes
                            .resilient
                            .as_value()
                            .and_then(serde_json::Number::as_i64)
                            .unwrap_or(0)
                            > 0
                }),
            _ => false,
        };
        let usage = match definition {
            ItemSourceView::ArmorSource(_) => Some(Usage::Worn { slot: true }),
            ItemSourceView::ShieldSource(_) => Some(Usage::Held(1)),
            _ => match definition.physical_usage().value() {
                Some("worn") => Some(Usage::Worn { slot: false }),
                Some(value) if value.starts_with("worn") => Some(Usage::Worn { slot: true }),
                Some(
                    "held-in-one-hand" | "held-in-one-plus-hands" | "held-in-one-or-two-hands",
                ) => Some(Usage::Held(1)),
                Some("held-in-two-hands") => Some(Usage::Held(2)),
                Some("carried" | "") => Some(Usage::Carried),
                _ => None,
            },
        };
        Self {
            navigation,
            nested: entry.parent.is_some() || state.parent.is_some(),
            state,
            usage,
            invested_trait: invested_trait || rune_invested,
            potential_invested: traits.is_none() && !rune_invested,
            positive_quantity: owned
                .item_quantity()
                .value()
                .and_then(serde_json::Number::as_i64)
                .map(|quantity| quantity > 0),
            imported,
            worn: entry.imported_worn,
        }
    }

    pub(super) fn physical_armor_worn(&self) -> Option<bool> {
        if self.positive_quantity == Some(false) {
            return Some(false);
        }
        self.worn.or_else(|| self.equipped())
    }

    pub(super) fn equipped(&self) -> Option<bool> {
        let state = self.state.equipped;
        let carry = self.state.carry;
        match self.usage? {
            Usage::Worn { slot } => match carry {
                Some(Carry::Worn) => {
                    if slot {
                        state?.in_slot.as_value().copied()
                    } else {
                        Some(true)
                    }
                }
                Some(_) => Some(false),
                None => self.worn,
            },
            Usage::Held(hands_required) => match carry {
                Some(Carry::Held) => state?
                    .hands_held
                    .as_value()?
                    .as_i64()
                    .map(|hands| hands >= hands_required),
                Some(_) => Some(false),
                None => None,
            },
            Usage::Carried => carry.map(|carry| carry != Carry::Dropped),
        }
    }

    pub(super) fn activation(
        &self,
        requires_equipped: &SourcePresence<bool>,
        requires_investment: &SourcePresence<bool>,
    ) -> Activation {
        use Activation::*;
        let carry = self.state.carry;
        if self.positive_quantity == Some(false) || carry == Some(Carry::Dropped) {
            return Inactive;
        }

        let Some(requires_equipped) = bool_field(requires_equipped, true) else {
            return Unknown;
        };
        let Some(requires_investment) = bool_field(requires_investment, requires_equipped) else {
            return Unknown;
        };
        let equipped = self.equipped();
        if requires_equipped && equipped == Some(false) {
            return Inactive;
        }
        let invested = self
            .state
            .equipped
            .and_then(|state| state.invested.as_value())
            .copied();
        if requires_investment && self.invested_trait {
            if invested == Some(false)
                || self.state.identified == Some(false)
                || carry == Some(Carry::Stowed)
            {
                return Inactive;
            }
            if self.imported
                && !self.nested
                && carry.is_none()
                && self.worn.is_none()
                && self.positive_quantity == Some(true)
                && invested == Some(true)
                && matches!(self.usage, Some(Usage::Worn { .. }))
            {
                return ExportedInvestment;
            }
            if invested != Some(true)
                || self.state.identified != Some(true)
                || (matches!(self.usage, Some(Usage::Worn { .. })) && equipped != Some(true))
            {
                return Unknown;
            }
        }
        if (requires_equipped && equipped != Some(true))
            || carry.is_none()
            || (requires_investment && self.potential_invested)
            || (self.imported && self.positive_quantity.is_none())
        {
            Unknown
        } else {
            Active
        }
    }
}

#[derive(Default)]
pub(super) enum Armor {
    #[default]
    None,
    PossibleZero,
    Unknown,
    Worn {
        label: String,
        penalty: i64,
        strength: i64,
        traits: Option<ArmorTraits>,
    },
}

pub(super) struct ArmorTraits {
    pub(super) flexible: bool,
    pub(super) noisy: bool,
}

impl Armor {
    pub(super) fn consider(
        &mut self,
        worn: Option<bool>,
        label: &str,
        armor: Option<ItemSourceView<'_>>,
    ) {
        if worn == Some(false) {
            return;
        }
        let armor = armor.filter(|item| matches!(item, ItemSourceView::ArmorSource(_)));
        let candidate = if let Some(armor) = armor {
            let penalty = armor.armor_check_penalty().value().and_then(|n| n.as_i64());
            let requirement = armor.armor_strength();
            let strength = requirement.value().and_then(|n| n.as_i64());
            if penalty == Some(0)
                || matches!(
                    requirement,
                    atlas_record::source_record::SourceFieldView::Null
                )
            {
                if worn == Some(true) {
                    Self::Worn {
                        label: label.into(),
                        penalty: 0,
                        strength: 0,
                        traits: None,
                    }
                } else {
                    Self::PossibleZero
                }
            } else if let (Some(true), Some(penalty), Some(strength)) = (worn, penalty, strength)
                && penalty < 0
            {
                Self::Worn {
                    label: label.into(),
                    penalty,
                    strength,
                    traits: armor.traits().value().map(|traits| ArmorTraits {
                        flexible: traits.iter().any(|t| t == "flexible"),
                        noisy: traits.iter().any(|t| t == "noisy"),
                    }),
                }
            } else {
                Self::Unknown
            }
        } else {
            Self::Unknown
        };
        *self = match (&*self, candidate) {
            (Self::None, candidate) => candidate,
            (
                Self::PossibleZero | Self::Worn { penalty: 0, .. },
                Self::PossibleZero | Self::Worn { penalty: 0, .. },
            ) => Self::PossibleZero,
            _ => Self::Unknown,
        };
    }
}
