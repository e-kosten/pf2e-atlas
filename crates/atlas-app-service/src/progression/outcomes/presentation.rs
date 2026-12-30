//! Per-route labels. Provider decisions are presented once by grants.
use atlas_app_model::{
    ProgressionOutcomeLayout as Layout, ProgressionOutcomePresentation as Presentation,
    ProgressionOutcomeSection as Section, ProgressionOutcomeSectionKind as Kind,
};
use atlas_domain::{Advancement, Capability, ChangeOperation as Operation, Effect};
use atlas_search::OutcomePath;

pub(in crate::progression) fn section(kind: Kind) -> Section {
    let label = match kind {
        Kind::Providers => "Available through",
        Kind::SkillChoices => "Available through a skill choice",
        Kind::ConditionalChoices => "Conditional choices from",
        Kind::ConditionalGrants => "Conditional grants from",
        Kind::SpellChoices => "Spell choices",
        Kind::FeatureChoices => "Feature choices",
        Kind::GrantedFeatures => "Granted features",
        Kind::Proficiencies => "Proficiencies",
        Kind::Spellcasting => "Spellcasting",
        Kind::SpellcastingChanges => "Spellcasting changes",
        Kind::RemovedFeatures => "Removed features",
        Kind::RemovedBy => "Removed by",
        Kind::ReplacedFeatures => "Replaced features",
        Kind::ReplacedBy => "Replaced by",
        Kind::ProficiencyChanges => "Proficiency changes",
        Kind::Senses => "Senses",
        Kind::Languages => "Languages",
        Kind::Speeds => "Speeds",
        Kind::SpeedChanges => "Speed changes",
        Kind::FamiliarAbilities => "Familiar abilities",
        Kind::FamiliarAbilityLimits => "Familiar ability limits",
        Kind::InvestedItemLimit => "Invested item limit",
        Kind::InvestmentLimits => "Investment limits",
    };
    Section {
        kind,
        label: label.into(),
    }
}

fn headings(effect: &Effect) -> (Kind, Kind) {
    use Kind::*;

    match effect {
        Effect::Receive(g) if g.role == atlas_domain::ReceiptRole::Offer => (
            if g.target.pack().as_str() == "spells-srd" {
                SpellChoices
            } else {
                FeatureChoices
            },
            ConditionalChoices,
        ),
        Effect::Receive(_) => (GrantedFeatures, ConditionalGrants),
        Effect::Proficiency(_) => (Proficiencies, Providers),
        Effect::Advancement(a) => match a.as_ref() {
            Advancement::Spell(_) => (Spellcasting, SpellcastingChanges),
            Advancement::Capability(c) => match &c.operation {
                Operation::Suppress => (RemovedFeatures, RemovedBy),
                Operation::Replace { .. } => (ReplacedFeatures, ReplacedBy),
                _ => match c.target {
                    Capability::WeaponProficiency { .. } => (Proficiencies, ProficiencyChanges),
                    Capability::Sense { .. } => (Senses, Providers),
                    Capability::Language { .. } | Capability::LanguageChoice => {
                        (Languages, Providers)
                    }
                    Capability::Speed { .. } => (Speeds, SpeedChanges),
                    Capability::FamiliarAbilities => (FamiliarAbilities, FamiliarAbilityLimits),
                    Capability::InvestedItems => (InvestedItemLimit, InvestmentLimits),
                    Capability::ClassFeature { .. } => (GrantedFeatures, Providers),
                    Capability::SpellcastingRule | Capability::Spellcasting { .. } => {
                        (Spellcasting, SpellcastingChanges)
                    }
                    Capability::SpellList { .. } => (Spellcasting, Providers),
                },
            },
        },
    }
}

fn stage(level: Option<u8>) -> String {
    level.map_or_else(|| "When acquired".into(), |n| format!("Level {n}"))
}

pub(in crate::progression) fn presentation(path: &OutcomePath, id: &str) -> Presentation {
    let (heading, reverse) = headings(&path.outcome);
    let mut view = Presentation {
        spell_index: None,
        heading: section(heading),
        reverse_heading: section(reverse),
        group_id: id.into(),
        order: path.ordinal,
        layout: Layout::Single,
    };
    match &path.outcome {
        Effect::Proficiency(_) => {
            view.group_id = path.record.to_string();
            if let Some(context) = &path.rank_context {
                view.group_id.push_str(&context.grant_key);
            }
            if path.broad_only {
                view.reverse_heading = section(Kind::SkillChoices);
            }
        }
        Effect::Advancement(a) => {
            let Advancement::Capability(c) = a.as_ref() else {
                return view;
            };
            if !matches!(c.operation, Operation::AdditionalCapacity { .. }) {
                return view;
            }
            view.group_id = format!("{}:capacity:{}", path.record, c.field);
            view.order = c.level.unwrap_or_default().into();
            view.layout = Layout::Schedule {
                stage: stage(c.level),
            };
        }
        _ => (),
    }
    view
}

mod spell_index;
pub(in crate::progression) use spell_index::index_spells;
