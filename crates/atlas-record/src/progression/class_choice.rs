use super::{
    ConditionReference, NecromancerSelector, SelectedClassOption, SelectionRequirement,
    normalize_title,
};
use crate::source_record::{ItemSourceView, SourceFieldView};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Selector {
    Class(SelectedClassOption),
    Necromancer(NecromancerSelector),
}

impl Selector {
    pub(super) fn selection(self, option: ConditionReference) -> SelectionRequirement {
        match self {
            Self::Class(selector) => SelectionRequirement::ClassOption { selector, option },
            Self::Necromancer(selector) => {
                SelectionRequirement::NecromancerOption { selector, option }
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct ClassChoice {
    pub(super) selector: Selector,
    tag: &'static str,
    // None means only an explicitly interpreted phrase may request this selector.
    phrase: Option<(&'static str, &'static str)>,
    pub(super) shared_alternatives: bool,
}

const CLASS_CHOICES: &[ClassChoice] = &[
    ClassChoice {
        selector: Selector::Class(SelectedClassOption::BardMuse),
        tag: "bard-muse",
        phrase: Some(("bard", "muse")),
        shared_alternatives: false,
    },
    ClassChoice {
        selector: Selector::Class(SelectedClassOption::MagusHybridStudy),
        tag: "magus-hybrid-study",
        phrase: Some(("magus", "hybrid study")),
        shared_alternatives: false,
    },
    ClassChoice {
        selector: Selector::Class(SelectedClassOption::RogueRacket),
        tag: "rogue-racket",
        phrase: Some(("rogue", "racket")),
        shared_alternatives: false,
    },
    ClassChoice {
        selector: Selector::Class(SelectedClassOption::AlchemistResearchField),
        tag: "alchemist-research-field",
        phrase: Some(("alchemist", "research field")),
        shared_alternatives: false,
    },
    ClassChoice {
        selector: Selector::Class(SelectedClassOption::PsychicSubconsciousMind),
        tag: "psychic-subconscious-mind",
        phrase: Some(("psychic", "subconscious mind")),
        shared_alternatives: false,
    },
    ClassChoice {
        selector: Selector::Class(SelectedClassOption::ClericDoctrine),
        tag: "cleric-doctrine",
        phrase: Some(("cleric", "doctrine")),
        shared_alternatives: false,
    },
    ClassChoice {
        selector: Selector::Class(SelectedClassOption::OracleMystery),
        tag: "oracle-mystery",
        phrase: Some(("oracle", "mystery")),
        shared_alternatives: true,
    },
    ClassChoice {
        selector: Selector::Class(SelectedClassOption::InvestigatorMethodology),
        tag: "investigator-methodology",
        phrase: Some(("investigator", "methodology")),
        shared_alternatives: true,
    },
    ClassChoice {
        selector: Selector::Class(SelectedClassOption::InventorInnovation),
        tag: "inventor-innovation",
        phrase: Some(("inventor", "innovation")),
        shared_alternatives: true,
    },
    ClassChoice {
        selector: Selector::Necromancer(NecromancerSelector::GrimFascination),
        tag: "necromancer-grim-fascination",
        phrase: Some(("necromancer", "grim fascination")),
        shared_alternatives: false,
    },
    ClassChoice {
        selector: Selector::Necromancer(NecromancerSelector::FatalMethod),
        tag: "necromancer-fatal-method",
        phrase: Some(("necromancer", "fatal method")),
        shared_alternatives: false,
    },
    ClassChoice {
        selector: Selector::Class(SelectedClassOption::AnimisticPractice),
        tag: "animistic-practice",
        phrase: None,
        shared_alternatives: false,
    },
    ClassChoice {
        selector: Selector::Class(SelectedClassOption::ChampionCause),
        tag: "champion-cause",
        phrase: None,
        shared_alternatives: false,
    },
    ClassChoice {
        selector: Selector::Class(SelectedClassOption::DruidOrder),
        tag: "druid-order",
        phrase: Some(("druid", "order")),
        shared_alternatives: false,
    },
    ClassChoice {
        selector: Selector::Class(SelectedClassOption::ClassArchetype),
        tag: "class-archetype",
        phrase: None,
        shared_alternatives: false,
    },
];

impl ClassChoice {
    /// In these families the complete title is also the ordinary way to
    /// name the selection. Keep exact-record precedence for other families.
    pub(super) fn selects_by_title(&self) -> bool {
        use SelectedClassOption::{DruidOrder, InventorInnovation, InvestigatorMethodology};
        matches!(
            self.selector,
            Selector::Class(DruidOrder | InventorInnovation | InvestigatorMethodology)
        )
    }

    pub(super) fn for_requirement(title: &str, owner_traits: &[String]) -> Option<&'static Self> {
        CLASS_CHOICES.iter().find(|choice| {
            choice.bare_title(title).is_some()
                && choice
                    .phrase
                    .is_some_and(|(class, _)| owner_traits.iter().any(|t| t == class))
        })
    }

    fn bare_title<'a>(&self, normalized: &'a str) -> Option<&'a str> {
        normalized.strip_suffix(self.phrase?.1)?.strip_suffix(' ')
    }

    pub(super) fn for_feature(item: ItemSourceView<'_>) -> Vec<Selector> {
        let ItemSourceView::FeatSource(source) = item else {
            return Vec::new();
        };
        let Some(traits) = SourceFieldView::from(&source.system)
            .and_then(|system| (&system.traits).into())
            .value()
        else {
            return Vec::new();
        };
        let (class_traits, Some(tags)) = (
            SourceFieldView::from(&traits.value).value(),
            SourceFieldView::from(&traits.other_tags).value(),
        ) else {
            return Vec::new();
        };
        CLASS_CHOICES
            .iter()
            .filter(|choice| {
                !(choice.selects_by_title() && tags.iter().any(|t| t == "class-archetype"))
                    && choice.phrase.is_none_or(|(class, _)| {
                        class_traits.is_some_and(|values| values.iter().any(|t| t == class))
                    })
                    && tags.iter().any(|tag| tag == choice.tag)
            })
            .map(|choice| choice.selector)
            .collect()
    }

    pub(super) fn required_names(
        &self,
        text: &str,
        has_qualifier: bool,
    ) -> Option<(String, String)> {
        let written = normalize_title(text);
        if has_qualifier {
            let bare = self.bare_title(&written)?.to_owned();
            Some((bare, written))
        } else if self.bare_title(&written).is_some() {
            None
        } else {
            let qualified = format!("{} {}", written, self.phrase?.1);
            Some((written, qualified))
        }
    }
}
