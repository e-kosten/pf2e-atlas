//! Context belongs to a particular award, not to the spell's own entry.
use atlas_app_model::ProgressionAccessOccurrenceView as Occurrence;
use atlas_domain::{
    DivineFont, PsiCantripRole, Receipt, ReceiptRole, SourceRecordSummary, SpellBenefit,
};

pub(super) fn describe(
    route: &mut Occurrence,
    receipt: &Receipt,
    target: Option<&SourceRecordSummary>,
) {
    let Some(spell) = receipt.spell else { return };
    let base = target.and_then(super::super::spell_rank);
    let mut ranked = |label: &str, listed: u8| {
        if let Some(printed) = base
            && printed != listed
        {
            route.notes.push(format!("Base rank {printed}"));
            if listed < printed {
                route.notes.push(format!(
                    "This list entry does not allow casting below rank {printed}."
                ));
            }
        }
        format!("{label} · Rank {listed}")
    };
    route.label = match spell {
        SpellBenefit::ClericList { rank } => ranked("Cleric spell list", rank),
        SpellBenefit::Devotion { requires_font } => {
            if let Some(font) = requires_font {
                let font = match font {
                    DivineFont::Heal => "heal",
                    DivineFont::Harm => "harm",
                };
                route.notes.push(format!("Your deity must allow {font}."));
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
            route.notes.push(format!(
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
}
