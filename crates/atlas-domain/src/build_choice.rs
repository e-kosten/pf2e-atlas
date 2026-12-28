//! A shared decision is independent of its provider, membership and display text.
use crate::SelectedClassOption;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub enum BuildChoice {
    #[serde(rename = "necromancer-fatal-method")]
    FatalMethod,
    #[serde(rename = "necromancer-grim-fascination")]
    Fascination,
    #[serde(rename = "deity")]
    Deity,
    #[serde(rename = "adopted-ancestry")]
    Ancestry,
    #[serde(rename = "bard-muse")]
    Muse,
    #[serde(rename = "druid-order")]
    Order,
    #[serde(rename = "sorcerer-bloodline")]
    Bloodline,
    #[serde(rename = "champion-cause")]
    Cause,
    #[serde(rename = "exemplar-ikon")]
    Ikon,
    #[serde(rename = "thaumaturge-implement")]
    Implement,
    #[serde(rename = "summoner-eidolon")]
    Eidolon,
    #[serde(rename = "inventor-innovation")]
    Innovation,
    #[serde(rename = "tactics")]
    Tactics,
    #[serde(rename = "blessing-of-the-devoted")]
    Blessing,
    #[serde(rename = "witch-patron")]
    Patron,
    #[serde(rename = "witch-lesson")]
    Lesson,
    #[serde(rename = "barbarian-instinct")]
    Instinct,
    #[serde(rename = "oracle-mystery")]
    Mystery,
    #[serde(rename = "rogue-racket")]
    Racket,
    #[serde(rename = "psychic-conscious-mind")]
    ConsciousMind,
    #[serde(rename = "psychic-subconscious-mind")]
    SubconsciousMind,
    #[serde(rename = "kineticist-kinetic-gate")]
    Gate,
    #[serde(rename = "alchemist-research-field")]
    Research,
    #[serde(rename = "cleric-doctrine")]
    Doctrine,
    #[serde(rename = "animistic-practice")]
    Practice,
    #[serde(rename = "investigator-methodology")]
    Methodology,
    #[serde(rename = "magus-hybrid-study")]
    Study,
    #[serde(rename = "gunslinger-way")]
    Way,
    #[serde(rename = "swashbuckler-style")]
    Style,
    #[serde(rename = "wizard-arcane-school")]
    School,
    #[serde(rename = "wizard-arcane-thesis")]
    Thesis,
    #[serde(rename = "ranger-hunters-edge")]
    Edge,
    #[serde(rename = "exemplar-dominion-epithet")]
    Dominion,
    #[serde(rename = "exemplar-root-epithet")]
    Root,
    #[serde(rename = "exemplar-sovereignty-epithet")]
    Sovereignty,
    #[serde(rename = "wizard-elemental-school")]
    ElementalSchool,
    #[serde(rename = "spellcasting-multiclass-archetype")]
    SpellcastingArchetype,
}

impl BuildChoice {
    pub fn id(self) -> &'static str {
        match self {
            Self::FatalMethod => "necromancer-fatal-method",
            Self::Fascination => "necromancer-grim-fascination",
            Self::Deity => "deity",
            Self::Ancestry => "adopted-ancestry",
            Self::Muse => "bard-muse",
            Self::Order => "druid-order",
            Self::Bloodline => "sorcerer-bloodline",
            Self::Cause => "champion-cause",
            Self::Ikon => "exemplar-ikon",
            Self::Implement => "thaumaturge-implement",
            Self::Eidolon => "summoner-eidolon",
            Self::Innovation => "inventor-innovation",
            Self::Tactics => "tactics",
            Self::Blessing => "blessing-of-the-devoted",
            Self::Patron => "witch-patron",
            Self::Lesson => "witch-lesson",
            Self::Instinct => "barbarian-instinct",
            Self::Mystery => "oracle-mystery",
            Self::Racket => "rogue-racket",
            Self::ConsciousMind => "psychic-conscious-mind",
            Self::SubconsciousMind => "psychic-subconscious-mind",
            Self::Gate => "kineticist-kinetic-gate",
            Self::Research => "alchemist-research-field",
            Self::Doctrine => "cleric-doctrine",
            Self::Practice => "animistic-practice",
            Self::Methodology => "investigator-methodology",
            Self::Study => "magus-hybrid-study",
            Self::Way => "gunslinger-way",
            Self::Style => "swashbuckler-style",
            Self::School => "wizard-arcane-school",
            Self::Thesis => "wizard-arcane-thesis",
            Self::Edge => "ranger-hunters-edge",
            Self::Dominion => "exemplar-dominion-epithet",
            Self::Root => "exemplar-root-epithet",
            Self::Sovereignty => "exemplar-sovereignty-epithet",
            Self::ElementalSchool => "wizard-elemental-school",
            Self::SpellcastingArchetype => "spellcasting-multiclass-archetype",
        }
    }
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|c| c.id() == id)
    }
    pub const ALL: &'static [Self] = &[
        Self::FatalMethod,
        Self::Fascination,
        Self::Deity,
        Self::Ancestry,
        Self::Muse,
        Self::Order,
        Self::Bloodline,
        Self::Cause,
        Self::Ikon,
        Self::Implement,
        Self::Eidolon,
        Self::Innovation,
        Self::Tactics,
        Self::Blessing,
        Self::Patron,
        Self::Lesson,
        Self::Instinct,
        Self::Mystery,
        Self::Racket,
        Self::ConsciousMind,
        Self::SubconsciousMind,
        Self::Gate,
        Self::Research,
        Self::Doctrine,
        Self::Practice,
        Self::Methodology,
        Self::Study,
        Self::Way,
        Self::Style,
        Self::School,
        Self::Thesis,
        Self::Edge,
        Self::Dominion,
        Self::Root,
        Self::Sovereignty,
        Self::ElementalSchool,
        Self::SpellcastingArchetype,
    ];

    pub fn selector(self) -> Option<SelectedClassOption> {
        Some(match self {
            Self::Muse => SelectedClassOption::BardMuse,
            Self::Order => SelectedClassOption::DruidOrder,
            Self::Cause => SelectedClassOption::ChampionCause,
            Self::Innovation => SelectedClassOption::InventorInnovation,
            Self::Mystery => SelectedClassOption::OracleMystery,
            Self::Racket => SelectedClassOption::RogueRacket,
            Self::SubconsciousMind => SelectedClassOption::PsychicSubconsciousMind,
            Self::Research => SelectedClassOption::AlchemistResearchField,
            Self::Doctrine => SelectedClassOption::ClericDoctrine,
            Self::Practice => SelectedClassOption::AnimisticPractice,
            Self::Methodology => SelectedClassOption::InvestigatorMethodology,
            Self::Study => SelectedClassOption::MagusHybridStudy,
            _ => return None,
        })
    }
}
