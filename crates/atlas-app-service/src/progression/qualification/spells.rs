//! Context belongs to a particular award, not to the spell's own entry.
use atlas_app_model::ProgressionAccessOccurrenceView as Occurrence;
use atlas_domain::{
    DivineFont, PsiCantripRole, Receipt, ReceiptRole, SourceRecordSummary, SpellBenefit,
};

pub(super) fn group(receipt: &Receipt, timing: atlas_domain::OutcomeTiming) -> Option<String> {
    let SpellBenefit::Rule { rule } = receipt.spell? else {
        return None;
    };
    let count = rule.picks()?;
    let rank = match rule.listed_rank {
        atlas_domain::SpellRank::Cantrip => "Cantrips".to_owned(),
        atlas_domain::SpellRank::Exact { rank } => format!("Rank {rank}"),
        _ => return None,
    };
    let scope = match rule.pool {
        atlas_domain::SpellPool::CurriculumAndBranch => " across the trunk and your chosen branch",
        atlas_domain::SpellPool::CurriculumAndSin => " across the school and your chosen sin",
        _ => "",
    };
    Some(format!(
        "{rank} · Level {} · Choose {count}{scope}",
        timing.earliest_level?
    ))
}

pub(super) fn describe(
    route: &mut Occurrence,
    receipt: &Receipt,
    target: Option<&SourceRecordSummary>,
) {
    if receipt.role == ReceiptRole::Offer
        && let Some(atlas_app_model::ProgressionRouteLevelView::Granted { level }) =
            route.route_level
    {
        route.route_level = Some(atlas_app_model::ProgressionRouteLevelView::Offered { level });
    }
    if let Some((label, notes)) = summary(receipt, target) {
        route.label = label;
        route.notes.extend(notes);
    }
}
pub(crate) fn summary(
    receipt: &Receipt,
    target: Option<&SourceRecordSummary>,
) -> Option<(String, Vec<String>)> {
    let spell = receipt.spell?;
    let mut notes = Vec::new();
    let base = target.and_then(super::super::spell_rank);
    let mut ranked = |label: &str, listed: u8| {
        if let Some(printed) = base
            && printed != listed
        {
            notes.push(format!("Base rank {printed}"));
            if listed < printed {
                notes.push(format!(
                    "This list entry does not allow casting below rank {printed}."
                ));
            }
        }
        format!("{label} · Rank {listed}")
    };
    let label = match spell {
        SpellBenefit::Rule { rule } => {
            use atlas_domain::{SpellChange::*, SpellLimit::*, SpellRank::*};
            match rule.change {
                Book => {
                    let count = rule.picks().unwrap_or(1);
                    let scope = match rule.pool {
                        atlas_domain::SpellPool::CurriculumAndBranch => {
                            "the trunk and your chosen branch together"
                        }
                        atlas_domain::SpellPool::CurriculumAndSin => {
                            "the school and your chosen sin together"
                        }
                        _ => "the curriculum",
                    };
                    notes.push(format!("Choose {count} for your spellbook from {scope}."));
                    match rule.listed_rank {
                        Exact { rank } => format!("Curriculum choice · Rank {rank}"),
                        _ => "Curriculum cantrip".into(),
                    }
                }
                Repertoire => ranked("Add to repertoire", 1),
                Innate => ranked("Arcane innate spell · once per day", 2),
                Focus => match rule.limit {
                    AdvancedSchool => "Requires Advanced School Spell".into(),
                    InitialSchool => "Initial school spell".into(),
                    ProtectedCantrip => "Composition cantrip".into(),
                    _ => "Composition focus spell".into(),
                },
                _ => "Spell benefit".into(),
            }
        }
        SpellBenefit::ClericList { rank } => ranked("Cleric spell list", rank),
        SpellBenefit::Devotion { requires_font } => {
            if let Some(font) = requires_font {
                let font = match font {
                    DivineFont::Heal => "heal",
                    DivineFont::Harm => "harm",
                };
                notes.push(format!("Your deity must allow {font}."));
            }
            if receipt.role == ReceiptRole::Offer {
                "Divine devotion spell choice".into()
            } else {
                "Divine devotion spell".into()
            }
        }
        SpellBenefit::ArcaneInnateAtWill {
            rank,
            master_arcana,
            legendary_arcana,
        } => {
            let label = ranked("Arcane innate spell at will", rank);
            notes.push(format!(
                "Rank {master_arcana} if you’re a master in Arcana, or rank {legendary_arcana} if you’re legendary."
            ));
            label
        }
        SpellBenefit::Ritual => "Learn this ritual".into(),
        SpellBenefit::PsiCantrip { role } => {
            let role = match role {
                PsiCantripRole::Standard => "Standard",
                PsiCantripRole::Surface => "Surface",
                PsiCantripRole::Deeper => "Deeper",
                PsiCantripRole::Deepest => "Deepest",
            };
            format!("{role} psi cantrip")
        }
        SpellBenefit::Repertoire { rank } => ranked("Psychic repertoire", rank),
    };
    Some((label, notes))
}
