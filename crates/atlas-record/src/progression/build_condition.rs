use super::{ProficiencyRank, TextRange};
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
            || matches!(self, Self::Divine(DivineRequirement::DoesNotWorship { .. }))
    }

    pub(super) fn linked_record(&self) -> Option<(&RecordKey, Option<TextRange>)> {
        let reference = match self {
            Self::Selection(SelectionRequirement::NecromancerOption { option, .. }) => option,
            Self::Divine(DivineRequirement::SelectedDeity { deity })
            | Self::Divine(DivineRequirement::Worships { deity }) => deity,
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
