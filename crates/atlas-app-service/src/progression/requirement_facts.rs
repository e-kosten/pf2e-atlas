use super::{occurrence::rank, proficiency_rank_label};
use atlas_app_model::{
    ProgressionAttribute, ProgressionCastingMode, ProgressionCastingRequirementView,
    ProgressionClassOption, ProgressionClassProficiency, ProgressionCompanionAttack,
    ProgressionCompanionKind, ProgressionCompanionQualificationView, ProgressionCompanionSize,
    ProgressionComparison, ProgressionConditionFamily, ProgressionConditionView,
    ProgressionCountSubjectsView, ProgressionDistinctSkillSet, ProgressionDivineFont,
    ProgressionFeatCategory, ProgressionInnateOriginView, ProgressionNamedSpellAccessView,
    ProgressionProficiencySubjectView, ProgressionRequirementFactView, ProgressionSave,
    ProgressionSkillGroup, ProgressionSpellGrant, ProgressionSpellQualification,
    ProgressionSpellTradition, ProgressionTraditionSkillSource,
};
use atlas_foundry_model::generated::{FeatSystemSourceCategory, PhysicalSystemSourceSize};
use atlas_record::progression::{
    Attribute, BuildCondition, BuildFact, CastingCriterion, CastingMode, CastingRequirement,
    CompanionAttackName, CompanionKind, CompanionQualification, CountRequirement,
    CountedBuildFacts, DistinctSkillSet, DivineFont, DivineRequirement, InnateSpellOrigin,
    NamedSpellAccess, PrerequisiteExpression, ProficiencyRank, ProficiencySubject,
    QualifiedCompanionRequirement, RankComparison, SelectedClassOption, SelectionRequirement,
    SkillGroup, SpellGrant, SpellQualification, SpellTradition, TraditionSkillSource,
};
use atlas_record::source_record::{ActorSave, ClassProficiency};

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

pub(super) fn leaf(
    expression: &PrerequisiteExpression,
    clause: Option<&str>,
) -> Option<ProgressionRequirementFactView> {
    use PrerequisiteExpression as Source;
    use ProgressionRequirementFactView as View;
    use atlas_app_model::ProgressionRecordQualification as Qualification;
    use atlas_record::progression::PrerequisiteEvidence::QualifiedTitle;
    Some(match expression {
        Source::AllOf { .. } | Source::AnyOf { .. } => return None,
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
            skills: distinct_skill_set(*skills),
            minimums: minimums.map(rank),
        },
        Source::AttributeMinimum {
            attribute: value,
            minimum,
        } => View::AttributeMinimum {
            attribute: attribute(*value),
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
        Source::Unresolved { .. } => return None,
    })
}

pub(super) fn proficiency(
    subject: &ProficiencySubject,
    minimum: ProficiencyRank,
) -> ProgressionRequirementFactView {
    use ProficiencySubject as Source;
    use ProgressionProficiencySubjectView as View;
    let subject = match subject {
        Source::Skill { name } => View::Skill { name: name.clone() },
        Source::Lore { name } => View::Lore { name: name.clone() },
        Source::SkillGroup { group } => View::SkillGroup {
            group: skill_group(*group),
        },
        Source::TraditionSkill { source } => View::TraditionSkill {
            source: tradition_skill_source(*source),
        },
        Source::Perception => View::Perception {},
        Source::SavingThrow { save: value } => View::SavingThrow { save: save(*value) },
        Source::ClassCategory { category } => View::ClassCategory {
            category: class_proficiency(*category),
        },
        Source::MartialFirearms => View::MartialFirearms {},
    };
    ProgressionRequirementFactView::Proficiency {
        subject,
        minimum: rank(minimum),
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
            qualification: qualification.map(spell_qualification),
            access: access.map(named_access),
        },
        Source::Qualified { criterion, .. } => casting_criterion(criterion),
    }
}

fn named_access(access: NamedSpellAccess) -> ProgressionNamedSpellAccessView {
    use ProgressionNamedSpellAccessView as View;
    match access {
        NamedSpellAccess::InRepertoire => View::InRepertoire {},
        NamedSpellAccess::FromSpellSlot => View::FromSpellSlot {},
        NamedSpellAccess::Granted { grant } => View::Granted {
            grant: spell_grant(grant),
        },
    }
}

fn innate_origin(value: &InnateSpellOrigin) -> ProgressionInnateOriginView {
    ProgressionInnateOriginView {
        ancestry: value.ancestry.to_string(),
        heritage_allowed: value.heritage_allowed,
    }
}

fn casting_criterion(criterion: &CastingCriterion) -> ProgressionCastingRequirementView {
    use CastingCriterion as Source;
    use ProgressionCastingRequirementView as View;
    match criterion {
        Source::ClassSpellList { traditions } => View::ClassSpellList {
            traditions: traditions.map(tradition),
        },
        Source::ClassCastingTradition { traditions } => View::ClassCastingTradition {
            traditions: traditions.map(tradition),
        },
        Source::ClassRepertoire => View::ClassRepertoire {},
        Source::UniformDailyPreparation => View::UniformDailyPreparation {},
        Source::Mode { mode } => View::Mode {
            mode: casting_mode(*mode),
        },
        Source::CastTradition { traditions } => View::CastTradition {
            traditions: traditions.iter().copied().map(tradition).collect(),
        },
        Source::CastRank {
            rank,
            comparison,
            from_slots,
        } => View::CastRank {
            rank: *rank,
            comparison: rank_comparison(*comparison),
            from_slots: *from_slots,
        },
        Source::CastWithTrait { any_of } => View::CastWithTrait {
            any_of: any_of.iter().map(ToString::to_string).collect(),
        },
        Source::InnateSpell { traditions, origin } => View::InnateSpell {
            traditions: traditions.iter().copied().map(tradition).collect(),
            origin: origin.as_ref().map(innate_origin),
        },
        Source::InnateSharesFocusTradition { origin } => View::InnateSharesFocusTradition {
            origin: innate_origin(origin),
        },
        Source::GrantedSpell { grant } => View::GrantedSpell {
            grant: spell_grant(*grant),
        },
        Source::CanLeadKnownRitual => View::CanLeadKnownRitual {},
        Source::HasSpellbook => View::HasSpellbook {},
        Source::SpellAttackAndDcProficiency { minimum } => View::SpellAttackAndDcProficiency {
            minimum: rank(*minimum),
        },
        Source::SummonInSpellbookOrRepertoire => View::SummonInSpellbookOrRepertoire {},
    }
}

fn condition(condition: &BuildCondition) -> ProgressionConditionView {
    use BuildCondition as Source;
    use ProgressionConditionFamily as Family;
    use ProgressionConditionView as View;
    let family = match condition {
        Source::Selection(SelectionRequirement::ClassOption { selector, option }) => {
            return View::ClassOption {
                selector: class_option(*selector),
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
            return View::HasFont {
                font: divine_font(*font),
            };
        }
        Source::Divine(DivineRequirement::DeityOffersFont { font }) => {
            return View::DeityOffersFont {
                font: divine_font(*font),
            };
        }
        Source::QualifiedCompanion(requirement) => {
            return match requirement {
                QualifiedCompanionRequirement::Has {
                    companion,
                    qualification,
                } => View::HasCompanion {
                    companion: companion_kind(*companion),
                    qualification: qualification.as_ref().map(companion_qualification),
                },
                QualifiedCompanionRequirement::Count { companion, count } => {
                    let (comparison, count) = count_threshold(*count);
                    View::CompanionCount {
                        companion: companion_kind(*companion),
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

fn count_threshold(count: CountRequirement) -> (ProgressionComparison, u8) {
    match count {
        CountRequirement::Exactly { count } => (ProgressionComparison::Exact, count),
        CountRequirement::AtLeast { count } => (ProgressionComparison::AtLeast, count),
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
            any_of: any_of.iter().copied().map(companion_attack).collect(),
        },
        Source::UnarmedAttackTrait { any_of } => View::UnarmedAttackTrait {
            any_of: any_of.iter().map(ToString::to_string).collect(),
        },
        Source::DamagingSupportBenefit => View::DamagingSupportBenefit {},
        Source::MountSpecialAbility => View::MountSpecialAbility {},
    }
}

macro_rules! map_enum {
    ($function:ident, $source:ident, $view:ident, [$($from:ident => $to:ident),+ $(,)?]) => {
        fn $function(value: $source) -> $view {
            match value {
                $($source::$from => $view::$to),+
            }
        }
    };
}
map_enum!(attribute, Attribute, ProgressionAttribute, [Strength => Strength, Dexterity => Dexterity, Constitution => Constitution, Intelligence => Intelligence, Wisdom => Wisdom, Charisma => Charisma]);
map_enum!(distinct_skill_set, DistinctSkillSet, ProgressionDistinctSkillSet, [ArcanaOrNature => ArcanaOrNature, MagicalTraditions => MagicalTraditions]);
map_enum!(skill_group, SkillGroup, ProgressionSkillGroup, [AnySkill => AnySkill, AnyLore => AnyLore, TerrainLore => TerrainLore, RecallKnowledge => RecallKnowledge, DecipherWriting => DecipherWriting]);
map_enum!(tradition_skill_source, TraditionSkillSource, ProgressionTraditionSkillSource, [BloodragerTradition => BloodragerTradition, SorcererBloodline => SorcererBloodline, SummonerEidolon => SummonerEidolon, WitchPatron => WitchPatron]);
map_enum!(save, ActorSave, ProgressionSave, [Fortitude => Fortitude, Reflex => Reflex, Will => Will]);
map_enum!(class_proficiency, ClassProficiency, ProgressionClassProficiency, [Simple => Simple, Martial => Martial, Advanced => Advanced, Unarmed => Unarmed, Unarmored => Unarmored, Light => Light, Medium => Medium, Heavy => Heavy]);
map_enum!(tradition, SpellTradition, ProgressionSpellTradition, [Arcane => Arcane, Divine => Divine, Occult => Occult, Primal => Primal]);
map_enum!(casting_mode, CastingMode, ProgressionCastingMode, [Prepared => Prepared, Repertoire => Repertoire]);
map_enum!(rank_comparison, RankComparison, ProgressionComparison, [Exact => Exact, AtLeast => AtLeast]);
map_enum!(spell_qualification, SpellQualification, ProgressionSpellQualification, [Cantrip => Cantrip, Focus => Focus]);
map_enum!(spell_grant, SpellGrant, ProgressionSpellGrant, [Bloodline => Bloodline, Curriculum => Curriculum, Devotion => Devotion, Domain => Domain, InitialRevelation => InitialRevelation, Order => Order, Warden => Warden]);
map_enum!(class_option, SelectedClassOption, ProgressionClassOption, [AnimisticPractice => AnimisticPractice, ChampionCause => ChampionCause, DruidOrder => DruidOrder, OracleMystery => OracleMystery, RogueRacket => RogueRacket, ClassArchetype => ClassArchetype]);
map_enum!(divine_font, DivineFont, ProgressionDivineFont, [Heal => Heal, Harm => Harm]);
map_enum!(companion_kind, CompanionKind, ProgressionCompanionKind, [Animal => Animal, Construct => Construct, DragonAnimal => DragonAnimal, Eidolon => Eidolon, PhantomEidolon => PhantomEidolon, United => United, Pet => Pet]);
map_enum!(companion_attack, CompanionAttackName, ProgressionCompanionAttack, [Antlers => Antlers, Claw => Claw, Fangs => Fangs, Fist => Fist, Foot => Foot, Head => Head, Hoof => Hoof, Horn => Horn, Jaws => Jaws, Pincer => Pincer, Tail => Tail, Talon => Talon]);
map_enum!(companion_size, PhysicalSystemSourceSize, ProgressionCompanionSize, [Tiny => Tiny, Sm => Small, Med => Medium, Lg => Large, Huge => Huge, Grg => Gargantuan]);
map_enum!(feat_category, FeatSystemSourceCategory, ProgressionFeatCategory, [Ancestry => Ancestry, Ancestryfeature => AncestryFeature, Bonus => Bonus, Calling => Calling, Class => Class, Classfeature => ClassFeature, Curse => Curse, Deityboon => DeityBoon, General => General, Pfsboon => PfsBoon, Skill => Skill]);

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_app_model::ProgressionRank;

    #[test]
    fn equal_authored_labels_preserve_distinct_cast_rank_and_slot_criteria() {
        for (minimum, comparison, from_slots, projected_comparison) in [
            (
                3,
                RankComparison::Exact,
                false,
                ProgressionComparison::Exact,
            ),
            (
                6,
                RankComparison::AtLeast,
                true,
                ProgressionComparison::AtLeast,
            ),
        ] {
            let criterion = CastingCriterion::CastRank {
                rank: minimum,
                comparison,
                from_slots,
            };
            let expression = PrerequisiteExpression::Casting {
                requirement: CastingRequirement::Qualified {
                    criterion,
                    label: "Can cast spells".into(),
                },
            };
            assert_eq!(
                leaf(&expression, None),
                Some(ProgressionRequirementFactView::Casting {
                    requirement: ProgressionCastingRequirementView::CastRank {
                        rank: minimum,
                        comparison: projected_comparison,
                        from_slots,
                    },
                })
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
            leaf(&requirement, None),
            Some(ProgressionRequirementFactView::DistinctSkills {
                skills: ProgressionDistinctSkillSet::ArcanaOrNature,
                minimums: [ProgressionRank::Master, ProgressionRank::Expert],
            })
        );
        for text in ["by GM decision", "part of Reference unavailable"] {
            assert!(
                leaf(
                    &PrerequisiteExpression::Unresolved { text: text.into() },
                    None
                )
                .is_none()
            );
        }
    }
}
