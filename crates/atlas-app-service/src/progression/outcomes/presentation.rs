//! Per-route labels. Provider decisions are presented once by grants.
use atlas_app_model::{
    ProgressionOutcomeLayout as Layout, ProgressionOutcomePresentation as Presentation,
};
use atlas_domain::{
    Advancement, Capability, ChangeOperation as Operation, ProgressionOutcome as Effect,
};
use atlas_search::OutcomePath;

fn headings(effect: &Effect) -> (&'static str, &'static str) {
    let available = "Available through";
    match effect {
        Effect::Deferred(g) if g.selector.is_some() => {
            ("Feature choices", "Conditional choices from")
        }
        Effect::Deferred(_) => ("Granted features", "Conditional grants from"),
        Effect::Proficiency(_) => ("Proficiencies", available),
        Effect::Advancement(Advancement::Spell(_)) => ("Spellcasting", "Spellcasting changes"),
        Effect::Advancement(Advancement::Capability(c)) => match &c.operation {
            Operation::Suppress => ("Removed features", "Removed by"),
            Operation::Replace { .. } => ("Replaced features", "Replaced by"),
            _ => match c.target {
                Capability::WeaponProficiency { .. } => ("Proficiencies", "Proficiency changes"),
                Capability::Sense { .. } => ("Senses", available),
                Capability::Language { .. } | Capability::LanguageChoice => {
                    ("Languages", available)
                }
                Capability::Speed { .. } => ("Speeds", "Speed changes"),
                Capability::FamiliarAbilities => ("Familiar abilities", "Familiar ability limits"),
                Capability::InvestedItems => ("Invested item limit", "Investment limits"),
                Capability::ClassFeature { .. } => ("Granted features", available),
                Capability::Spellcasting { .. } => ("Spellcasting", "Spellcasting changes"),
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
        heading: heading.into(),
        reverse_heading: reverse.into(),
        group_id: id.into(),
        order: path.ordinal,
        summary: None,
        layout: Layout::Single,
    };
    match &path.outcome {
        Effect::Proficiency(p) => {
            view.group_id = path.record.to_string();
            if let Some(key) = &p.grant_key {
                view.group_id.push_str(key);
            }
            if path.broad_only {
                view.reverse_heading = "Available through a skill choice".into();
            }
        }
        Effect::Advancement(Advancement::Capability(c))
            if matches!(c.operation, Operation::AdditionalCapacity { .. }) =>
        {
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
