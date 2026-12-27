use super::super::{
    BuildCondition, CharacterRequirement, CountRequirement, QualifiedProficiencySubject as Subject,
};
use super::build_conditions::leaf;
use super::{
    ClassProficiency, ClauseParser, Expression, Fragment, Operator, ProficiencyRank,
    ProficiencySubject, core_skill_subject, normalize_title, rank_prefix, rank_requirement,
};
use atlas_foundry_model::generated::{
    ArmorSystemSourceBaseItem as Armor, WeaponSystemSourceBaseItem as Weapon,
    WeaponSystemSourceGroup as Group, WeaponSystemSourceUsageValue as Usage,
};

fn weapon_groups<const N: usize>(groups: [Group; N], usage: Option<Usage>) -> Option<Subject> {
    Some(Subject::WeaponsInGroups {
        any_of: groups
            .into_iter()
            .map(super::catalog_key)
            .collect::<Option<_>>()?,
        usage: match usage {
            Some(value) => Some(super::catalog_key(value)?),
            None => None,
        },
    })
}

fn staff_acrobat_weapons() -> Option<Subject> {
    use super::catalog_key;
    Some(Subject::WeaponsByBaseOrGroup {
        bases: [
            catalog_key(Weapon::Staff)?,
            catalog_key(Weapon::BoStaff)?,
            catalog_key(Weapon::HalflingSlingStaff)?,
        ],
        groups: [catalog_key(Group::Spear)?, catalog_key(Group::Polearm)?],
    })
}

fn qualified_rank(minimum: ProficiencyRank, subject: Subject, label: &str) -> Expression {
    leaf(
        BuildCondition::QualifiedProficiency { subject, minimum },
        label,
    )
}

impl ClauseParser<'_> {
    pub(super) fn qualified_proficiency(&self, fragment: Fragment<'_>) -> Option<Expression> {
        use ProficiencyRank::*;

        let text = normalize_title(fragment.text);
        match text.as_str() {
            "one or more diacritic runes"
                if self.owner_class_traits.iter().any(|key| key == "runesmith") =>
            {
                return Some(leaf(
                    BuildCondition::Character(CharacterRequirement::KnownDiacriticRunes {
                        count: CountRequirement::AtLeast { count: 1 },
                    }),
                    fragment.text,
                ));
            }
            "trained in nature, charisma +1" => {
                let (skill, attribute) = fragment.text.split_once(", ")?;
                return Some(Operator::And.group(vec![
                    self.atom(fragment.sub(0, skill.len()))?,
                    self.atom(
                        fragment.sub(fragment.text.len() - attribute.len(), fragment.text.len()),
                    )?,
                ]));
            }
            "trained in deception and at least one firearm" => {
                let (skill, firearm) = fragment.text.split_once(" and ")?;
                return Some(Operator::And.group(vec![
                    self.atom(fragment.sub(0, skill.len()))?,
                    qualified_rank(
                        Trained,
                        weapon_groups([Group::Firearm], None)?,
                        &format!("trained in {firearm}"),
                    ),
                ]));
            }
            "trained in martial weapons and either diplomacy or intimidation" => {
                return Some(Operator::And.group(vec![
                    rank_requirement(
                        Trained,
                        ProficiencySubject::ClassCategory {
                            category: ClassProficiency::Martial,
                        },
                    ),
                    Operator::Or.group(vec![
                        rank_requirement(Trained, core_skill_subject("diplomacy")?),
                        rank_requirement(Trained, core_skill_subject("intimidation")?),
                    ]),
                ]));
            }
            "legendary in thievery or master in arcana, nature, occultism, or religion" => {
                let mut branches =
                    vec![rank_requirement(Legendary, core_skill_subject("thievery")?)];
                for skill in ["arcana", "nature", "occultism", "religion"] {
                    branches.push(rank_requirement(Master, core_skill_subject(skill)?));
                }
                return Some(Operator::Or.group(branches));
            }
            _ => {}
        }

        let (minimum, tail) = rank_prefix(&text)?;
        let subject = tail
            .strip_prefix("proficiency in ")
            .or_else(|| tail.strip_prefix("in "))
            .or_else(|| tail.strip_prefix("with "))?;
        let subject = match subject {
            "clan daggers" => Subject::WeaponBase {
                base: super::catalog_key(Weapon::ClanDagger)?,
            },
            "butterfly swords" => Subject::WeaponBase {
                base: super::catalog_key(Weapon::ButterflySword)?,
            },
            "sawtooth sabers" | "sawtooth sabres" => Subject::WeaponBase {
                base: super::catalog_key(Weapon::SawtoothSaber)?,
            },
            "hellknight plate" => Subject::ArmorBases {
                any_of: vec![super::catalog_key(Armor::HellknightPlate)?],
            },
            "hellknight breastplate" => Subject::ArmorBases {
                any_of: vec![super::catalog_key(Armor::HellknightBreastplate)?],
            },
            "hellknight half plate or hellknight plate" => Subject::ArmorBases {
                any_of: vec![
                    super::catalog_key(Armor::HellknightHalfPlate)?,
                    super::catalog_key(Armor::HellknightPlate)?,
                ],
            },
            "at least one type of firearm" => weapon_groups([Group::Firearm], None)?,
            "at least one type of one-handed firearm" => {
                weapon_groups([Group::Firearm], Some(Usage::HeldInOneHand))?
            }
            "at least one weapon from the bow or crossbow weapon group" => {
                weapon_groups([Group::Bow, Group::Crossbow], None)?
            }
            "at least one type of weapon in the bow or firearm groups" => {
                weapon_groups([Group::Bow, Group::Firearm], None)?
            }
            "a spear or polearm" => weapon_groups([Group::Spear, Group::Polearm], None)?,
            "any kind of weapon or unarmed attack" | "any kind of weapon or unarmed attacks" => {
                Subject::AnyWeaponOrUnarmed
            }
            "a weapon" => Subject::AnyWeapon,
            "at least one saving throw" => Subject::AnySavingThrow,
            "the weapon you chose for unconventional weaponry" => {
                Subject::UnconventionalWeaponrySelection
            }
            "at least one of the following weapons: staff, bo staff, halfling sling staff, or any weapon in the spear or polearm group (referred to in this archetype as \"your staff\")"
            | "your staff"
                if self.owner_archetype == Some("staff-acrobat") =>
            {
                staff_acrobat_weapons()?
            }
            _ => return None,
        };
        Some(qualified_rank(minimum, subject, fragment.text))
    }
}
