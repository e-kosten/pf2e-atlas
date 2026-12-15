use super::{NecromancerSelector, normalize_title};
use crate::source_record::{ItemSourceView, SourceFieldView};

#[derive(Debug, PartialEq, Eq)]
pub(super) struct ClassChoice {
    class_trait: &'static str,
    qualifier: &'static str,
    tag: &'static str,
    pub(super) shared_alternatives: bool,
}

const CLASS_CHOICES: &[ClassChoice] = &[
    ClassChoice::new("bard", "muse", "bard-muse", false),
    ClassChoice::new("magus", "hybrid study", "magus-hybrid-study", false),
    ClassChoice::new("rogue", "racket", "rogue-racket", false),
    ClassChoice::new(
        "alchemist",
        "research field",
        "alchemist-research-field",
        false,
    ),
    ClassChoice::new(
        "psychic",
        "subconscious mind",
        "psychic-subconscious-mind",
        false,
    ),
    ClassChoice::new("cleric", "doctrine", "cleric-doctrine", false),
    ClassChoice::new("oracle", "mystery", "oracle-mystery", true),
    ClassChoice::new(
        "investigator",
        "methodology",
        "investigator-methodology",
        true,
    ),
    ClassChoice::new("inventor", "innovation", "inventor-innovation", true),
    ClassChoice::new(
        "necromancer",
        "grim fascination",
        "necromancer-grim-fascination",
        false,
    ),
    ClassChoice::new(
        "necromancer",
        "fatal method",
        "necromancer-fatal-method",
        false,
    ),
];

impl ClassChoice {
    const fn new(
        class_trait: &'static str,
        qualifier: &'static str,
        tag: &'static str,
        shared_alternatives: bool,
    ) -> Self {
        Self {
            class_trait,
            qualifier,
            tag,
            shared_alternatives,
        }
    }

    pub(super) fn is_muse_title(title: &str) -> bool {
        CLASS_CHOICES.iter().any(|choice| {
            choice.tag == "bard-muse"
                && choice
                    .bare_title(title)
                    .is_some_and(|name| !name.is_empty())
        })
    }

    pub(super) fn for_requirement(title: &str, owner_traits: &[String]) -> Option<&'static Self> {
        CLASS_CHOICES.iter().find(|choice| {
            choice.bare_title(title).is_some()
                && owner_traits.iter().any(|t| t == choice.class_trait)
        })
    }

    pub(super) fn bare_title<'a>(&self, normalized: &'a str) -> Option<&'a str> {
        normalized.strip_suffix(self.qualifier)?.strip_suffix(' ')
    }

    pub(super) fn necromancer_selector(&self) -> Option<NecromancerSelector> {
        match self.tag {
            "necromancer-grim-fascination" => Some(NecromancerSelector::GrimFascination),
            "necromancer-fatal-method" => Some(NecromancerSelector::FatalMethod),
            _ => None,
        }
    }

    pub(super) fn for_feature(item: ItemSourceView<'_>) -> Vec<&'static Self> {
        let ItemSourceView::FeatSource(source) = item else {
            return Vec::new();
        };
        let Some(traits) = SourceFieldView::from(&source.system)
            .and_then(|system| (&system.traits).into())
            .value()
        else {
            return Vec::new();
        };
        let (Some(class_traits), Some(tags)) = (
            SourceFieldView::from(&traits.value).value(),
            SourceFieldView::from(&traits.other_tags).value(),
        ) else {
            return Vec::new();
        };
        CLASS_CHOICES
            .iter()
            .filter(|choice| {
                class_traits.iter().any(|t| t == choice.class_trait)
                    && tags.iter().any(|tag| tag == choice.tag)
            })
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
            let qualified = format!("{} {}", written, self.qualifier);
            Some((written, qualified))
        }
    }
}
