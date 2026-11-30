use super::{BuildFact, ProficiencyRank, SpellTradition, TextRange};
use atlas_domain::{RecordKey, TraitKey};
use atlas_foundry_model::generated::{
    ArmorSystemSourceBaseItem, LabeledSpeedType, Language, PhysicalSystemSourceSize,
    Sanctification, SenseConstructorParamsType, WeaponSystemSourceBaseItem,
    WeaponSystemSourceGroup, WeaponSystemSourceUsageValue,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "requirement", rename_all = "snake_case")]
pub enum BuildCondition {
    Selection(SelectionRequirement),
    Divine(DivineRequirement),
    Character(CharacterRequirement),
    QualifiedProficiency {
        subject: QualifiedProficiencySubject,
        minimum: ProficiencyRank,
    },
    QualifiedCompanion(QualifiedCompanionRequirement),
    Fact(BuildFact),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QualifiedProficiencySubject {
    WeaponBase {
        base: WeaponSystemSourceBaseItem,
    },
    ArmorBases {
        any_of: Vec<ArmorSystemSourceBaseItem>,
    },
    AnyWeapon,
    AnyWeaponOrUnarmed,
    WeaponsInGroups {
        any_of: Vec<WeaponSystemSourceGroup>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        usage: Option<WeaponSystemSourceUsageValue>,
    },
    WeaponsByBaseOrGroup {
        bases: [WeaponSystemSourceBaseItem; 3],
        groups: [WeaponSystemSourceGroup; 2],
    },
    /// The effective proficiency of the weapon selected through Unconventional Weaponry.
    UnconventionalWeaponrySelection,
    AnySavingThrow,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QualifiedCompanionRequirement {
    /// The companion kind and qualification must be satisfied by the same companion.
    Has {
        companion: CompanionKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        qualification: Option<CompanionQualification>,
    },
    /// Counts distinct owned companions, including those that are currently inactive.
    Count {
        companion: CompanionKind,
        count: CountRequirement,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionKind {
    Animal,
    Construct,
    DragonAnimal,
    Eidolon,
    PhantomEidolon,
    /// The companion chosen through Beast Lord Dedication.
    United,
    Pet,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompanionQualification {
    Mature,
    Advanced,
    NimbleOrSavage,
    Specialized,
    MinimumSize { size: PhysicalSystemSourceSize },
    Horse,
    Wings,
    UnarmedAttackName { any_of: Vec<CompanionAttackName> },
    UnarmedAttackTrait { any_of: Vec<TraitKey> },
    DamagingSupportBenefit,
    MountSpecialAbility,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionAttackName {
    Antlers,
    Claw,
    Fangs,
    Fist,
    Foot,
    Head,
    Hoof,
    Horn,
    Jaws,
    Pincer,
    Tail,
    Talon,
}

impl BuildCondition {
    /// Identity-dependent clauses can abstain when the source target was excluded.
    pub fn uses_record_resolution(&self) -> bool {
        self.linked_record().is_some()
            || matches!(
                self,
                Self::Divine(DivineRequirement::DoesNotWorship { .. })
                    | Self::Selection(
                        SelectionRequirement::HeritageExcept { .. }
                            | SelectionRequirement::HeritageOfAncestry { .. }
                            | SelectionRequirement::ItemChoice { .. }
                    )
                    | Self::Fact(
                        BuildFact::LacksAction { .. }
                            | BuildFact::AssuranceInRecallKnowledgeSkill { .. }
                            | BuildFact::Count {
                                subjects: super::CountedBuildFacts::OwnedRecords { .. }
                                    | super::CountedBuildFacts::OtherArchetypeClassFeats { .. },
                                ..
                            }
                    )
            )
    }

    /// A matching record on the current path does not establish its selected value.
    pub fn linked_choice_requires_qualification(&self) -> bool {
        matches!(
            self,
            Self::Selection(SelectionRequirement::ItemChoice { .. })
                | Self::Fact(BuildFact::AssuranceInRecallKnowledgeSkill { .. })
        )
    }

    pub(super) fn linked_record(&self) -> Option<(&RecordKey, Option<TextRange>)> {
        let reference = match self {
            Self::Selection(
                SelectionRequirement::NecromancerOption { option, .. }
                | SelectionRequirement::ClassOption { option, .. },
            ) => option,
            Self::Selection(SelectionRequirement::ItemChoice {
                source, name_range, ..
            }) => {
                return name_range.map(|span| (source, Some(span)));
            }
            Self::Divine(DivineRequirement::SelectedDeity { deity })
            | Self::Divine(DivineRequirement::Worships { deity }) => deity,
            Self::Divine(DivineRequirement::FollowsPhilosophy { philosophy }) => philosophy,
            Self::Fact(BuildFact::AssuranceInRecallKnowledgeSkill {
                assurance,
                name_range,
                ..
            }) => {
                return Some((assurance, Some(*name_range)));
            }
            _ => return None,
        };
        Some((&reference.record_key, Some(reference.name_range)))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConditionReference {
    pub record_key: RecordKey,
    pub name_range: TextRange,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SelectionRequirement {
    Werecreature {
        werecreature_type: Werecreature,
    },
    ElementalPhilosophy {
        element: Element,
        accepted_philosophies: Vec<ElementalPhilosophy>,
    },
    KineticElementCount {
        count: CountRequirement,
    },
    NecromancerOption {
        selector: NecromancerSelector,
        option: ConditionReference,
    },
    /// Branch selected through Magaambyan Attendant Dedication.
    MagaambyanAffiliation {
        branch: MagaambyanBranch,
    },
    VersatileHeritage,
    HeritageExcept {
        excluded: RecordKey,
    },
    HeritageOfAncestry {
        ancestry: RecordKey,
    },
    KitsuneAlternateForm {
        form: KitsuneForm,
    },
    ItemChoice {
        source: RecordKey,
        choice: ItemChoiceRequirement,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name_range: Option<TextRange>,
    },
    ClassOption {
        selector: SelectedClassOption,
        option: ConditionReference,
    },
    AnyOracleMystery,
    Tradition {
        selector: TraditionSelector,
        any_of: Vec<SpellTradition>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectedClassOption {
    AnimisticPractice,
    ChampionCause,
    DruidOrder,
    OracleMystery,
    RogueRacket,
    ClassArchetype,
}

impl SelectedClassOption {
    pub(super) fn declared_tags(item: crate::source_record::ItemSourceView<'_>) -> Vec<Self> {
        let crate::source_record::ItemSourceView::FeatSource(feat) = item else {
            return Vec::new();
        };
        let Some(tags) = feat
            .system
            .as_value()
            .and_then(|system| system.traits.as_value())
            .and_then(|traits| traits.other_tags.as_value())
        else {
            return Vec::new();
        };
        tags.iter()
            .filter_map(|tag| {
                Some(match tag.as_str() {
                    "animistic-practice" => Self::AnimisticPractice,
                    "champion-cause" => Self::ChampionCause,
                    "druid-order" => Self::DruidOrder,
                    "oracle-mystery" => Self::OracleMystery,
                    "rogue-racket" => Self::RogueRacket,
                    "class-archetype" => Self::ClassArchetype,
                    _ => return None,
                })
            })
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraditionSelector {
    SorcererBloodline,
    WitchPatron,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KitsuneForm {
    Fox,
    Tailless,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemChoiceRequirement {
    SwimmingAnimalAquatic,
    IruxiFangs,
    IruxiClaw,
    IruxiTail,
    TsukumogamiMetalOrCeramic,
    WitchLivingHair,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Werecreature {
    Werebat,
    Werebear,
    Wereboar,
    Werecrocodile,
    Weremoose,
    Wererat,
    Wereshark,
    Weretiger,
    Werewolf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Element {
    Air,
    Earth,
    Fire,
    Metal,
    Water,
    Wood,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ElementalPhilosophy {
    ElementalCycle,
    InnerSeaElementalism,
}

impl Element {
    pub(super) fn philosophies(self) -> &'static [ElementalPhilosophy] {
        use ElementalPhilosophy::{ElementalCycle, InnerSeaElementalism};
        match self {
            Self::Air => &[InnerSeaElementalism],
            Self::Metal | Self::Wood => &[ElementalCycle],
            Self::Earth | Self::Fire | Self::Water => &[ElementalCycle, InnerSeaElementalism],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CountRequirement {
    Exactly { count: u8 },
    AtLeast { count: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NecromancerSelector {
    GrimFascination,
    FatalMethod,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MagaambyanBranch {
    CascadeBearers,
    EmeraldBoughs,
    RainScribes,
    TempestSunMages,
    Uzunjati,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DivineRequirement {
    FollowsADeity,
    NoPatronDeity,
    SelectedDeity { deity: ConditionReference },
    Worships { deity: ConditionReference },
    FollowsPhilosophy { philosophy: ConditionReference },
    DoesNotWorship { deity: RecordKey },
    HasFont { font: DivineFont },
    DeityOffersFont { font: DivineFont },
    DeityOffersBothFonts,
    DeityListsSanctification,
    IsSanctified { sanctification: Sanctification },
    LacksSanctification { sanctification: Sanctification },
    NeitherSanctification,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DivineFont {
    Heal,
    Harm,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CharacterRequirement {
    Sense {
        sense: SenseConstructorParamsType,
    },
    Size {
        size: PhysicalSystemSourceSize,
    },
    HasSpeed {
        movement: LabeledSpeedType,
    },
    LacksSpeed {
        movement: LabeledSpeedType,
    },
    MinimumSpeed {
        movement: LabeledSpeedType,
        feet: u16,
    },
    Language {
        language: Language,
    },
    LanguageCount {
        minimum: u8,
    },
    MaximumBaseClassHpPerLevel {
        hit_points: u8,
    },
    Trait {
        trait_key: TraitKey,
    },
    KnownDiacriticRunes {
        count: CountRequirement,
    },
}

impl ItemChoiceRequirement {
    /// Source values associated with this prerequisite. Foundry stores
    /// Tsukumogami material choices as weaknesses and Swimming Animal as a roll option.
    pub fn accepted_values(self) -> &'static [&'static str] {
        match self {
            Self::SwimmingAnimalAquatic => &["aquatic"],
            Self::IruxiFangs => &["fangs"],
            Self::IruxiClaw => &["claw"],
            Self::IruxiTail => &["tail"],
            Self::TsukumogamiMetalOrCeramic => &["electricity", "cold"],
            Self::WitchLivingHair => &["hair"],
        }
    }

    fn selector(self) -> &'static str {
        match self {
            Self::SwimmingAnimalAquatic => "swimming-animal",
            Self::IruxiFangs | Self::IruxiClaw | Self::IruxiTail => "iruxiArmaments",
            Self::TsukumogamiMetalOrCeramic => "weakness",
            Self::WitchLivingHair => "witchs-armaments",
        }
    }

    pub(super) fn declared_choices(
        key: &RecordKey,
        item: crate::source_record::ItemSourceView<'_>,
    ) -> Vec<Self> {
        use atlas_foundry_model::generated::{
            FeatSystemSourceCategory, PredicateStatement,
            SourceFromSchemaChoiceSetSchemaChoices as Choices, StringOrNumberOrObject,
            WeaponSystemSourceCategory,
        };
        use atlas_foundry_model::{RuleSource, SourcePresence};

        let expected: &[Self] = match (key.pack().as_str(), key.id().as_str()) {
            ("heritages", "nlhVoQDfLKYM3j1l") => &[Self::SwimmingAnimalAquatic],
            ("feats-srd", "VatkAzfBYjA6z6OP") => {
                &[Self::IruxiFangs, Self::IruxiClaw, Self::IruxiTail]
            }
            ("heritages", "cKgxEWnRVazFPi3M") => &[Self::TsukumogamiMetalOrCeramic],
            ("feats-srd", "XHaxSBOaFMnBbBKt")
                if matches!(item, crate::source_record::ItemSourceView::FeatSource(feat)
                    if feat.system.as_value().and_then(|system| system.category.as_value())
                        == Some(&FeatSystemSourceCategory::Class)) =>
            {
                &[Self::WitchLivingHair]
            }
            _ => return Vec::new(),
        };
        let Some(rules) = crate::source_record::class_choices::rules(item) else {
            return Vec::new();
        };
        expected.iter().copied().filter(|expected| {
            if *expected == Self::WitchLivingHair
                && !rules.iter().any(|rule| {
                    matches!(rule, RuleSource::Strike(strike)
                        if strike.category.as_value() == Some(&WeaponSystemSourceCategory::Unarmed)
                            && crate::source_record::class_choices::unconditional(
                                &strike.ignored,
                                &SourcePresence::Missing,
                                &strike.requires_equipped,
                                &strike.requires_investment,
                            )
                            && matches!(strike.predicate.as_value().map(Vec::as_slice),
                                Some([PredicateStatement::String(option)]) if option == "witchs-armaments:hair"))
                })
            {
                return false;
            }
            let mut matching = rules.iter().filter_map(|rule| {
                let RuleSource::ChoiceSet(choice) = rule else { return None };
                if !crate::source_record::class_choices::pending_choice(choice) {
                    return None;
                }
                let selector = if matches!(expected, Self::SwimmingAnimalAquatic | Self::WitchLivingHair) {
                    choice.roll_option.as_value()
                } else {
                    choice.flag.as_value()
                };
                (selector.is_some_and(|selector| selector == expected.selector())).then_some(choice)
            });
            let Some(choice) = matching.next() else { return false };
            let Some(Choices::Array(options)) = choice.choices.as_value() else { return false };
            matching.next().is_none() && expected.accepted_values().iter().all(|expected| {
                options.iter().filter(|option| {
                    matches!(option.value.as_value(), Some(StringOrNumberOrObject::String(value)) if value == expected)
                }).count() == 1
            })
        }).collect()
    }
}
