//! Canonical Graph subjects. Only navigable virtual subjects and concrete class
//! choices need decoding. Other identities are resolved against indexed edges.
use super::{
    Attribute, BuildCondition, BuildFact, CastingCriterion, CastingRequirement,
    CompanionQualification, CountedBuildFacts, DistinctSkillSet, DivineRequirement, EntryCondition,
    ItemChoiceRequirement, NamedSpellAccess, NecromancerSelector, ProficiencyRank,
    ProficiencySubject, QualifiedCompanionRequirement, QualifiedProficiencySubject,
    SelectedClassOption, SelectionRequirement, SpellQualification,
};
use crate::progression::EntryTest;
use atlas_domain::{CompanionCapability, RecordKey};
use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Eq)]
pub enum ProgressionSubject<'a> {
    Record(&'a RecordKey),
    Requirement(String),
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Identity {
    Capability {
        target: atlas_domain::Capability,
    },
    Proficiency {
        subject: ProficiencySubject,
        minimum: ProficiencyRank,
    },
    Companion {
        capability: CompanionCapability,
    },
    DistinctSkillProficiencies {
        skills: DistinctSkillSet,
        minimums: [ProficiencyRank; 2],
    },
    AttributeMinimum {
        attribute: Attribute,
        minimum: i8,
    },
    #[serde(skip_deserializing)]
    Casting {
        requirement: CastingKey,
    },
    BuildCondition {
        condition: BuildKey,
        #[serde(skip_serializing_if = "Option::is_none")]
        context_owner: Option<RecordKey>,
    },
}

// Strip occurrence data by projecting the variants that carry it. Pure operands
// retain their own serialization and set-valued operands are ordered below.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum CastingKey {
    NamedSpell {
        record_key: RecordKey,
        qualification: Option<SpellQualification>,
        #[serde(skip_serializing_if = "Option::is_none")]
        access: Option<NamedSpellAccess>,
    },
    Qualified {
        criterion: CastingCriterion,
    },
    #[serde(untagged)]
    Simple(CastingRequirement),
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", content = "requirement", rename_all = "snake_case")]
enum BuildKey {
    Character(super::CharacterRequirement),
    Selection(SelectionKey),
    #[serde(skip_deserializing)]
    Divine(DivineKey),
    #[serde(skip_deserializing)]
    Fact(FactKey),
    #[serde(untagged, skip_deserializing)]
    Pure(BuildCondition),
}

#[derive(Serialize, Deserialize)]
struct Reference {
    record_key: RecordKey,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum SelectionKey {
    ClassOption {
        selector: SelectedClassOption,
        option: Reference,
    },
    NecromancerOption {
        selector: NecromancerSelector,
        option: Reference,
    },
    ItemChoice {
        source: RecordKey,
        choice: ItemChoiceRequirement,
    },
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum DivineKey {
    SelectedDeity { deity: Reference },
    Worships { deity: Reference },
    FollowsPhilosophy { philosophy: Reference },
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum FactKey {
    AssuranceInRecallKnowledgeSkill {
        assurance: RecordKey,
        minimum: ProficiencyRank,
    },
}

impl Identity {
    fn encode(&self) -> Result<String, serde_json::Error> {
        // Keep the canonical lexicographic field order of published links.
        serde_json::to_string(&serde_json::to_value(self)?)
    }

    fn decode(key: &str) -> Option<Self> {
        let identity: Self = serde_json::from_str(key).ok()?;
        (identity.encode().ok()? == key).then_some(identity)
    }
}

pub fn skill_rank_subject_key(
    subject: ProficiencySubject,
    minimum: ProficiencyRank,
) -> Result<String, serde_json::Error> {
    Identity::Proficiency { subject, minimum }.encode()
}

pub fn attribute_minimum(key: &str) -> Option<(Attribute, i8)> {
    match Identity::decode(key)? {
        Identity::AttributeMinimum { attribute, minimum } if minimum >= 0 => {
            Some((attribute, minimum))
        }
        _ => None,
    }
}

pub fn proficiency_rank(key: &str) -> Option<(ProficiencySubject, ProficiencyRank)> {
    match Identity::decode(key)? {
        Identity::Proficiency { subject, minimum } => Some((subject, minimum)),
        _ => None,
    }
}

pub fn skill_rank(key: &str) -> Option<(ProficiencySubject, ProficiencyRank)> {
    match Identity::decode(key)? {
        Identity::Proficiency {
            subject: subject @ (ProficiencySubject::Skill { .. } | ProficiencySubject::Lore { .. }),
            minimum,
        } => Some((subject, minimum)),
        _ => None,
    }
}

/// An unqualified capability and the identical prerequisite must share
/// the existing destination, even when no current provider requires it.
pub fn capability_key(target: atlas_domain::Capability) -> Result<String, serde_json::Error> {
    use super::CharacterRequirement as Requirement;
    use atlas_domain::Capability::*;
    let condition = match target {
        Sense { sense } => Requirement::Sense {
            sense: serde_json::from_value(sense.into())?,
        },
        Language { language } => Requirement::Language {
            language: serde_json::from_value(language.into())?,
        },
        Speed { movement } => Requirement::HasSpeed {
            movement: serde_json::from_value(movement.into())?,
        },
        _ => return Identity::Capability { target }.encode(),
    };
    Identity::BuildCondition {
        condition: BuildKey::Character(condition),
        context_owner: None,
    }
    .encode()
}
pub fn capability(key: &str) -> Option<atlas_domain::Capability> {
    use super::CharacterRequirement as Requirement;
    use atlas_domain::Capability::*;
    fn token(value: impl Serialize) -> Option<String> {
        serde_json::to_value(value)
            .ok()?
            .as_str()
            .map(str::to_owned)
    }
    match Identity::decode(key)? {
        Identity::Capability { target } if capability_key(target.clone()).ok()?.as_str() == key => {
            Some(target)
        }
        Identity::BuildCondition {
            condition: BuildKey::Character(requirement),
            context_owner: None,
        } => match requirement {
            Requirement::Sense { sense } => Some(Sense {
                sense: token(sense)?,
            }),
            Requirement::Language { language } => Some(Language {
                language: token(language)?,
            }),
            Requirement::HasSpeed { movement } => Some(Speed {
                movement: token(movement)?,
            }),
            _ => None,
        },
        _ => None,
    }
}

pub fn companion_subject_key(capability: CompanionCapability) -> Result<String, serde_json::Error> {
    Identity::Companion { capability }.encode()
}

pub fn companion_capability(key: &str) -> Option<CompanionCapability> {
    match Identity::decode(key)? {
        Identity::Companion { capability } => Some(capability),
        _ => None,
    }
}

/// The selection's exact option, excluding other kinds of record references.
pub fn selected_class_option(key: &str) -> Option<RecordKey> {
    match Identity::decode(key)? {
        Identity::BuildCondition {
            condition:
                BuildKey::Selection(
                    SelectionKey::ClassOption { option, .. }
                    | SelectionKey::NecromancerOption { option, .. },
                ),
            context_owner: None,
        } => Some(option.record_key),
        _ => None,
    }
}

impl super::EntryConditionExt for EntryCondition {
    /// The exact destination and, for inline navigation, the written name.
    fn linked_record(&self) -> Option<(&RecordKey, Option<super::TextRange>)> {
        match self {
            Self::Test(EntryTest::Record {
                record_key,
                text_range,
                ..
            }) => Some((record_key, *text_range)),
            Self::Test(EntryTest::Casting {
                requirement:
                    CastingRequirement::NamedSpell {
                        record_key,
                        text_range,
                        ..
                    },
            }) => Some((record_key, Some(*text_range))),
            Self::Test(EntryTest::BuildCondition { condition, .. }) => condition.linked_record(),
            _ => None,
        }
    }

    /// Owner-dependent facts cannot be combined across records by Graph or Finder.
    fn subject_context<'a>(&self, owner: &'a RecordKey) -> Option<&'a RecordKey> {
        matches!(
            self,
            Self::Test(EntryTest::BuildCondition {
                condition: BuildCondition::Selection(
                    SelectionRequirement::KineticElementCount { .. }
                ) | BuildCondition::Fact(BuildFact::Count {
                    subjects: CountedBuildFacts::OtherArchetypeClassFeats { .. },
                    ..
                }),
                ..
            })
        )
        .then_some(owner)
    }

    fn progression_subject(
        &self,
        owner: &RecordKey,
    ) -> Result<Option<ProgressionSubject<'_>>, serde_json::Error> {
        let identity = match self {
            Self::Not(_)
            | Self::All(_)
            | Self::Any(_)
            | Self::Test(EntryTest::Unresolved { .. }) => return Ok(None),
            Self::Test(EntryTest::Record { record_key, .. }) => {
                return Ok(Some(ProgressionSubject::Record(record_key)));
            }
            Self::Test(EntryTest::Proficiency { subject, minimum }) => Identity::Proficiency {
                subject: subject.clone(),
                minimum: *minimum,
            },
            Self::Test(EntryTest::DistinctSkillProficiencies { skills, minimums }) => {
                Identity::DistinctSkillProficiencies {
                    skills: *skills,
                    minimums: *minimums,
                }
            }
            Self::Test(EntryTest::AttributeMinimum { attribute, minimum }) => {
                Identity::AttributeMinimum {
                    attribute: *attribute,
                    minimum: *minimum,
                }
            }
            Self::Test(EntryTest::Companion { capability, .. }) => Identity::Companion {
                capability: *capability,
            },
            Self::Test(EntryTest::Casting { requirement }) => Identity::Casting {
                requirement: casting_key(requirement.clone())?,
            },
            Self::Test(EntryTest::BuildCondition { condition, .. }) => Identity::BuildCondition {
                condition: build_key(condition.clone())?,
                context_owner: self.subject_context(owner).cloned(),
            },
        };
        Ok(Some(ProgressionSubject::Requirement(identity.encode()?)))
    }
}

fn casting_key(requirement: CastingRequirement) -> Result<CastingKey, serde_json::Error> {
    use CastingCriterion as C;
    use CastingRequirement as R;
    Ok(match requirement {
        R::NamedSpell {
            record_key,
            qualification,
            access,
            ..
        } => CastingKey::NamedSpell {
            record_key,
            qualification,
            access,
        },
        R::Qualified { mut criterion, .. } => {
            match &mut criterion {
                C::ClassSpellList { traditions } | C::ClassCastingTradition { traditions } => {
                    order(traditions)?
                }
                C::CastTradition { traditions } | C::InnateSpell { traditions, .. } => {
                    set(traditions)?
                }
                C::CastWithTrait { any_of } => set(any_of)?,
                _ => {}
            }
            CastingKey::Qualified { criterion }
        }
        R::FocusPool | R::SpellSlots | R::Spells | R::FocusSpells | R::SpellcastingClassFeature => {
            CastingKey::Simple(requirement)
        }
    })
}

fn build_key(mut condition: BuildCondition) -> Result<BuildKey, serde_json::Error> {
    use BuildCondition as B;
    use BuildFact as F;
    use CompanionQualification as C;
    use CountedBuildFacts as Count;
    use DivineRequirement as D;
    use QualifiedProficiencySubject as P;
    use SelectionRequirement as S;
    match condition {
        B::Selection(S::ClassOption { selector, option }) => {
            return Ok(BuildKey::Selection(SelectionKey::ClassOption {
                selector,
                option: Reference {
                    record_key: option.record_key,
                },
            }));
        }
        B::Selection(S::NecromancerOption { selector, option }) => {
            return Ok(BuildKey::Selection(SelectionKey::NecromancerOption {
                selector,
                option: Reference {
                    record_key: option.record_key,
                },
            }));
        }
        B::Selection(S::ItemChoice { source, choice, .. }) => {
            return Ok(BuildKey::Selection(SelectionKey::ItemChoice {
                source,
                choice,
            }));
        }
        B::Divine(D::Worships { deity }) => {
            return Ok(BuildKey::Divine(DivineKey::Worships {
                deity: Reference {
                    record_key: deity.record_key,
                },
            }));
        }
        B::Divine(D::SelectedDeity { deity }) => {
            return Ok(BuildKey::Divine(DivineKey::SelectedDeity {
                deity: Reference {
                    record_key: deity.record_key,
                },
            }));
        }
        B::Divine(D::FollowsPhilosophy { philosophy }) => {
            return Ok(BuildKey::Divine(DivineKey::FollowsPhilosophy {
                philosophy: Reference {
                    record_key: philosophy.record_key,
                },
            }));
        }
        B::Fact(F::AssuranceInRecallKnowledgeSkill {
            assurance, minimum, ..
        }) => {
            return Ok(BuildKey::Fact(FactKey::AssuranceInRecallKnowledgeSkill {
                assurance,
                minimum,
            }));
        }
        B::Selection(S::ElementalPhilosophy {
            ref mut accepted_philosophies,
            ..
        }) => set(accepted_philosophies)?,
        B::Selection(S::Tradition { ref mut any_of, .. }) => set(any_of)?,
        B::QualifiedProficiency {
            ref mut subject, ..
        } => match subject {
            P::ArmorBases { any_of } => set(any_of)?,
            P::WeaponsInGroups { any_of, .. } => set(any_of)?,
            P::WeaponsByBaseOrGroup { bases, groups } => {
                order(bases)?;
                order(groups)?;
            }
            _ => {}
        },
        B::QualifiedCompanion(QualifiedCompanionRequirement::Has {
            qualification: Some(ref mut q),
            ..
        }) => match q {
            C::UnarmedAttackName { any_of } => set(any_of)?,
            C::UnarmedAttackTrait { any_of } => set(any_of)?,
            _ => {}
        },
        B::Fact(F::Capability(atlas_domain::BuildCapability::UnarmedAttack {
            ref mut any_of,
            ..
        })) => set(any_of)?,
        B::Fact(
            F::LacksTraits { ref mut traits }
            | F::Count {
                subjects: Count::OwnedFeatsWithTraits { ref mut traits, .. },
                ..
            },
        ) => set(traits)?,
        B::Fact(F::Count {
            subjects: Count::OwnedRecords { ref mut options },
            ..
        }) => set(options)?,
        _ => {}
    }
    Ok(BuildKey::Pure(condition))
}

fn order<T: Serialize + Clone>(values: &mut [T]) -> Result<(), serde_json::Error> {
    // The stable order uses operand identifiers, independent of Rust enum order.
    let mut keyed = values
        .iter()
        .map(|v| serde_json::to_string(v).map(|key| (key, v.clone())))
        .collect::<Result<Vec<_>, _>>()?;
    keyed.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    for (value, (_, next)) in values.iter_mut().zip(keyed) {
        *value = next;
    }
    Ok(())
}

fn set<T: Serialize + Clone + PartialEq>(values: &mut Vec<T>) -> Result<(), serde_json::Error> {
    order(values)?;
    values.dedup();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progression::EntryConditionExt;
    use crate::progression::{ConditionReference, SpellTradition, TextRange};
    use atlas_domain::ProficiencyRank::{Expert, Trained};

    fn subject(expression: EntryCondition) -> String {
        let owner = "feats-srd:MappedRank000001".parse().unwrap();
        let Some(ProgressionSubject::Requirement(key)) =
            expression.progression_subject(&owner).unwrap()
        else {
            panic!("expected a requirement")
        };
        key
    }

    #[test]
    fn class_keys_preserve_the_selector_and_exact_option_only() {
        let record_key: RecordKey = "classfeatures:ChoiceOption0001".parse().unwrap();
        let option = ConditionReference {
            record_key: record_key.clone(),
            name_range: TextRange { start: 0, end: 5 },
        };
        let expression = |condition| {
            subject(EntryCondition::Test(EntryTest::BuildCondition {
                condition,
                label: "display".into(),
            }))
        };
        let class = expression(BuildCondition::Selection(
            SelectionRequirement::ClassOption {
                selector: SelectedClassOption::OracleMystery,
                option: option.clone(),
            },
        ));
        assert_eq!(
            class,
            r#"{"condition":{"kind":"selection","requirement":{"kind":"class_option","option":{"record_key":"classfeatures:ChoiceOption0001"},"selector":"oracle_mystery"}},"kind":"build_condition"}"#
        );
        let necromancer = expression(BuildCondition::Selection(
            SelectionRequirement::NecromancerOption {
                selector: NecromancerSelector::GrimFascination,
                option: option.clone(),
            },
        ));
        assert_ne!(class, necromancer);
        for key in [class, necromancer] {
            assert_eq!(selected_class_option(&key).as_ref(), Some(&record_key));
            assert_eq!(
                selected_class_option(&key.replace("record_key", "reference")),
                None
            );
            assert_eq!(selected_class_option(&format!("{key} ")), None);
        }
        let worship = expression(BuildCondition::Divine(DivineRequirement::Worships {
            deity: option,
        }));
        let choice = expression(BuildCondition::Selection(
            SelectionRequirement::ItemChoice {
                source: record_key.clone(),
                choice: ItemChoiceRequirement::IruxiClaw,
                name_range: None,
            },
        ));
        let spell = subject(EntryCondition::Test(EntryTest::Casting {
            requirement: CastingRequirement::NamedSpell {
                record_key,
                name: "title".into(),
                qualification: None,
                operand_range: TextRange { start: 0, end: 12 },
                text_range: TextRange { start: 0, end: 5 },
                access: None,
                label: Some("display".into()),
            },
        }));
        for key in [worship, choice, spell] {
            assert_eq!(selected_class_option(&key), None);
            assert!(!key.contains("range") && !key.contains("display") && !key.contains("title"));
        }
    }

    #[test]
    fn set_operands_are_canonical_but_ordered_operands_remain_distinct() {
        use SpellTradition::{Divine, Primal};
        let traditions = |traditions| {
            subject(EntryCondition::Test(EntryTest::Casting {
                requirement: CastingRequirement::Qualified {
                    criterion: CastingCriterion::CastTradition { traditions },
                    label: String::new(),
                },
            }))
        };
        assert_eq!(
            traditions(vec![Divine, Primal]),
            traditions(vec![Primal, Divine, Primal])
        );
        let ranks = |minimums| {
            subject(EntryCondition::Test(
                EntryTest::DistinctSkillProficiencies {
                    skills: DistinctSkillSet::ArcanaOrNature,
                    minimums,
                },
            ))
        };
        assert_ne!(ranks([Trained, Expert]), ranks([Expert, Trained]));
    }

    #[test]
    fn virtual_subject_decoders_accept_only_canonical_keys() {
        let companion = companion_subject_key(CompanionCapability::Familiar).unwrap();
        let lore = ProficiencySubject::Lore {
            name: "Sailing".into(),
        };
        let rank = skill_rank_subject_key(lore.clone(), Expert).unwrap();
        assert_eq!(
            companion_capability(&companion),
            Some(CompanionCapability::Familiar)
        );
        assert_eq!(skill_rank(&rank), Some((lore, Expert)));
        for key in [companion, rank] {
            let with_label = key.replacen('{', r#"{"label":"extra","#, 1);
            assert_eq!(companion_capability(&with_label), None);
            assert_eq!(skill_rank(&with_label), None);
        }
    }
}
