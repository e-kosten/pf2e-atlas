//! Canonical Graph subjects. Only navigable virtual subjects and concrete class
//! choices need decoding. Other identities are resolved against indexed edges.
use super::{
    Attribute, BuildCondition, BuildFact, CastingCriterion, CastingRequirement,
    CompanionQualification, CountedBuildFacts, DistinctSkillSet, EntryCondition, ProficiencyRank,
    ProficiencySubject, QualifiedCompanionRequirement, QualifiedProficiencySubject,
    SelectionRequirement,
};
use crate::progression::{CastingEvidence, EntryTest};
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
        requirement: CastingRequirement,
    },
    BuildCondition {
        condition: BuildCondition,
        #[serde(skip_serializing_if = "Option::is_none")]
        context_owner: Option<RecordKey>,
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

/// Build facts and their prerequisite occurrences share one canonical identity.
/// An owner is required only for tests whose operands depend on that owner.
pub fn build_condition_key(
    condition: BuildCondition,
    context_owner: Option<RecordKey>,
) -> Result<String, serde_json::Error> {
    if needs_owner(&condition) != context_owner.is_some() {
        return Err(serde::ser::Error::custom(
            "invalid owner for build condition",
        ));
    }
    Identity::BuildCondition {
        condition: build_key(condition)?,
        context_owner,
    }
    .encode()
}

/// Decoding validates the operand ordering and owner shape. Admission still
/// requires either an actual prerequisite or a verified source of this fact.
pub fn build_condition(key: &str) -> Option<(BuildCondition, Option<RecordKey>)> {
    let Identity::BuildCondition {
        condition,
        context_owner,
    } = serde_json::from_str(key).ok()?
    else {
        return None;
    };
    (build_condition_key(condition.clone(), context_owner.clone()).ok()? == key)
        .then_some((condition, context_owner))
}

fn needs_owner(condition: &BuildCondition) -> bool {
    matches!(
        condition,
        BuildCondition::Fact(BuildFact::Count {
            subjects: CountedBuildFacts::OtherArchetypeClassFeats { .. },
            ..
        })
    )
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
    use atlas_foundry_model::generated::{Language as SourceLanguage, SenseConstructorParamsType};
    let condition = match target {
        Sense { sense } => {
            SenseConstructorParamsType::deserialize(serde_json::Value::String(sense.clone()))?;
            Requirement::Sense { sense }
        }
        Language { language } => {
            SourceLanguage::deserialize(serde_json::Value::String(language.clone()))?;
            Requirement::Language { language }
        }
        Speed { movement } => Requirement::HasSpeed { movement },
        _ => return Identity::Capability { target }.encode(),
    };
    Identity::BuildCondition {
        condition: BuildCondition::Character(condition),
        context_owner: None,
    }
    .encode()
}
pub fn capability(key: &str) -> Option<atlas_domain::Capability> {
    use super::CharacterRequirement as Requirement;
    use atlas_domain::Capability::*;
    let capability = match serde_json::from_str(key).ok()? {
        Identity::Capability { target } => target,
        Identity::BuildCondition {
            condition: BuildCondition::Character(requirement),
            context_owner: None,
        } => match requirement {
            Requirement::Sense { sense } => Sense { sense },
            Requirement::Language { language } => Language { language },
            Requirement::HasSpeed { movement } => Speed { movement },
            _ => return None,
        },
        _ => return None,
    };
    // Re-encoding checks canonical spelling and admits only supported catalog keys.
    (capability_key(capability.clone()).ok()? == key).then_some(capability)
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
                BuildCondition::Selection(
                    SelectionRequirement::ClassOption { option, .. }
                    | SelectionRequirement::NecromancerOption { option, .. },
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
                requirement: CastingRequirement::NamedSpell { record_key, .. },
                evidence: CastingEvidence::NamedSpell { text_range, .. },
            }) => Some((record_key, Some(*text_range))),
            Self::Test(EntryTest::BuildCondition {
                condition,
                name_range: Some(range),
                ..
            }) => Some((condition.referenced_record()?, Some(*range))),
            _ => None,
        }
    }

    /// Owner-dependent facts cannot be combined across records by Graph or Finder.
    fn subject_context<'a>(&self, owner: &'a RecordKey) -> Option<&'a RecordKey> {
        matches!(
            self,
            Self::Test(EntryTest::BuildCondition { condition, .. }) if needs_owner(condition)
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
            Self::Test(EntryTest::Casting { requirement, .. }) => Identity::Casting {
                requirement: casting_key(requirement.clone())?,
            },
            Self::Test(EntryTest::BuildCondition { condition, .. }) => {
                return build_condition_key(
                    condition.clone(),
                    self.subject_context(owner).cloned(),
                )
                .map(ProgressionSubject::Requirement)
                .map(Some);
            }
        };
        Ok(Some(ProgressionSubject::Requirement(identity.encode()?)))
    }
}

/// A lookup hint for links published before record-progression/v16. The
/// candidate is never sufficient for admission. Verify the original key
/// against a real occurrence on that candidate before following the link.
pub fn legacy_subject_candidate(key: &str) -> Option<String> {
    #[derive(Deserialize)]
    #[serde(tag = "kind", rename_all = "snake_case")]
    enum Historical {
        Casting {
            requirement: CastingRequirement,
        },
        BuildCondition {
            condition: BuildCondition,
            context_owner: RecordKey,
        },
    }
    let subject = match serde_json::from_str(key).ok()? {
        Historical::Casting {
            requirement:
                requirement @ CastingRequirement::NamedSpell {
                    qualification: Some(_),
                    ..
                },
        } => Identity::Casting {
            requirement: casting_key(requirement).ok()?,
        },
        Historical::BuildCondition {
            condition:
                condition @ BuildCondition::Selection(SelectionRequirement::KineticElementCount {
                    ..
                }),
            context_owner: _owner,
        } => Identity::BuildCondition {
            condition,
            context_owner: None,
        },
        _ => return None,
    };
    subject.encode().ok()
}

/// Reproduce only the two historical identities that changed, using the
/// original typed evidence rather than trusting an owner or trait in a URL.
pub fn legacy_subject_key(owner: &RecordKey, expression: &EntryCondition) -> Option<String> {
    let subject = match expression {
        EntryCondition::Test(EntryTest::Casting {
            requirement:
                requirement @ CastingRequirement::NamedSpell {
                    qualification: Some(_),
                    ..
                },
            ..
        }) => Identity::Casting {
            requirement: requirement.clone(),
        },
        EntryCondition::Test(EntryTest::BuildCondition {
            condition:
                condition @ BuildCondition::Selection(SelectionRequirement::KineticElementCount {
                    ..
                }),
            ..
        }) => Identity::BuildCondition {
            condition: condition.clone(),
            context_owner: Some(owner.clone()),
        },
        _ => return None,
    };
    subject.encode().ok()
}

fn casting_key(
    mut requirement: CastingRequirement,
) -> Result<CastingRequirement, serde_json::Error> {
    use CastingCriterion as C;
    // resolve_spell already checked the intrinsic trait on this exact spell.
    // The way the character has access to it is still a separate condition.
    if let CastingRequirement::NamedSpell { qualification, .. } = &mut requirement {
        *qualification = None;
    }
    if let CastingRequirement::Qualified { criterion } = &mut requirement {
        match criterion {
            C::ClassSpellList { traditions } | C::ClassCastingTradition { traditions } => {
                order(traditions)?
            }
            C::CastTradition { traditions } | C::InnateSpell { traditions, .. } => set(traditions)?,
            C::CastWithTrait { any_of } => set(any_of)?,
            _ => {}
        }
    }
    Ok(requirement)
}

fn build_key(mut condition: BuildCondition) -> Result<BuildCondition, serde_json::Error> {
    use BuildCondition as B;
    use BuildFact as F;
    use CompanionQualification as C;
    use CountedBuildFacts as Count;
    use QualifiedProficiencySubject as P;
    use SelectionRequirement as S;
    match condition {
        B::Selection(S::ElementalPhilosophy {
            ref mut accepted_philosophies,
            ..
        }) => set(accepted_philosophies)?,
        B::Selection(S::Tradition { ref mut any_of, .. }) => set(any_of)?,
        B::QualifiedProficiency {
            ref mut subject, ..
        } => match subject {
            P::ArmorBases { any_of } | P::WeaponsInGroups { any_of, .. } => set(any_of)?,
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
        B::Fact(F::UnarmedAttack { ref mut any_of, .. }) => set(any_of)?,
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
    Ok(condition)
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
    use atlas_domain::{
        DivineRequirement, ItemChoiceRequirement, NecromancerSelector, SelectedClassOption,
    };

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
    fn named_subjects_ignore_verified_traits_but_retain_the_spell_and_access() {
        use atlas_domain::{NamedSpellAccess as Access, SpellGrant, SpellQualification};
        let spell = |id: &str, qualification, access| {
            EntryCondition::Test(EntryTest::Casting {
                requirement: CastingRequirement::NamedSpell {
                    record_key: id.parse().unwrap(),
                    qualification,
                    access,
                },
                evidence: CastingEvidence::NamedSpell {
                    name: "Shield".into(),
                    operand_range: TextRange { start: 0, end: 15 },
                    text_range: TextRange { start: 9, end: 15 },
                    label: None,
                },
            })
        };
        let owner = "feats-srd:MappedRank000001".parse().unwrap();
        let id = "spells-srd:TVKNbcgTee19PXZR";
        let plain = spell(id, None, None);
        let cantrip = spell(id, Some(SpellQualification::Cantrip), None);
        let old = legacy_subject_key(&owner, &cantrip).unwrap();
        assert_eq!(legacy_subject_key(&owner, &plain), None);
        assert_eq!(legacy_subject_candidate(&old), Some(subject(plain.clone())));
        assert_eq!(subject(plain.clone()), subject(cantrip));
        assert_ne!(
            subject(plain),
            subject(spell("spells-srd:tVKNbcgTee19PXZR", None, None))
        );

        let mut keys = std::collections::BTreeSet::new();
        for access in [
            None,
            Some(Access::InRepertoire),
            Some(Access::FromSpellSlot),
            Some(Access::Granted {
                grant: SpellGrant::Devotion,
            }),
            Some(Access::Granted {
                grant: SpellGrant::Order,
            }),
        ] {
            let qualified = spell(
                "spells-srd:zNN9212H2FGfM7VS",
                Some(SpellQualification::Focus),
                access,
            );
            let key = subject(spell("spells-srd:zNN9212H2FGfM7VS", None, access));
            let old = legacy_subject_key(&owner, &qualified).unwrap();
            assert_eq!(legacy_subject_candidate(&old).as_ref(), Some(&key));
            assert_eq!(legacy_subject_candidate(&key), None);
            assert_eq!(subject(qualified), key);
            assert!(keys.insert(key));
        }
    }

    #[test]
    fn element_counts_are_shared_but_counts_of_other_feats_are_relative() {
        use atlas_domain::CountRequirement::{AtLeast, Exactly};
        let one = "feats-srd:MappedRank000001".parse().unwrap();
        let two = "feats-srd:MappedRank000002".parse().unwrap();
        let test = |condition| {
            EntryCondition::Test(EntryTest::BuildCondition {
                condition,
                label: "count".into(),
                name_range: None,
            })
        };
        let elements = |count| {
            test(BuildCondition::Selection(
                SelectionRequirement::KineticElementCount { count },
            ))
        };
        let exact = elements(Exactly { count: 1 });
        assert_eq!(
            exact.progression_subject(&one).unwrap(),
            exact.progression_subject(&two).unwrap()
        );
        assert_ne!(
            subject(exact.clone()),
            subject(elements(AtLeast { count: 1 }))
        );
        assert_ne!(
            subject(exact.clone()),
            subject(elements(Exactly { count: 2 }))
        );
        let old_one = legacy_subject_key(&one, &exact).unwrap();
        let old_two = legacy_subject_key(&two, &exact).unwrap();
        assert_ne!(old_one, old_two);
        for old in [old_one, old_two] {
            assert_eq!(legacy_subject_candidate(&old), Some(subject(exact.clone())));
        }
        let other = test(BuildCondition::Fact(BuildFact::Count {
            subjects: CountedBuildFacts::OtherArchetypeClassFeats {
                dedication: "feats-srd:Dedication000001".parse().unwrap(),
                candidate: one.clone(),
            },
            count: AtLeast { count: 2 },
        }));
        assert_eq!(other.subject_context(&one), Some(&one));
        assert_eq!(legacy_subject_key(&one, &other), None);
    }

    #[test]
    fn class_keys_preserve_the_selector_and_exact_option_only() {
        let record_key: RecordKey = "classfeatures:ChoiceOption0001".parse().unwrap();
        let option = ConditionReference {
            record_key: record_key.clone(),
        };
        let expression = |condition| {
            subject(EntryCondition::Test(EntryTest::BuildCondition {
                condition,
                label: "display".into(),
                name_range: Some(TextRange { start: 0, end: 5 }),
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
            },
        ));
        let spell = subject(EntryCondition::Test(EntryTest::Casting {
            requirement: CastingRequirement::NamedSpell {
                record_key,
                qualification: None,
                access: None,
            },
            evidence: CastingEvidence::NamedSpell {
                name: "title".into(),
                operand_range: TextRange { start: 0, end: 12 },
                text_range: TextRange { start: 0, end: 5 },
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
                },
                evidence: CastingEvidence::Authored {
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
    fn implicit_item_choices_keep_their_subject_without_an_inline_link() {
        let key: RecordKey = "feats-srd:ChoiceOption0001".parse().unwrap();
        let choice = |label: &str, name_range| {
            EntryCondition::Test(EntryTest::BuildCondition {
                condition: BuildCondition::Selection(SelectionRequirement::ItemChoice {
                    source: key.clone(),
                    choice: ItemChoiceRequirement::IruxiClaw,
                }),
                label: label.to_owned(),
                name_range,
            })
        };
        let range = TextRange { start: 10, end: 25 };
        let named = choice("claw from Iruxi Armaments", Some(range));
        let implied = choice("claw", None);
        assert_eq!(named.linked_record(), Some((&key, Some(range))));
        assert_eq!(implied.linked_record(), None);
        assert_eq!(subject(named), subject(implied));
    }

    #[test]
    fn qualified_subjects_have_one_key_regardless_of_display_order() {
        let key = |groups: &[&str]| {
            subject(EntryCondition::Test(EntryTest::BuildCondition {
                condition: BuildCondition::QualifiedProficiency {
                    subject: QualifiedProficiencySubject::WeaponsInGroups {
                        any_of: groups.iter().map(|group| group.to_string()).collect(),
                        usage: None,
                    },
                    minimum: Trained,
                },
                label: groups.join(" or "),
                name_range: None,
            }))
        };
        let expected = key(&["bow", "firearm"]);
        assert_eq!(key(&["firearm", "bow", "firearm"]), expected);
        assert_eq!(
            expected,
            r#"{"condition":{"kind":"qualified_proficiency","requirement":{"minimum":"trained","subject":{"any_of":["bow","firearm"],"kind":"weapons_in_groups"}}},"kind":"build_condition"}"#
        );
    }

    #[test]
    fn virtual_capabilities_reject_unknown_source_tokens() {
        use atlas_domain::Capability::*;
        for (target, token) in [
            (
                Sense {
                    sense: "darkvision".into(),
                },
                "darkvision",
            ),
            (
                Language {
                    language: "sphinx".into(),
                },
                "sphinx",
            ),
        ] {
            let key = capability_key(target.clone()).unwrap();
            assert_eq!(capability(&key), Some(target));
            assert_eq!(capability(&key.replace(token, "unknown-token")), None);
        }
    }

    #[test]
    fn speed_declarations_share_the_prerequisite_key_and_search_vocabulary() {
        use crate::progression::outcomes::admission::Capability as Declaration;
        use atlas_domain::Capability::Speed;
        for token in ["burrow", "climb", "fly", "swim"] {
            let declaration = serde_json::json!({"kind":"speed","movement":token,"floors":[]});
            let Declaration::Speed { movement, .. } = serde_json::from_value(declaration).unwrap()
            else {
                panic!("expected a speed declaration")
            };
            let target = Speed { movement };
            assert_eq!(target.search_term(), format!("{token} speed"));
            let key = capability_key(target.clone()).unwrap();
            assert_eq!(capability(&key), Some(target));
            assert_eq!(capability(&key.replace(token, "unknown-token")), None);
        }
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
