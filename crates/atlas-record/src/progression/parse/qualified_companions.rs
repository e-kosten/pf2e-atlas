use super::super::{
    BuildCondition, CompanionAttackName as Attack, CompanionKind as Companion,
    CompanionQualification as Qualification, CountRequirement, QualifiedCompanionRequirement,
};
use super::build_conditions::leaf;
use super::{ClauseParser, Expression, Fragment, Operator, normalize_title, split_group};
use crate::progression::EntryTest;
use atlas_domain::{CompanionCapability, TraitKey};
use atlas_foundry_model::generated::PhysicalSystemSourceSize as Size;

pub(super) fn has(
    companion: Companion,
    qualification: Option<Qualification>,
    label: &str,
) -> Expression {
    leaf(
        BuildCondition::QualifiedCompanion(QualifiedCompanionRequirement::Has {
            companion,
            qualification,
        }),
        label,
    )
}

fn capability(capability: CompanionCapability, fragment: Fragment<'_>) -> Expression {
    Expression::Test(EntryTest::Companion {
        capability,
        label: fragment.text.to_owned(),
    })
}

impl ClauseParser<'_> {
    pub(super) fn qualified_companion(&self, fragment: Fragment<'_>) -> Option<Expression> {
        use Companion::*;
        use Qualification::*;

        let text = normalize_title(fragment.text);
        let (companion, qualification) = match text.as_str() {
            "a mature animal companion or an advanced construct companion" => {
                let (_, parts) = split_group(fragment)?;
                return Some(Operator::Or.group(vec![
                    has(Animal, Some(Mature), parts[0].text),
                    has(Construct, Some(Advanced), parts[1].text),
                ]));
            }
            "familiar or nimble or savage animal companion" => {
                let (simple, qualified) = fragment.text.split_once(" or ")?;
                return Some(Operator::Or.group(vec![
                    capability(CompanionCapability::Familiar, fragment.sub(0, simple.len())),
                    has(Animal, Some(NimbleOrSavage), qualified),
                ]));
            }
            "you have an animal companion or pet" => {
                let (_, parts) = split_group(fragment)?;
                return Some(Operator::Or.group(vec![
                    capability(CompanionCapability::AnimalCompanion, parts[0]),
                    has(Pet, None, parts[1].text),
                ]));
            }
            "you have multiple animal companions" => {
                return Some(leaf(
                    BuildCondition::QualifiedCompanion(QualifiedCompanionRequirement::Count {
                        companion: Animal,
                        count: CountRequirement::AtLeast { count: 2 },
                    }),
                    fragment.text,
                ));
            }
            "animal companion that's large or greater" => {
                (Animal, Some(MinimumSize { size: Size::Lg }))
            }
            "animal companion with wings" => (Animal, Some(Wings)),
            "horse animal companion" => (Animal, Some(Horse)),
            "you have a united companion with a specialization"
                if self.owner_archetype == Some("beast-lord") =>
            {
                (United, Some(Specialized))
            }
            "dragon companion with a support benefit that includes damage"
                if self.owner_archetype == Some("drake-rider") =>
            {
                (DragonAnimal, Some(DamagingSupportBenefit))
            }
            "dragon companion with the mount special ability"
                if self.owner_archetype == Some("drake-rider") =>
            {
                (DragonAnimal, Some(MountSpecialAbility))
            }
            "your eidolon is a phantom" => (PhantomEidolon, None),
            "your eidolon has an unarmed attack with the shove or trip trait" => (
                Eidolon,
                Some(UnarmedAttackTrait {
                    any_of: ["shove", "trip"]
                        .into_iter()
                        .map(TraitKey::new)
                        .collect::<Result<_, _>>()
                        .ok()?,
                }),
            ),
            "animal companion with an agile or finesse unarmed attack" => (
                Animal,
                Some(UnarmedAttackTrait {
                    any_of: ["agile", "finesse"]
                        .into_iter()
                        .map(TraitKey::new)
                        .collect::<Result<_, _>>()
                        .ok()?,
                }),
            ),
            _ => {
                let attacks = text
                    .strip_prefix("animal companion with ")?
                    .strip_suffix(" unarmed attack")?;
                let names: &[Attack] = match attacks {
                    "antlers, head, or horn" => &[Attack::Antlers, Attack::Head, Attack::Horn],
                    "a foot, hoof, or talon" => &[Attack::Foot, Attack::Hoof, Attack::Talon],
                    "a jaws or fangs" => &[Attack::Jaws, Attack::Fangs],
                    "a tail" => &[Attack::Tail],
                    "a claw, fist, pincer, or talon" => {
                        &[Attack::Claw, Attack::Fist, Attack::Pincer, Attack::Talon]
                    }
                    _ => return None,
                };
                (
                    Animal,
                    Some(UnarmedAttackName {
                        any_of: names.to_vec(),
                    }),
                )
            }
        };
        Some(has(companion, qualification, fragment.text))
    }
}
