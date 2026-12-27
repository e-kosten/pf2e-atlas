use super::proficiency_rank_label;
use atlas_app_model::ProgressionRequirementBody;
use atlas_domain::{ProficiencyRank, ProficiencySubject};
use atlas_record::progression::{EntryCondition, EntryTest};

pub(super) fn body(expression: &EntryCondition) -> ProgressionRequirementBody {
    use EntryCondition as Source;
    use ProgressionRequirementBody as View;
    use atlas_app_model::ProgressionRecordQualification as Qualification;
    use atlas_record::progression::PrerequisiteEvidence::QualifiedTitle;
    match expression {
        Source::All(_) => View::AllOf {
            children: Vec::new(),
        },
        Source::Any(_) => View::AnyOf {
            children: Vec::new(),
        },
        Source::Test(EntryTest::Record {
            record_key,
            evidence,
            ..
        }) => View::Record {
            qualification: match evidence {
                atlas_record::progression::PrerequisiteEvidence::QualifiedIdentity => {
                    Qualification::QualifiedIdentity
                }
                QualifiedTitle => Qualification::Other,
                _ => Qualification::Plain,
            },
            record_key: record_key.to_string(),
        },
        Source::Test(EntryTest::Proficiency { subject, minimum }) => proficiency(subject, *minimum),
        Source::Test(EntryTest::DistinctSkillProficiencies { skills, minimums }) => {
            View::DistinctSkills {
                skills: *skills,
                minimums: *minimums,
            }
        }
        Source::Test(EntryTest::AttributeMinimum {
            attribute: value,
            minimum,
        }) => View::AttributeMinimum {
            attribute: *value,
            minimum: *minimum,
        },
        Source::Test(EntryTest::Casting { requirement, .. }) => View::Casting {
            requirement: requirement.clone(),
        },
        Source::Test(EntryTest::Companion { capability, .. }) => View::Companion {
            capability: *capability,
        },
        Source::Test(EntryTest::BuildCondition { condition, .. }) => View::Condition {
            condition: condition.clone(),
        },
        Source::Test(EntryTest::Unresolved { text })
            if atlas_record::source_content::is_intact_prepared_text(text) =>
        {
            View::AuthoredText {}
        }
        Source::Test(EntryTest::Unresolved { .. }) | Source::Not(_) => View::Unavailable {},
    }
}

pub(super) fn proficiency(
    subject: &ProficiencySubject,
    minimum: ProficiencyRank,
) -> ProgressionRequirementBody {
    ProgressionRequirementBody::Proficiency {
        subject: subject.clone(),
        minimum,
        rank_label: proficiency_rank_label(minimum).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_domain::{
        BuildCondition, BuildFact, CastingCriterion, CastingRequirement, CharacterRequirement,
        CountRequirement, DistinctSkillSet, DivineRequirement, QualifiedProficiencySubject,
        RankComparison, Sanctification, SelectionRequirement,
    };
    use atlas_record::progression::CastingEvidence;

    #[test]
    fn equal_authored_labels_preserve_distinct_cast_rank_and_slot_criteria() {
        for (minimum, comparison, from_slots) in [
            (3, RankComparison::Exact, false),
            (6, RankComparison::AtLeast, true),
        ] {
            let criterion = CastingCriterion::CastRank {
                rank: minimum,
                comparison,
                from_slots,
            };
            let expression = EntryCondition::Test(EntryTest::Casting {
                requirement: CastingRequirement::Qualified {
                    criterion: criterion.clone(),
                },
                evidence: CastingEvidence::Authored {
                    label: "Can cast spells".into(),
                },
            });
            assert_eq!(
                body(&expression),
                ProgressionRequirementBody::Casting {
                    requirement: CastingRequirement::Qualified { criterion },
                }
            );
        }
    }

    #[test]
    fn distinct_skills_and_authored_text_keep_their_leaf_classes() {
        let requirement = EntryCondition::Test(EntryTest::DistinctSkillProficiencies {
            skills: DistinctSkillSet::ArcanaOrNature,
            minimums: [ProficiencyRank::Master, ProficiencyRank::Expert],
        });
        assert_eq!(
            body(&requirement),
            ProgressionRequirementBody::DistinctSkills {
                skills: DistinctSkillSet::ArcanaOrNature,
                minimums: [ProficiencyRank::Master, ProficiencyRank::Expert],
            }
        );
        for (text, expected) in [
            (
                "by GM decision",
                ProgressionRequirementBody::AuthoredText {},
            ),
            (
                "part of Reference unavailable",
                ProgressionRequirementBody::Unavailable {},
            ),
        ] {
            assert_eq!(
                body(&EntryCondition::Test(EntryTest::Unresolved {
                    text: text.into()
                })),
                expected
            );
        }
    }

    #[test]
    fn condition_operands_survive_without_parser_ranges_or_label_inference() {
        let examples = [
            (
                BuildCondition::Character(CharacterRequirement::MaximumBaseClassHpPerLevel {
                    hit_points: 8,
                }),
                serde_json::json!({"kind":"character","requirement":{"kind":"maximum_base_class_hp_per_level","hit_points":8}}),
            ),
            (
                BuildCondition::Selection(SelectionRequirement::KineticElementCount {
                    count: CountRequirement::Exactly { count: 2 },
                }),
                serde_json::json!({"kind":"selection","requirement":{"kind":"kinetic_element_count","count":{"kind":"exactly","count":2}}}),
            ),
            (
                BuildCondition::Divine(DivineRequirement::LacksSanctification {
                    sanctification: Sanctification::Holy,
                }),
                serde_json::json!({"kind":"divine","requirement":{"kind":"lacks_sanctification","sanctification":"holy"}}),
            ),
            (
                BuildCondition::QualifiedProficiency {
                    subject: QualifiedProficiencySubject::AnySavingThrow,
                    minimum: ProficiencyRank::Expert,
                },
                serde_json::json!({"kind":"qualified_proficiency","requirement":{"subject":{"kind":"any_saving_throw"},"minimum":"expert"}}),
            ),
            (
                BuildCondition::Fact(BuildFact::SneakAttackDice { minimum_d6: 2 }),
                serde_json::json!({"kind":"fact","requirement":{"kind":"sneak_attack_dice","minimum_d6":2}}),
            ),
        ];
        for (source, expected) in examples {
            let projected = body(&EntryCondition::Test(EntryTest::BuildCondition {
                condition: source.clone(),
                label: "Authored text".into(),
                name_range: None,
            }));
            let ProgressionRequirementBody::Condition { condition } = projected else {
                panic!()
            };
            assert_eq!(serde_json::to_value(&condition).unwrap(), expected);
            assert_eq!(
                serde_json::from_value::<BuildCondition>(expected).unwrap(),
                source
            );
        }
    }
}
