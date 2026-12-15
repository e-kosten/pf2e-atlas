use super::proficiency_rank_label;
use atlas_app_model::{
    ProgressionCastingRequirementView, ProgressionCompanionQualificationView,
    ProgressionConditionView, ProgressionCountSubjectsView, ProgressionFeatCategory,
    ProgressionMovement, ProgressionQualifiedSubject, ProgressionRequirementBody,
    ProgressionSanctification, ProgressionSize,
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
        } => match condition(value) {
            Some(condition) => View::Condition { condition },
            None => View::Unavailable {},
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

use crate::presentation::source_token;
use atlas_foundry_model::generated::{LabeledSpeedType, Sanctification};
use atlas_record::progression::{CharacterRequirement, QualifiedProficiencySubject};

fn movement_view(movement: LabeledSpeedType) -> ProgressionMovement {
    match movement {
        LabeledSpeedType::Burrow => ProgressionMovement::Burrow,
        LabeledSpeedType::Climb => ProgressionMovement::Climb,
        LabeledSpeedType::Fly => ProgressionMovement::Fly,
        LabeledSpeedType::Swim => ProgressionMovement::Swim,
    }
}
fn sanctification_view(value: Sanctification) -> ProgressionSanctification {
    match value {
        Sanctification::Holy => ProgressionSanctification::Holy,
        Sanctification::Unholy => ProgressionSanctification::Unholy,
    }
}

// Source enums for open catalogs serialize to canonical keys. Keep their role
// in the tagged subject, and never recover them from the rendered clause.
fn qualified_subject(subject: &QualifiedProficiencySubject) -> Option<ProgressionQualifiedSubject> {
    use ProgressionQualifiedSubject as V;
    use QualifiedProficiencySubject as S;
    Some(match subject {
        S::WeaponBase { base } => V::WeaponBase {
            base: source_token(base)?,
        },
        S::ArmorBases { any_of } => V::ArmorBases {
            any_of: any_of.iter().map(source_token).collect::<Option<_>>()?,
        },
        S::AnyWeapon => V::AnyWeapon {},
        S::AnyWeaponOrUnarmed => V::AnyWeaponOrUnarmed {},
        S::WeaponsInGroups { any_of, usage } => V::WeaponsInGroups {
            any_of: any_of.iter().map(source_token).collect::<Option<_>>()?,
            usage: match usage {
                Some(value) => Some(source_token(value)?),
                None => None,
            },
        },
        S::WeaponsByBaseOrGroup { bases, groups } => V::WeaponsByBaseOrGroup {
            bases: bases.iter().map(source_token).collect::<Option<_>>()?,
            groups: groups.iter().map(source_token).collect::<Option<_>>()?,
        },
        S::UnconventionalWeaponrySelection => V::UnconventionalWeaponrySelection {},
        S::AnySavingThrow => V::AnySavingThrow {},
    })
}
fn condition(condition: &BuildCondition) -> Option<ProgressionConditionView> {
    use BuildCondition as Source;
    use ProgressionConditionView as View;
    Some(match condition {
        Source::QualifiedProficiency { subject, minimum } => View::QualifiedProficiency {
            subject: qualified_subject(subject)?,
            minimum: *minimum,
        },
        Source::Selection(requirement) => match requirement {
            SelectionRequirement::Werecreature { werecreature_type } => View::Werecreature {
                werecreature_type: *werecreature_type,
            },
            SelectionRequirement::ElementalPhilosophy {
                element,
                accepted_philosophies,
            } => View::ElementalPhilosophy {
                element: *element,
                accepted_philosophies: accepted_philosophies.clone(),
            },
            SelectionRequirement::KineticElementCount { count } => View::KineticElementCount {
                comparison: count_threshold(*count).0,
                count: count_threshold(*count).1,
            },
            SelectionRequirement::NecromancerOption { selector, option } => {
                View::NecromancerOption {
                    selector: *selector,
                    record_key: option.record_key.to_string(),
                }
            }
            SelectionRequirement::MagaambyanAffiliation { branch } => {
                View::MagaambyanAffiliation { branch: *branch }
            }
            SelectionRequirement::VersatileHeritage => View::VersatileHeritage {},
            SelectionRequirement::HeritageExcept { excluded } => View::HeritageExcept {
                excluded: excluded.to_string(),
            },
            SelectionRequirement::HeritageOfAncestry { ancestry } => View::HeritageOfAncestry {
                ancestry: ancestry.to_string(),
            },
            SelectionRequirement::KitsuneAlternateForm { form } => {
                View::KitsuneAlternateForm { form: *form }
            }
            SelectionRequirement::ItemChoice { source, choice, .. } => View::ItemChoice {
                source: source.to_string(),
                choice: *choice,
            },
            SelectionRequirement::ClassOption { selector, option } => View::ClassOption {
                selector: *selector,
                record_key: option.record_key.to_string(),
            },
            SelectionRequirement::AnyOracleMystery => View::AnyOracleMystery {},
            SelectionRequirement::Tradition { selector, any_of } => View::Tradition {
                selector: *selector,
                any_of: any_of.clone(),
            },
        },
        Source::Character(requirement) => match requirement {
            CharacterRequirement::Sense { sense } => View::Sense {
                sense: source_token(sense)?,
            },
            CharacterRequirement::Size { size } => View::Size {
                size: size_view(*size),
            },
            CharacterRequirement::HasSpeed { movement } => View::HasSpeed {
                movement: movement_view(*movement),
            },
            CharacterRequirement::LacksSpeed { movement } => View::LacksSpeed {
                movement: movement_view(*movement),
            },
            CharacterRequirement::MinimumSpeed { movement, feet } => View::MinimumSpeed {
                movement: movement_view(*movement),
                feet: *feet,
            },
            CharacterRequirement::Language { language } => View::Language {
                language: source_token(language)?,
            },
            CharacterRequirement::LanguageCount { minimum } => {
                View::LanguageCount { minimum: *minimum }
            }
            CharacterRequirement::MaximumBaseClassHpPerLevel { hit_points } => {
                View::MaximumBaseClassHpPerLevel {
                    hit_points: *hit_points,
                }
            }
            CharacterRequirement::Trait { trait_key } => View::Trait {
                trait_key: trait_key.to_string(),
            },
            CharacterRequirement::KnownDiacriticRunes { count } => View::KnownDiacriticRunes {
                comparison: count_threshold(*count).0,
                count: count_threshold(*count).1,
            },
        },
        Source::Divine(requirement) => match requirement {
            DivineRequirement::FollowsADeity => View::FollowsADeity {},
            DivineRequirement::NoPatronDeity => View::NoPatronDeity {},
            DivineRequirement::SelectedDeity { deity } => View::SelectedDeity {
                deity: deity.record_key.to_string(),
            },
            DivineRequirement::Worships { deity } => View::Worships {
                deity: deity.record_key.to_string(),
            },
            DivineRequirement::FollowsPhilosophy { philosophy } => View::FollowsPhilosophy {
                philosophy: philosophy.record_key.to_string(),
            },
            DivineRequirement::DoesNotWorship { deity } => View::DoesNotWorship {
                deity: deity.to_string(),
            },
            DivineRequirement::HasFont { font } => View::HasFont { font: *font },
            DivineRequirement::DeityOffersFont { font } => View::DeityOffersFont { font: *font },
            DivineRequirement::DeityOffersBothFonts => View::DeityOffersBothFonts {},
            DivineRequirement::DeityListsSanctification => View::DeityListsSanctification {},
            DivineRequirement::IsSanctified { sanctification } => View::IsSanctified {
                sanctification: sanctification_view(*sanctification),
            },
            DivineRequirement::LacksSanctification { sanctification } => {
                View::LacksSanctification {
                    sanctification: sanctification_view(*sanctification),
                }
            }
            DivineRequirement::NeitherSanctification => View::NeitherSanctification {},
        },
        Source::Fact(requirement) => match requirement {
            BuildFact::UnarmedAttack { scope, any_of } => View::UnarmedAttack {
                scope: *scope,
                any_of: any_of.clone(),
            },
            BuildFact::PoisonStrikeFromNagajiHeritageOrFeat => {
                View::PoisonStrikeFromNagajiHeritageOrFeat {}
            }
            BuildFact::WerecreatureAnimalSizeExcept { excluded } => {
                View::WerecreatureAnimalSizeExcept {
                    excluded: size_view(*excluded),
                }
            }
            BuildFact::WerecreatureAnimalSpeed { movement } => View::WerecreatureAnimalSpeed {
                movement: movement_view(*movement),
            },
            BuildFact::WerecreatureAnimalLandSpeedOnly => View::WerecreatureAnimalLandSpeedOnly {},
            BuildFact::PermanentWings => View::PermanentWings {},
            BuildFact::LacksDiseaseAndPoisonImmunity => View::LacksDiseaseAndPoisonImmunity {},
            BuildFact::LacksTraits { traits } => View::LacksTraits {
                traits: traits.iter().map(ToString::to_string).collect(),
            },
            BuildFact::LacksAction { action } => View::LacksAction {
                action: action.to_string(),
            },
            BuildFact::SpeakWithAnimalType => View::SpeakWithAnimalType {},
            BuildFact::AdvancedAlchemy => View::AdvancedAlchemy {},
            BuildFact::RageDamageTypeChangesWithInstinct => {
                View::RageDamageTypeChangesWithInstinct {}
            }
            BuildFact::ChampionReaction { effect } => View::ChampionReaction { effect: *effect },
            BuildFact::DeityFavoredWeaponIsSimpleOrUnarmed => {
                View::DeityFavoredWeaponIsSimpleOrUnarmed {}
            }
            BuildFact::DeityFavoredWeaponProficiency { minimum } => {
                View::DeityFavoredWeaponProficiency { minimum: *minimum }
            }
            BuildFact::DeityDivineSkillProficiency { minimum } => {
                View::DeityDivineSkillProficiency { minimum: *minimum }
            }
            BuildFact::WorshipsPsychopompUsher => View::WorshipsPsychopompUsher {},
            BuildFact::InitialDeedDrawsWeapon => View::InitialDeedDrawsWeapon {},
            BuildFact::InitialInnovationModification => View::InitialInnovationModification {},
            BuildFact::KineticAuraStanceImpulse => View::KineticAuraStanceImpulse {},
            BuildFact::AncestryWeaponAccessFromFeat => View::AncestryWeaponAccessFromFeat {},
            BuildFact::SneakAttackDice { minimum_d6 } => View::SneakAttackDice {
                minimum_d6: *minimum_d6,
            },
            BuildFact::PreciseStrikeFinisherDice { minimum_d6 } => {
                View::PreciseStrikeFinisherDice {
                    minimum_d6: *minimum_d6,
                }
            }
            BuildFact::ImplementGrantsReaction => View::ImplementGrantsReaction {},
            BuildFact::Count { subjects, count } => {
                let (comparison, count) = count_threshold(*count);
                View::Count {
                    subjects: count_subjects(subjects),
                    comparison,
                    count,
                }
            }
            BuildFact::AssuranceInRecallKnowledgeSkill {
                assurance, minimum, ..
            } => View::AssuranceInRecallKnowledgeSkill {
                assurance: assurance.to_string(),
                minimum: *minimum,
            },
        },
        Source::QualifiedCompanion(requirement) => match requirement {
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
        },
    })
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
            size: size_view(*size),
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

fn size_view(value: PhysicalSystemSourceSize) -> ProgressionSize {
    match value {
        PhysicalSystemSourceSize::Tiny => ProgressionSize::Tiny,
        PhysicalSystemSourceSize::Sm => ProgressionSize::Small,
        PhysicalSystemSourceSize::Med => ProgressionSize::Medium,
        PhysicalSystemSourceSize::Lg => ProgressionSize::Large,
        PhysicalSystemSourceSize::Huge => ProgressionSize::Huge,
        PhysicalSystemSourceSize::Grg => ProgressionSize::Gargantuan,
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

    #[test]
    fn condition_operands_survive_without_parser_ranges_or_label_inference() {
        let examples = [
            (
                BuildCondition::Character(CharacterRequirement::MaximumBaseClassHpPerLevel {
                    hit_points: 8,
                }),
                serde_json::json!({"kind":"maximum_base_class_hp_per_level","hit_points":8}),
            ),
            (
                BuildCondition::Selection(SelectionRequirement::KineticElementCount {
                    count: CountRequirement::Exactly { count: 2 },
                }),
                serde_json::json!({"kind":"kinetic_element_count","comparison":"exact","count":2}),
            ),
            (
                BuildCondition::Divine(DivineRequirement::LacksSanctification {
                    sanctification: Sanctification::Holy,
                }),
                serde_json::json!({"kind":"lacks_sanctification","sanctification":"holy"}),
            ),
            (
                BuildCondition::QualifiedProficiency {
                    subject: QualifiedProficiencySubject::AnySavingThrow,
                    minimum: ProficiencyRank::Expert,
                },
                serde_json::json!({"kind":"qualified_proficiency","subject":{"kind":"any_saving_throw"},"minimum":"expert"}),
            ),
            (
                BuildCondition::Fact(BuildFact::SneakAttackDice { minimum_d6: 2 }),
                serde_json::json!({"kind":"sneak_attack_dice","minimum_d6":2}),
            ),
        ];
        for (source, expected) in examples {
            let projected = condition(&source).unwrap();
            assert_eq!(serde_json::to_value(&projected).unwrap(), expected);
            assert_eq!(
                serde_json::from_value::<ProgressionConditionView>(expected).unwrap(),
                projected
            );
        }
    }
}
