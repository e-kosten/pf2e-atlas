use super::{
    ClauseParser, Expression, Fragment, Operator, ProficiencyRank, ProficiencySubject,
    Qualification,
    build_conditions::{leaf, name_fragment},
    normalize_title, rank_requirement,
};
use crate::progression::{
    AttackScope, BuildCondition, BuildFact, ChampionReactionEffect, CharacterRequirement,
    CountRequirement, CountedBuildFacts, DivineRequirement, SelectedClassOption, UnarmedAttack,
};
use atlas_domain::BuildCapability;
use atlas_domain::TraitKey;
use atlas_foundry_model::generated::{
    FeatSystemSourceCategory, LabeledSpeedType as Speed, PhysicalSystemSourceSize as Size,
    SenseConstructorParamsType,
};

const ALLY_RESISTANCE: &str = "champion's reaction that grants an ally resistance to an enemy's damage (including the grandeur, justice, liberation, and redemption causes)";
const EXTRA_STRIKE_DAMAGE: &str = "champion's reaction that grants extra damage with your strikes (including the desecration, iniquity, and obedience causes)";
const ZEAL_ROUTE: &str = "blessed counterstrike feat or retributive strike reaction, ";

impl ClauseParser<'_> {
    pub(super) fn remaining_build_facts(&self, clause: Fragment<'_>) -> Option<Expression> {
        use BuildFact as Fact;
        use ChampionReactionEffect::{AllyResistanceToEnemyDamage, ExtraStrikeDamage};
        use CountedBuildFacts as Subjects;
        use UnarmedAttack::*;

        let text = normalize_title(clause.text);
        let fact = match text.as_str() {
            "claw unarmed attack" => attack(AttackScope::Build, &[Claw]),
            "fangs unarmed attack" => attack(AttackScope::Build, &[Fangs]),
            "jaws unarmed attack" => attack(AttackScope::Build, &[Jaws]),
            "tusks unarmed attack" => attack(AttackScope::Build, &[Tusk]),
            "nagaji venomous spit unarmed attack" => {
                attack(AttackScope::Build, &[NagajiVenomousSpit])
            }
            "you possess a strike from a nagaji heritage or ancestry feat that deals poison damage" => {
                BuildFact::Capability(BuildCapability::PoisonStrikeFromNagajiHeritageOrFeat {})
            }
            "quillcoat shisk or quill unarmed attack" => {
                return Some(Operator::Or.group(vec![
                    self.qualified_record(clause, "quillcoat shisk", "Quillcoat Shisk", "heritage"),
                    fact_leaf(
                        attack(AttackScope::Build, &[Quill]),
                        name_fragment(clause, "quill unarmed attack")?.text,
                    ),
                ]));
            }
            "permanent unarmed claw or talon attack (such as one granted by your ancestry or a graft)" => {
                attack(AttackScope::Permanent, &[Claw, Talon])
            }
            "unarmed attack with your tongue" => attack(AttackScope::Build, &[Tongue]),
            "unarmed attack with your tail" => attack(AttackScope::Build, &[Tail]),
            "you are not immune to diseases or poisons" => {
                BuildFact::Capability(BuildCapability::LacksDiseaseAndPoisonImmunity {})
            }
            "you have permanent wings (such as from an ancestry or graft)" => {
                BuildFact::Capability(BuildCapability::PermanentWings {})
            }
            "you're not a fey" => Fact::LacksTraits {
                traits: trait_keys(["fey"])?,
            },
            "can't be an aberration, undead, or unholy" => Fact::LacksTraits {
                traits: trait_keys(["aberration", "undead", "unholy"])?,
            },
            "you can't already use the rage action" => Fact::LacksAction {
                action: self
                    .index
                    .unique_title("Rage", |c| {
                        c.key.pack().as_str() == "actionspf2e" && c.family == "action"
                    })?
                    .key
                    .clone(),
            },
            "ability to communicate with some type of animals (such as bats or arthropods)" => {
                BuildFact::Capability(BuildCapability::SpeakWithAnimalType {})
            }
            "animal empathy or the ability to speak with a type of animal"
                if self.owner_archetype == Some("wild-mimic") =>
            {
                return self.animal_empathy(clause);
            }
            "advanced alchemy" if self.owner_has("alchemist") => {
                BuildFact::Capability(BuildCapability::AdvancedAlchemy {})
            }
            "acute scent or scent" if self.owner_has("barbarian") => {
                return Some(Operator::Or.group(vec![
                    self.qualified_record(clause, "acute scent", "Acute Scent", "feat"),
                    leaf(
                        BuildCondition::Character(CharacterRequirement::Sense {
                            sense: SenseConstructorParamsType::Scent,
                        }),
                        "scent",
                    ),
                ]));
            }
            "an instinct that allows you to change your additional damage from rage to a different damage type"
                if self.owner_has("barbarian") =>
            {
                BuildFact::Capability(BuildCapability::RageDamageTypeChangesWithInstinct {})
            }
            "champion's reaction" if self.owner_has("champion") => {
                BuildFact::Capability(BuildCapability::ChampionReaction {
                    effect: ChampionReactionEffect::Any,
                })
            }
            ALLY_RESISTANCE if self.owner_has("champion") => {
                BuildFact::Capability(BuildCapability::ChampionReaction {
                    effect: AllyResistanceToEnemyDamage,
                })
            }
            EXTRA_STRIKE_DAMAGE if self.owner_has("champion") => {
                BuildFact::Capability(BuildCapability::ChampionReaction {
                    effect: ExtraStrikeDamage,
                })
            }
            _ if self.owner_has("champion")
                && text.strip_prefix(ZEAL_ROUTE) == Some(ALLY_RESISTANCE) =>
            {
                return self.zeal(clause);
            }
            "deity with a simple or unarmed attack favored weapon" => {
                BuildFact::Capability(BuildCapability::DeityFavoredWeaponIsSimpleOrUnarmed {})
            }
            "trained with your deity's favored weapon" => {
                BuildFact::Capability(BuildCapability::DeityFavoredWeaponProficiency {
                    minimum: ProficiencyRank::Trained,
                })
            }
            "expert in your deity's favoured weapon" => {
                BuildFact::Capability(BuildCapability::DeityFavoredWeaponProficiency {
                    minimum: ProficiencyRank::Expert,
                })
            }
            "master in religion or your deity's divine skill" => {
                return Some(Operator::Or.group(vec![
                    rank_requirement(
                        ProficiencyRank::Master,
                        ProficiencySubject::Skill {
                            name: "Religion".into(),
                        },
                    ),
                    fact_leaf(
                        BuildFact::Capability(BuildCapability::DeityDivineSkillProficiency {
                            minimum: ProficiencyRank::Master,
                        }),
                        "master in your deity's divine skill",
                    ),
                ]));
            }
            "worships pharasma or a psychopomp usher" => return self.soul_warden(clause),
            "you follow the laws of mortality" => {
                let name = "laws of mortality";
                let source = self.index.unique_title(name, |candidate| {
                    candidate.philosophy && candidate.key.pack().as_str() == "deities"
                })?;
                let philosophy = crate::progression::ConditionReference {
                    record_key: source.key.clone(),
                    name_range: name_fragment(clause, name)?.range(),
                };
                return Some(leaf(
                    BuildCondition::Divine(DivineRequirement::FollowsPhilosophy { philosophy }),
                    clause.text,
                ));
            }
            "initial deed that allows you to interact to draw a weapon"
                if self.owner_has("gunslinger") =>
            {
                BuildFact::Capability(BuildCapability::InitialDeedDrawsWeapon {})
            }
            "initial modification" if self.owner_has("inventor") => {
                BuildFact::Capability(BuildCapability::InitialInnovationModification {})
            }
            "one or more stance impulses that affect your kinetic aura"
                if self.owner_has("kineticist") =>
            {
                BuildFact::Capability(BuildCapability::KineticAuraStanceImpulse {})
            }
            "a feat granting access to all weapons with an ancestry trait (such as elf or orc)" => {
                BuildFact::Capability(BuildCapability::AncestryWeaponAccessFromFeat {})
            }
            "sneak attack 2d6" => {
                BuildFact::Capability(BuildCapability::SneakAttackDice { minimum_d6: 2 })
            }
            "precise strike 6d6" => {
                BuildFact::Capability(BuildCapability::PreciseStrikeFinisherDice { minimum_d6: 6 })
            }
            "an implement that grants a reaction" if self.owner_has("thaumaturge") => {
                BuildFact::Capability(BuildCapability::ImplementGrantsReaction {})
            }
            "liturgist practice, at least one animist stance" if self.owner_has("animist") => {
                return Some(Operator::And.group(vec![
                    self.class_option(
                        clause,
                        "liturgist",
                        "Liturgist",
                        SelectedClassOption::AnimisticPractice,
                    ),
                    fact_leaf(
                        at_least(Subjects::AnimistStances, 1),
                        name_fragment(clause, "at least one animist stance")?.text,
                    ),
                ]));
            }
            "at least two other class feats from the oozemorph archetype"
                if self.owner_archetype == Some("oozemorph") =>
            {
                let dedication = self
                    .index
                    .resolve("Oozemorph Dedication", Qualification::Family("feat"))?;
                if !dedication.dedication || dedication.archetype.as_deref() != Some("oozemorph") {
                    return None;
                }
                at_least(
                    Subjects::OtherArchetypeClassFeats {
                        dedication: dedication.key.clone(),
                        candidate: self.owner.clone(),
                    },
                    2,
                )
            }
            "any nephilim lineage feat" => at_least(
                Subjects::OwnedFeatsWithTraits {
                    traits: trait_keys(["nephilim", "lineage"])?,
                    category: Some(FeatSystemSourceCategory::Ancestry),
                },
                1,
            ),
            "any feat with the oath trait" => at_least(
                Subjects::OwnedFeatsWithTraits {
                    traits: trait_keys(["oath"])?,
                    category: None,
                },
                1,
            ),
            "at least two stances" => at_least(Subjects::AvailableStances, 2),
            "at least one stance feat" => at_least(
                Subjects::OwnedFeatsWithTraits {
                    traits: trait_keys(["stance"])?,
                    category: None,
                },
                1,
            ),
            "ability to select ancestry feats from multiple ancestries" => {
                at_least(Subjects::AncestryFeatPools, 2)
            }
            "assurance in that skill" if self.assurance_skill_scope => {
                let assurance = self.index.unique_title("Assurance", |candidate| {
                    candidate.assurance_skill_choice && candidate.key.pack().as_str() == "feats-srd"
                })?;
                Fact::AssuranceInRecallKnowledgeSkill {
                    assurance: assurance.key.clone(),
                    minimum: ProficiencyRank::Expert,
                    name_range: name_fragment(clause, "assurance")?.range(),
                }
            }
            _ => self
                .werecreature_fact(&text)
                .or_else(|| self.elemental_stances(&text))?,
        };
        Some(fact_leaf(fact, clause.text))
    }

    fn werecreature_fact(&self, text: &str) -> Option<BuildFact> {
        use BuildFact as Fact;
        use UnarmedAttack::*;
        if self.owner_archetype != Some("werecreature") {
            return None;
        }
        let attack = |names| attack(AttackScope::WerecreatureAnimal, names);
        Some(match text.strip_prefix("your animal shape ")? {
            "is not small" => Fact::WerecreatureAnimalSizeExcept { excluded: Size::Sm },
            "grants a fangs or jaws unarmed attack" => attack(&[Fangs, Jaws]),
            "grants a claw unarmed attack" => attack(&[Claw]),
            "grants an antler, horn, or tusk unarmed attack" => attack(&[Antler, Horn, Tusk]),
            "has a land speed only" => {
                BuildFact::Capability(BuildCapability::WerecreatureAnimalLandSpeedOnly {})
            }
            "has a swim speed" => Fact::WerecreatureAnimalSpeed {
                movement: Speed::Swim,
            },
            "has a fly speed" => Fact::WerecreatureAnimalSpeed {
                movement: Speed::Fly,
            },
            _ => return None,
        })
    }

    fn elemental_stances(&self, text: &str) -> Option<BuildFact> {
        if self.owner_archetype != Some("five-breath-vanguard") {
            return None;
        }
        let names = text
            .strip_prefix("two of the five elemental stances (")?
            .strip_suffix(')')?;
        let (earlier, last) = names.rsplit_once(", and ")?;
        let options = earlier
            .split(", ")
            .chain([last])
            .map(|name| {
                self.index
                    .unique_title(name, |c| c.stance_feat && c.family == "feat")
                    .map(|c| c.key.clone())
            })
            .collect::<Option<Vec<_>>>()?;
        (options.len() == 5
            && options
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == 5)
            .then(|| at_least(CountedBuildFacts::OwnedRecords { options }, 2))
    }

    fn soul_warden(&self, clause: Fragment<'_>) -> Option<Expression> {
        let deity = self.deity_reference(clause, "pharasma").map(|deity| {
            leaf(
                BuildCondition::Divine(DivineRequirement::Worships { deity }),
                "worships Pharasma",
            )
        });
        Some(Operator::Or.group(vec![
            clause.resolved_operand("pharasma", deity),
            fact_leaf(
                BuildFact::Capability(BuildCapability::WorshipsPsychopompUsher {}),
                "worships a psychopomp usher",
            ),
        ]))
    }

    fn animal_empathy(&self, clause: Fragment<'_>) -> Option<Expression> {
        Some(Operator::Or.group(vec![
            self.qualified_record(clause, "animal empathy", "Animal Empathy", "feat"),
            self.qualified_record(clause, "animal empathy", "Animal Empathy (Ranger)", "feat"),
            fact_leaf(
                BuildFact::Capability(BuildCapability::SpeakWithAnimalType {}),
                name_fragment(clause, "ability to speak with a type of animal")?.text,
            ),
        ]))
    }

    fn zeal(&self, clause: Fragment<'_>) -> Option<Expression> {
        Some(Operator::And.group(vec![
            Operator::Or.group(vec![
                self.qualified_record(
                    clause,
                    "blessed counterstrike",
                    "Blessed Counterstrike",
                    "feat",
                ),
                self.qualified_record(clause, "retributive strike", "Retributive Strike", "action"),
            ]),
            fact_leaf(
                BuildFact::Capability(BuildCapability::ChampionReaction {
                    effect: ChampionReactionEffect::AllyResistanceToEnemyDamage,
                }),
                clause.text.get(ZEAL_ROUTE.len()..)?,
            ),
        ]))
    }
}

fn attack(scope: AttackScope, attacks: &[UnarmedAttack]) -> BuildFact {
    BuildFact::Capability(BuildCapability::UnarmedAttack {
        scope,
        any_of: attacks.to_vec(),
    })
}

fn trait_keys<const N: usize>(names: [&str; N]) -> Option<Vec<TraitKey>> {
    names
        .into_iter()
        .map(|name| TraitKey::new(name).ok())
        .collect()
}

fn at_least(subjects: CountedBuildFacts, count: u8) -> BuildFact {
    BuildFact::Count {
        subjects,
        count: CountRequirement::AtLeast { count },
    }
}

fn fact_leaf(fact: BuildFact, label: &str) -> Expression {
    leaf(BuildCondition::Fact(fact), label)
}
