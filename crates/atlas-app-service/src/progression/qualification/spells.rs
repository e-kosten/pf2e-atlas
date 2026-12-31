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
    Some(format!(
        "{rank} · Level {} · Choose {count}",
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
    let ranked = |notes: &mut Vec<String>, label: &str, listed: u8| {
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
                Book if rule.limit == StudiousSpell => "Add to your spellbook if missing".into(),
                atlas_domain::SpellChange::Familiar => {
                    if rule.picks().is_some() {
                        "Choose for your familiar".into()
                    } else {
                        "Your familiar learns this spell".into()
                    }
                }
                atlas_domain::SpellChange::Dirge => "Add to your dirge · Cast as occult".into(),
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
                Repertoire => {
                    let title = match rule.limit {
                        AttunedSignature => {
                            notes.push("While attuned, this is a signature spell. Dispersal removes this source.".into());
                            "Apparition repertoire"
                        }
                        Gift => "Bloodline gift",
                        MysteryGift => "Mystery spell",
                        _ => "Add to repertoire",
                    };
                    match rule.learned_rank {
                        Cantrip => format!("{title} · Cantrip"),
                        Exact { rank } => ranked(&mut notes, title, rank),
                        _ => title.into(),
                    }
                }
                Preparation if rule.limit == Creed => {
                    "Eligible for creed slots · Prepare as divine".into()
                }
                Preparation if rule.limit == BothFonts => {
                    "Either font permits this preparation".into()
                }
                Preparation => {
                    "Font preparation · Requires deity permission and the corresponding font".into()
                }
                Substitution => {
                    "Cast instead of a prepared healing font spell of the same rank".into()
                }
                List => "Add to your spell list · Learn separately".into(),
                Casting if rule.limit == Medic => {
                    "Familiar casts Heal on you once per day · Two ranks below your highest slot"
                        .into()
                }
                Casting => "Cast from the restricted slot without adding to your repertoire".into(),
                Innate => {
                    let tr = rule
                        .tradition()
                        .map_or(String::new(), |t| format!("{t:?} "));
                    let frequency = if matches!(rule.limit, AtWill | InnateChoice) {
                        "at will"
                    } else {
                        "once per day"
                    };
                    let text = format!("{tr}innate spell · {frequency}");
                    match rule.cast_rank {
                        Exact { rank } => ranked(&mut notes, &text, rank),
                        HalfLevelUp => format!("{text} · Heightens with level"),
                        _ => text,
                    }
                }
                Focus => match rule.limit {
                    FocusGrant => "Focus spell".into(),
                    HexChoice => "Choose one initial hex".into(),
                    Hex => "Hex".into(),
                    Order => "Order spell".into(),
                    Conflux => "Conflux spell".into(),
                    Grave => "Grave spell".into(),
                    Link => "Link spell".into(),
                    Bloodline => "Initial bloodline spell".into(),
                    AdvancedBloodline => "Requires Advanced Bloodline".into(),
                    GreaterBloodline => "Requires Greater Bloodline".into(),
                    PrimaryApparition => "Vessel spell · While this apparition is primary".into(),
                    InitialRevelation => "Initial revelation spell".into(),
                    AdvancedRevelation => "Requires Advanced Revelation".into(),
                    GreaterRevelation => "Requires Greater Revelation".into(),
                    AdvancedSchool => "Requires Advanced School Spell".into(),
                    InitialSchool => "Initial school spell".into(),
                    ProtectedCantrip => "Composition cantrip".into(),
                    _ => "Composition focus spell".into(),
                },
                _ => "Spell benefit".into(),
            }
        }
        SpellBenefit::ClericList { rank } => ranked(&mut notes, "Cleric spell list", rank),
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
            let label = ranked(&mut notes, "Arcane innate spell at will", rank);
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
        SpellBenefit::Repertoire { rank } => ranked(&mut notes, "Psychic repertoire", rank),
    };
    Some((label, notes))
}
