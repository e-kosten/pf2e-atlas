use super::proficiency_rank_label;
use atlas_app_model::{
    ProgressionCastingRequirementView, ProgressionCompanionQualificationView,
    ProgressionCompanionSize, ProgressionConditionFamily, ProgressionConditionView,
    ProgressionCountSubjectsView, ProgressionFeatCategory, ProgressionRequirementBody,
};
use atlas_domain::{ProficiencyRank, ProficiencySubject, RankComparison};
use atlas_foundry_model::generated::{FeatSystemSourceCategory, PhysicalSystemSourceSize};
use atlas_record::progression::{
    BuildCondition, BuildFact, CastingRequirement, CompanionQualification, CountRequirement,
    CountedBuildFacts, DivineRequirement, PrerequisiteExpression, QualifiedCompanionRequirement,
    SelectionRequirement,
};

/// Only qualified class-feature links need the original text span. Resolve
/// those fields together for the selected page, including grouped options.
#[derive(Default)]
pub(super) struct QualifiedClauses(
    std::collections::BTreeMap<atlas_domain::RecordKey, std::collections::BTreeMap<String, String>>,
);

impl QualifiedClauses {
    pub(super) fn load(
        reader: &atlas_search::AtlasRetrievalService,
        records: &std::collections::BTreeMap<
            atlas_domain::RecordKey,
            atlas_record::progression::ProgressionRecord,
        >,
    ) -> crate::AppServiceResult<Self> {
        let mut fields = Vec::new();
        for record in records.values() {
            for (i, clause) in record.requirements.iter().enumerate() {
                let mut needs_span = false;
                clause.visit_nodes(i, |node,_,_,_| {
                    needs_span |= matches!(node, PrerequisiteExpression::Record {
                        record_key, evidence: atlas_record::progression::PrerequisiteEvidence::QualifiedTitle, text_range: Some(_), ..
                    } if record_key.pack().as_str()=="classfeatures");
                });
                if needs_span {
                    fields.push(clause.locator.clone());
                }
            }
        }
        let mut clauses = Self::default();
        for batch in fields.chunks(256) {
            for field in reader.read_content(batch)?.fields {
                if field.locator.owners.is_empty()
                    && let Some(html) = field.html
                    && let Ok(text) = atlas_record::source_content::prepared_plain_text(&html)
                {
                    clauses
                        .0
                        .entry(field.locator.record)
                        .or_default()
                        .insert(field.locator.field, text);
                }
            }
        }
        Ok(clauses)
    }

    pub(super) fn text(
        &self,
        locator: &atlas_record::source_content::SourceContentLocator,
    ) -> Option<&str> {
        self.0
            .get(&locator.record)?
            .get(&locator.field)
            .map(String::as_str)
    }
}

pub(super) fn body(
    expression: &PrerequisiteExpression,
    clause: Option<&str>,
) -> ProgressionRequirementBody {
    use PrerequisiteExpression as Source;
    use ProgressionRequirementBody as View;
    use atlas_app_model::ProgressionRecordQualification as Qualification;
    use atlas_record::progression::PrerequisiteEvidence::QualifiedTitle;
    match expression {
        Source::AllOf { .. } => View::AllOf {
            children: Vec::new(),
        },
        Source::AnyOf { .. } => View::AnyOf {
            children: Vec::new(),
        },
        Source::Record {
            record_key,
            evidence,
            ..
        } => View::Record {
            qualification: match evidence {
                // These producers resolve a named identity. Extra conditions
                // (a cleric's font, for example) have separate sibling leaves.
                QualifiedTitle
                    if matches!(
                        record_key.pack().as_str(),
                        "feats-srd" | "classes" | "heritages"
                    ) =>
                {
                    Qualification::QualifiedIdentity
                }
                QualifiedTitle
                    if clause.is_some_and(|text| {
                        atlas_record::progression::access::qualification::is_muse_requirement(
                            expression, text,
                        )
                    }) =>
                {
                    Qualification::Muse
                }
                QualifiedTitle => Qualification::Other,
                _ => Qualification::Plain,
            },
            record_key: record_key.to_string(),
        },
        Source::Proficiency { subject, minimum } => proficiency(subject, *minimum),
        Source::DistinctSkillProficiencies { skills, minimums } => View::DistinctSkills {
            skills: *skills,
            minimums: *minimums,
        },
        Source::AttributeMinimum {
            attribute: value,
            minimum,
        } => View::AttributeMinimum {
            attribute: *value,
            minimum: *minimum,
        },
        Source::Casting { requirement } => View::Casting {
            requirement: casting(requirement),
        },
        Source::Companion { capability, .. } => View::Companion {
            capability: *capability,
        },
        Source::BuildCondition {
            condition: value, ..
        } => View::Condition {
            condition: condition(value),
        },
        Source::Unresolved { text }
            if atlas_record::source_content::is_intact_prepared_text(text) =>
        {
            View::AuthoredText {}
        }
        Source::Unresolved { .. } => View::Unavailable {},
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

fn casting(requirement: &CastingRequirement) -> ProgressionCastingRequirementView {
    use CastingRequirement as Source;
    use ProgressionCastingRequirementView as View;
    match requirement {
        Source::FocusPool => View::FocusPool {},
        Source::SpellSlots => View::SpellSlots {},
        Source::Spells => View::Spells {},
        Source::FocusSpells => View::FocusSpells {},
        Source::SpellcastingClassFeature => View::SpellcastingClassFeature {},
        Source::NamedSpell {
            record_key,
            qualification,
            access,
            ..
        } => View::NamedSpell {
            record_key: record_key.to_string(),
            qualification: *qualification,
            access: *access,
        },
        Source::Qualified { criterion, .. } => View::Qualified {
            criterion: criterion.clone(),
        },
    }
}

fn condition(condition: &BuildCondition) -> ProgressionConditionView {
    use BuildCondition as Source;
    use ProgressionConditionFamily as Family;
    use ProgressionConditionView as View;
    let family = match condition {
        Source::Selection(SelectionRequirement::ClassOption { selector, option }) => {
            return View::ClassOption {
                selector: *selector,
                record_key: option.record_key.to_string(),
            };
        }
        Source::Selection(SelectionRequirement::HeritageExcept { excluded }) => {
            return View::HeritageExcept {
                excluded: excluded.to_string(),
            };
        }
        Source::Fact(BuildFact::Count { subjects, count }) => {
            let (comparison, count) = count_threshold(*count);
            return View::Count {
                subjects: count_subjects(subjects),
                comparison,
                count,
            };
        }
        Source::Divine(DivineRequirement::HasFont { font }) => {
            return View::HasFont { font: *font };
        }
        Source::Divine(DivineRequirement::DeityOffersFont { font }) => {
            return View::DeityOffersFont { font: *font };
        }
        Source::QualifiedCompanion(requirement) => {
            return match requirement {
                QualifiedCompanionRequirement::Has {
                    companion,
                    qualification,
                } => View::HasCompanion {
                    companion: *companion,
                    qualification: qualification.as_ref().map(companion_qualification),
                },
                QualifiedCompanionRequirement::Count { companion, count } => {
                    let (comparison, count) = count_threshold(*count);
                    View::CompanionCount {
                        companion: *companion,
                        comparison,
                        count,
                    }
                }
            };
        }
        Source::Selection(_) => Family::Selection,
        Source::Divine(_) => Family::Divine,
        Source::Character(_) => Family::Character,
        Source::QualifiedProficiency { .. } => Family::QualifiedProficiency,
        Source::Fact(_) => Family::BuildFact,
    };
    View::PresentationOnly { family }
}

fn count_threshold(count: CountRequirement) -> (RankComparison, u8) {
    match count {
        CountRequirement::Exactly { count } => (RankComparison::Exact, count),
        CountRequirement::AtLeast { count } => (RankComparison::AtLeast, count),
    }
}

fn count_subjects(subjects: &CountedBuildFacts) -> ProgressionCountSubjectsView {
    use CountedBuildFacts as Source;
    use ProgressionCountSubjectsView as View;
    match subjects {
        Source::OwnedRecords { options } => View::OwnedRecords {
            options: options.iter().map(ToString::to_string).collect(),
        },
        Source::OtherArchetypeClassFeats {
            dedication,
            candidate,
        } => View::OtherArchetypeClassFeats {
            dedication: dedication.to_string(),
            candidate: candidate.to_string(),
        },
        Source::OwnedFeatsWithTraits { traits, category } => View::OwnedFeatsWithTraits {
            traits: traits.iter().map(ToString::to_string).collect(),
            category: category.map(feat_category),
        },
        Source::AnimistStances => View::AnimistStances {},
        Source::AvailableStances => View::AvailableStances {},
        Source::AncestryFeatPools => View::AncestryFeatPools {},
    }
}

fn companion_qualification(
    qualifier: &CompanionQualification,
) -> ProgressionCompanionQualificationView {
    use CompanionQualification as Source;
    use ProgressionCompanionQualificationView as View;
    match qualifier {
        Source::Mature => View::Mature {},
        Source::Advanced => View::Advanced {},
        Source::NimbleOrSavage => View::NimbleOrSavage {},
        Source::Specialized => View::Specialized {},
        Source::MinimumSize { size } => View::MinimumSize {
            size: companion_size(*size),
        },
        Source::Horse => View::Horse {},
        Source::Wings => View::Wings {},
        Source::UnarmedAttackName { any_of } => View::UnarmedAttackName {
            any_of: any_of.clone(),
        },
        Source::UnarmedAttackTrait { any_of } => View::UnarmedAttackTrait {
            any_of: any_of.iter().map(ToString::to_string).collect(),
        },
        Source::DamagingSupportBenefit => View::DamagingSupportBenefit {},
        Source::MountSpecialAbility => View::MountSpecialAbility {},
    }
}

fn companion_size(value: PhysicalSystemSourceSize) -> ProgressionCompanionSize {
    match value {
        PhysicalSystemSourceSize::Tiny => ProgressionCompanionSize::Tiny,
        PhysicalSystemSourceSize::Sm => ProgressionCompanionSize::Small,
        PhysicalSystemSourceSize::Med => ProgressionCompanionSize::Medium,
        PhysicalSystemSourceSize::Lg => ProgressionCompanionSize::Large,
        PhysicalSystemSourceSize::Huge => ProgressionCompanionSize::Huge,
        PhysicalSystemSourceSize::Grg => ProgressionCompanionSize::Gargantuan,
    }
}

fn feat_category(value: FeatSystemSourceCategory) -> ProgressionFeatCategory {
    match value {
        FeatSystemSourceCategory::Ancestry => ProgressionFeatCategory::Ancestry,
        FeatSystemSourceCategory::Ancestryfeature => ProgressionFeatCategory::AncestryFeature,
        FeatSystemSourceCategory::Bonus => ProgressionFeatCategory::Bonus,
        FeatSystemSourceCategory::Calling => ProgressionFeatCategory::Calling,
        FeatSystemSourceCategory::Class => ProgressionFeatCategory::Class,
        FeatSystemSourceCategory::Classfeature => ProgressionFeatCategory::ClassFeature,
        FeatSystemSourceCategory::Curse => ProgressionFeatCategory::Curse,
        FeatSystemSourceCategory::Deityboon => ProgressionFeatCategory::DeityBoon,
        FeatSystemSourceCategory::General => ProgressionFeatCategory::General,
        FeatSystemSourceCategory::Pfsboon => ProgressionFeatCategory::PfsBoon,
        FeatSystemSourceCategory::Skill => ProgressionFeatCategory::Skill,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_domain::{CastingCriterion, DistinctSkillSet};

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
            let expression = PrerequisiteExpression::Casting {
                requirement: CastingRequirement::Qualified {
                    criterion: criterion.clone(),
                    label: "Can cast spells".into(),
                },
            };
            assert_eq!(
                body(&expression, None),
                ProgressionRequirementBody::Casting {
                    requirement: ProgressionCastingRequirementView::Qualified { criterion },
                }
            );
        }
    }

    #[test]
    fn distinct_skills_and_authored_text_keep_their_leaf_classes() {
        let requirement = PrerequisiteExpression::DistinctSkillProficiencies {
            skills: DistinctSkillSet::ArcanaOrNature,
            minimums: [ProficiencyRank::Master, ProficiencyRank::Expert],
        };
        assert_eq!(
            body(&requirement, None),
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
                body(
                    &PrerequisiteExpression::Unresolved { text: text.into() },
                    None
                ),
                expected
            );
        }
    }
}
