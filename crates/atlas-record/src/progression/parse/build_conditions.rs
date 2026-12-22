use super::super::{
    BuildCondition, CharacterRequirement, ConditionReference, CountRequirement, DivineFont,
    DivineRequirement, Element, MagaambyanBranch, SelectionRequirement, Werecreature,
};
use super::{
    ClassChoice, ClauseParser, Expression, Fragment, Operator, Qualification, normalize_title,
};
use crate::progression::EntryTest;
use atlas_domain::TraitKey;
use atlas_domain::{Movement as Speed, Sanctification, Size};
use atlas_foundry_model::generated::{Language, SenseConstructorParamsType as Sense};

impl ClauseParser<'_> {
    pub(super) fn build_condition(&self, fragment: Fragment<'_>) -> Option<Expression> {
        let text = normalize_title(fragment.text);
        if let Some(selection) = self.selection(&text) {
            return Some(leaf(BuildCondition::Selection(selection), fragment.text));
        }
        if ClassChoice::for_requirement(&text, self.owner_class_traits).is_some_and(|choice| {
            matches!(
                choice.selector,
                super::super::class_choice::Selector::Necromancer(_)
            )
        }) {
            return Some(
                self.class_choice(fragment, None)
                    .unwrap_or_else(|| self.unresolved()),
            );
        }
        self.divine(fragment, &text)
            .or_else(|| self.character(fragment, &text))
    }

    fn selection(&self, text: &str) -> Option<SelectionRequirement> {
        if text == "you have a versatile heritage" {
            return Some(SelectionRequirement::VersatileHeritage);
        }
        if let Some(count) = match text {
            "exactly one kinetic element" => Some(CountRequirement::Exactly { count: 1 }),
            "two or more kinetic elements" => Some(CountRequirement::AtLeast { count: 2 }),
            _ => None,
        } && self
            .owner_class_traits
            .iter()
            .any(|tag| tag == "kineticist")
        {
            return Some(SelectionRequirement::KineticElementCount { count });
        }
        match self.owner_archetype? {
            "werecreature" => Some(SelectionRequirement::Werecreature {
                werecreature_type: match text {
                    "werebat" => Werecreature::Werebat,
                    "werebear" => Werecreature::Werebear,
                    "wereboar" => Werecreature::Wereboar,
                    "werecrocodile" => Werecreature::Werecrocodile,
                    "weremoose" => Werecreature::Weremoose,
                    "wererat" => Werecreature::Wererat,
                    "wereshark" => Werecreature::Wereshark,
                    "weretiger" => Werecreature::Weretiger,
                    "werewolf" => Werecreature::Werewolf,
                    _ => return None,
                },
            }),
            "elementalist" => {
                let element = match text.strip_suffix(" is in your elemental philosophy")? {
                    "air" => Element::Air,
                    "earth" => Element::Earth,
                    "fire" => Element::Fire,
                    "metal" => Element::Metal,
                    "water" => Element::Water,
                    "wood" => Element::Wood,
                    _ => return None,
                };
                Some(SelectionRequirement::ElementalPhilosophy {
                    element,
                    accepted_philosophies: element.philosophies().to_vec(),
                })
            }
            "magaambyan-attendant" => Some(SelectionRequirement::MagaambyanAffiliation {
                branch: match text.strip_suffix(" affiliation")? {
                    "cascade bearers" => MagaambyanBranch::CascadeBearers,
                    "emerald boughs" => MagaambyanBranch::EmeraldBoughs,
                    "rain scribes" | "rain-scribes" => MagaambyanBranch::RainScribes,
                    "tempest-sun mages" => MagaambyanBranch::TempestSunMages,
                    "uzunjati" => MagaambyanBranch::Uzunjati,
                    _ => return None,
                },
            }),
            _ => None,
        }
    }

    fn divine(&self, fragment: Fragment<'_>, text: &str) -> Option<Expression> {
        use DivineFont::{Harm, Heal};
        use DivineRequirement as D;
        use Sanctification::{Holy, Unholy};

        let condition = match text {
            "you follow a deity" | "worshipper of a specific deity" => D::FollowsADeity,
            "can't have a patron deity" => D::NoPatronDeity,
            "healing font" => D::HasFont { font: Heal },
            "harmful font" => D::HasFont { font: Harm },
            "harmful font or healing font" => {
                return self.conditions(
                    fragment,
                    Operator::Or,
                    [
                        (
                            "harmful font",
                            BuildCondition::Divine(D::HasFont { font: Harm }),
                        ),
                        (
                            "healing font",
                            BuildCondition::Divine(D::HasFont { font: Heal }),
                        ),
                    ],
                );
            }
            "deity that allows clerics to have both fonts" => D::DeityOffersBothFonts,
            "deity who grants harm divine font" => D::DeityOffersFont { font: Harm },
            "deity who grants heal divine font"
            | "worship a deity with a divine font that grants heal" => {
                D::DeityOffersFont { font: Heal }
            }
            "must worship a deity that lists \"holy\" or \"unholy\" in their sanctification" => {
                D::DeityListsSanctification
            }
            "holy" => D::IsSanctified {
                sanctification: Holy,
            },
            "unholy" | "you are unholy" => D::IsSanctified {
                sanctification: Unholy,
            },
            "holy or unholy" | "holy or unholy trait" => {
                return self.conditions(
                    fragment,
                    Operator::Or,
                    [
                        (
                            "holy",
                            BuildCondition::Divine(D::IsSanctified {
                                sanctification: Holy,
                            }),
                        ),
                        (
                            "unholy",
                            BuildCondition::Divine(D::IsSanctified {
                                sanctification: Unholy,
                            }),
                        ),
                    ],
                );
            }
            "you aren't holy" | "you are not holy" | "you do not have the holy trait" => {
                D::LacksSanctification {
                    sanctification: Holy,
                }
            }
            "you aren't unholy" => D::LacksSanctification {
                sanctification: Unholy,
            },
            "you are not sanctified with the holy or unholy trait" => D::NeitherSanctification,
            "deity is achaekek" => {
                return Some(
                    self.named_deity(fragment, "achaekek", |deity| D::SelectedDeity { deity }),
                );
            }
            "you worship milani" => {
                return Some(self.named_deity(fragment, "milani", |deity| D::Worships { deity }));
            }
            "not a worshipper of walkena" => {
                return Some(self.named_deity(fragment, "walkena", |reference| {
                    D::DoesNotWorship {
                        deity: reference.record_key,
                    }
                }));
            }
            "worshipper of torag or angradd" => {
                let children = ["torag", "angradd"]
                    .into_iter()
                    .map(|name| {
                        let (deity, span) = self.deity_reference(fragment, name)?;
                        let label =
                            format!("Worshipper of {}", name_fragment(fragment, name)?.text);
                        Some(referenced_leaf(
                            BuildCondition::Divine(D::Worships { deity }),
                            &label,
                            Some(span),
                        ))
                    })
                    .collect::<Option<Vec<_>>>();
                return Some(
                    children
                        .map(|children| Operator::Or.group(children))
                        .unwrap_or_else(|| self.unresolved()),
                );
            }
            _ => {
                let name = text.strip_prefix("worshipper of ")?;
                if !matches!(name, "droskar" | "kabriri" | "lamashtu" | "zon-kuthon") {
                    return None;
                }
                return Some(self.named_deity(fragment, name, |deity| D::Worships { deity }));
            }
        };
        Some(leaf(BuildCondition::Divine(condition), fragment.text))
    }

    fn named_deity(
        &self,
        clause: Fragment<'_>,
        name: &str,
        requirement: impl FnOnce(ConditionReference) -> DivineRequirement,
    ) -> Expression {
        self.deity_reference(clause, name)
            .map(|(reference, span)| {
                referenced_leaf(
                    BuildCondition::Divine(requirement(reference)),
                    clause.text,
                    Some(span),
                )
            })
            .unwrap_or_else(|| self.unresolved())
    }

    pub(super) fn deity_reference(
        &self,
        clause: Fragment<'_>,
        name: &str,
    ) -> Option<(ConditionReference, crate::progression::TextRange)> {
        let fragment = name_fragment(clause, name)?;
        if self.has_reviewed_mapping(fragment) {
            return None;
        }
        let candidate = self.index.resolve(name, Qualification::Family("deity"))?;
        (candidate.key.pack().as_str() == "deities").then(|| {
            (
                ConditionReference {
                    record_key: candidate.key.clone(),
                },
                fragment.range(),
            )
        })
    }

    fn character(&self, fragment: Fragment<'_>, text: &str) -> Option<Expression> {
        use CharacterRequirement as C;

        let condition = match text {
            "low-light vision" => C::Sense {
                sense: super::catalog_key(Sense::LowLightVision)?,
            },
            "darkvision" => C::Sense {
                sense: super::catalog_key(Sense::Darkvision)?,
            },
            "low-light vision or scent" => {
                return self.character_alternatives(
                    fragment,
                    [
                        (
                            "low-light vision",
                            C::Sense {
                                sense: super::catalog_key(Sense::LowLightVision)?,
                            },
                        ),
                        (
                            "scent",
                            C::Sense {
                                sense: super::catalog_key(Sense::Scent)?,
                            },
                        ),
                    ],
                );
            }
            "medium size" => C::Size { size: Size::Medium },
            "tiny size" => C::Size { size: Size::Tiny },
            "medium or small size" => {
                return self.character_alternatives(
                    fragment,
                    [
                        ("medium", C::Size { size: Size::Medium }),
                        ("small size", C::Size { size: Size::Small }),
                    ],
                );
            }
            "you have a swim speed" => C::HasSpeed {
                movement: Speed::Swim,
            },
            "you don't have a swim speed" => C::LacksSpeed {
                movement: Speed::Swim,
            },
            "fly speed of at least 20 feet" => C::MinimumSpeed {
                movement: Speed::Fly,
                feet: 20,
            },
            "you speak at least three languages" => C::LanguageCount { minimum: 3 },
            "you speak muan" => C::Language {
                language: super::catalog_key(Language::Muan)?,
            },
            "ancient osiriani and sphinx languages" => {
                return self.conditions(
                    fragment,
                    Operator::And,
                    [
                        (
                            "ancient osiriani",
                            BuildCondition::Character(C::Language {
                                language: super::catalog_key(Language::AncientOsiriani)?,
                            }),
                        ),
                        (
                            "sphinx",
                            BuildCondition::Character(C::Language {
                                language: super::catalog_key(Language::Sphinx)?,
                            }),
                        ),
                    ],
                );
            }
            "erutaki or jotun language" => {
                return self.character_alternatives(
                    fragment,
                    [
                        (
                            "erutaki",
                            C::Language {
                                language: super::catalog_key(Language::Erutaki)?,
                            },
                        ),
                        (
                            "jotun",
                            C::Language {
                                language: super::catalog_key(Language::Jotun)?,
                            },
                        ),
                    ],
                );
            }
            "class granting no more hit points per level than 8 + your constitution modifier" => {
                C::MaximumBaseClassHpPerLevel { hit_points: 8 }
            }
            "class granting no more hit points per level than 10 + your constitution modifier" => {
                C::MaximumBaseClassHpPerLevel { hit_points: 10 }
            }
            "ardande trait, plant trait, or wood trait" => {
                return self.character_alternatives(
                    fragment,
                    [
                        (
                            "ardande trait",
                            C::Trait {
                                trait_key: TraitKey::new("ardande").ok()?,
                            },
                        ),
                        (
                            "plant trait",
                            C::Trait {
                                trait_key: TraitKey::new("plant").ok()?,
                            },
                        ),
                        (
                            "wood trait",
                            C::Trait {
                                trait_key: TraitKey::new("wood").ok()?,
                            },
                        ),
                    ],
                );
            }
            _ => return None,
        };
        Some(leaf(BuildCondition::Character(condition), fragment.text))
    }

    fn character_alternatives<const N: usize>(
        &self,
        clause: Fragment<'_>,
        alternatives: [(&str, CharacterRequirement); N],
    ) -> Option<Expression> {
        self.conditions(
            clause,
            Operator::Or,
            alternatives.map(|(name, fact)| (name, BuildCondition::Character(fact))),
        )
    }

    fn conditions<const N: usize>(
        &self,
        clause: Fragment<'_>,
        operator: Operator,
        facts: [(&str, BuildCondition); N],
    ) -> Option<Expression> {
        let children = facts
            .into_iter()
            .map(|(written, fact)| {
                let operand = name_fragment(clause, written)?;
                if self.has_reviewed_mapping(operand) {
                    return None;
                }
                // The shared noun is written only once at the end of these groups.
                let suffix = match &fact {
                    BuildCondition::Character(CharacterRequirement::Language { .. }) => " language",
                    BuildCondition::Character(CharacterRequirement::Size { .. })
                        if !written.ends_with(" size") =>
                    {
                        " size"
                    }
                    _ => "",
                };
                Some(leaf(fact, &format!("{}{suffix}", operand.text)))
            })
            .collect::<Option<Vec<_>>>();
        Some(
            children
                .map(|children| operator.group(children))
                .unwrap_or_else(|| self.unresolved()),
        )
    }
}

pub(super) fn leaf(condition: BuildCondition, label: &str) -> Expression {
    referenced_leaf(condition, label, None)
}

pub(super) fn referenced_leaf(
    condition: BuildCondition,
    label: &str,
    name_range: Option<crate::progression::TextRange>,
) -> Expression {
    Expression::Test(EntryTest::BuildCondition {
        name_range: name_range.filter(|_| condition.referenced_record().is_some()),
        condition,
        label: label.to_owned(),
    })
}

/// These spellings are ASCII and matched only inside a recognized full clause.
pub(super) fn name_fragment<'a>(clause: Fragment<'a>, written: &str) -> Option<Fragment<'a>> {
    let start = clause.text.to_ascii_lowercase().find(written)?;
    Some(clause.sub(start, start + written.len()))
}
