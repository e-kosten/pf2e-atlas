//! Context belongs to a particular award, not to the spell's own entry.
use atlas_app_model::ProgressionAccessOccurrenceView as Occurrence;
use atlas_domain::{
    CastGrant as Cast, DivineFont, InnateUses, ListAccess, PreparationGrant, PsiCantripRole,
    Receipt, ReceiptRole, RepertoireGrant as Entry, Replacement, SourceRecordSummary, SpellBenefit,
    SpellDuration, SpellItemUse, StudyGrant,
};

pub(super) fn picker_heading(receipt: &Receipt) -> Option<&'static str> {
    use atlas_domain::SpellChange;
    Some(match receipt.spell.as_ref()? {
        SpellBenefit::ClericList { .. } => "Cleric spell list",
        SpellBenefit::Curriculum { .. } => "Curriculum",
        SpellBenefit::Focus {
            role: atlas_domain::FocusSpell::InitialSchool | atlas_domain::FocusSpell::AdvancedSchool,
            ..
        } => "School spells",
        benefit
            if benefit.change() == SpellChange::Repertoire
                && receipt.role == ReceiptRole::Automatic =>
        {
            "Repertoire grants"
        }
        _ => return None,
    })
}

fn selection_count(receipt: &Receipt) -> Option<u8> {
    let (_, _, atlas_domain::SpellAmount::Choose { maximum, .. }) =
        receipt.spell.as_ref()?.choice_terms()?
    else {
        return None;
    };
    Some(maximum)
}

pub(super) fn group(
    receipt: &Receipt,
    timing: atlas_domain::OutcomeTiming,
    member_tradition: bool,
) -> Option<String> {
    use atlas_domain::{FocusSpell as F, InnateUses as I, SpellBenefit as B, SpellRank as Rank};
    let level = timing.earliest_level?;
    let count = selection_count(receipt);
    let ranked = |rank: &Rank| {
        let rank = match rank {
            Rank::Cantrip => "Cantrips".to_string(),
            Rank::Exact { rank } => format!("Rank {rank}"),
            _ => return None,
        };
        if series_note(receipt).is_some() && count.is_none() {
            Some(format!("{rank} · Level {level}"))
        } else {
            Some(format!("{rank} · Level {level} · Choose {}", count?))
        }
    };
    let (origin, choice, rank) = match receipt.spell.as_ref()? {
        B::FontPreparation { .. } => return Some(format!("Font spells · Level {level}")),
        B::Prepare {
            permission: PreparationGrant::BothFonts,
            ..
        } => return Some(format!("Either font · Level {level}")),
        B::Prepare {
            permission: PreparationGrant::BattleFont,
            ..
        } => return Some(format!("Battle auras · Level {level}")),
        B::Curriculum { rank, .. }
        | B::Study {
            learned_rank: rank, ..
        } => return ranked(rank),
        B::RepertoireEntry {
            grant: Entry::TemporaryRepertoire,
            ..
        } => return None,
        B::RepertoireEntry { listed_rank, .. } => return ranked(listed_rank),
        B::RitualChoice { count, .. } => {
            return Some(format!("Learn {count} new rituals · Level {level}"));
        }
        B::Focus { origin, role, rank } => {
            let label = match role {
                F::FocusChoice => "Choose one focus spell",
                F::AccessibleFocusChoice => {
                    "Choose one · Other accessible qi spells of this rank also qualify"
                }
                _ => return ranked(rank),
            };
            (origin, label.to_owned(), None)
        }
        B::Cast {
            origin,
            uses,
            cast_rank,
            ..
        } => {
            let label = match uses {
                Cast::FrequencyChoice { daily } => {
                    format!("Choose one · Increase to {daily} times per day")
                }
                Cast::SlotFreeChoice => "Choose one · Cast once per day without a slot".to_owned(),
                _ => return None,
            };
            (
                origin,
                label,
                (*uses == Cast::SlotFreeChoice).then_some(cast_rank),
            )
        }
        B::Innate {
            uses,
            origin,
            cast_rank,
            ..
        } => {
            let label = match uses {
                I::SharedDaily => "Once per day · Choose when casting".into(),
                I::PetSpell { .. } => {
                    "Choose one for your pet · Once per day, or once per hour for Phase Familiar"
                        .into()
                }
                I::InnateChoice => "Choose one cantrip · At will".into(),
                I::SharedInnateChoice { daily } => {
                    format!("Choose one · {daily} daily uses shared with your hierophant")
                }
                I::MythicInnateChoice { school_maximum } => {
                    format!(
                        "Choose one · Once per day · Your chosen sin’s spells through rank {school_maximum} also qualify"
                    )
                }
                I::PreparedDailyChoice => "Choose one each day · Cast once".into(),
                I::PreparedCantripChoice => "Choose one cantrip each day".into(),
                I::DailyChoice { count } => format!("Choose {count} · Once per day each"),
                _ => return None,
            };
            (
                origin,
                label,
                matches!(uses, I::DailyChoice { .. }).then_some(cast_rank),
            )
        }
        _ => return None,
    };
    let tradition = origin
        .tradition()
        .filter(|_| !member_tradition)
        .map_or(String::new(), |t| format!("{t:?} · "));
    let rank = match rank {
        Some(Rank::Heightening { initial, .. }) => format!("Rank {initial} · "),
        _ => String::new(),
    };
    Some(format!("{tradition}{choice} · {rank}Level {level}"))
}

const ATTUNED: &str = "Spells from this apparition are signature spells while attuned. Dispersal removes this source.";

pub(super) fn series_note(receipt: &Receipt) -> Option<String> {
    let SpellBenefit::RepertoireEntry { grant, .. } = receipt.spell.as_ref()? else {
        return None;
    };
    match grant {
        Entry::AttunedSignature => Some(ATTUNED.into()),
        Entry::MysteryGift => Some("Your mystery adds these spells to your repertoire.".into()),
        Entry::Gift => Some("Your bloodline adds these spells to your repertoire.".into()),
        _ => None,
    }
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

fn item_requirement(condition: SpellItemUse) -> &'static str {
    match condition {
        SpellItemUse::Worn => "While wearing the item.",
        SpellItemUse::WornOrBonded => "While you wear the mask or have it as your bonded item.",
        SpellItemUse::Held => "While holding the item.",
        SpellItemUse::Wielded => "While wielding the weapon.",
        SpellItemUse::Wayfinder => "Activate your wayfinder to cast this spell.",
        SpellItemUse::Resonant => "While the stone’s resonant power is active.",
        SpellItemUse::Orbiting => "While the invested stone orbits you.",
        SpellItemUse::PlayingInstrument => "While playing the instrument and honoring its bargain.",
        SpellItemUse::Consultation => "Consult the text when you Learn a Spell.",
        SpellItemUse::Preparation => "Use the grimoire during daily preparations.",
    }
}

pub(crate) fn summary(
    receipt: &Receipt,
    target: Option<&SourceRecordSummary>,
) -> Option<(String, Vec<String>)> {
    let spell = receipt.spell.as_ref()?;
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
    let innate = |notes: &mut Vec<String>, recipient, cast_rank, tr: String, frequency: String| {
        use atlas_domain::SpellRank::*;
        let recipient = match recipient {
            atlas_domain::SpellRecipient::Caster => "",
            atlas_domain::SpellRecipient::Follower => "Follower · ",
            atlas_domain::SpellRecipient::Ally => "Ally · ",
            atlas_domain::SpellRecipient::Familiar => "Familiar · ",
            atlas_domain::SpellRecipient::Eidolon => "Eidolon · ",
        };
        let text = if tr.is_empty() {
            format!("{recipient}Innate spell · {frequency}")
        } else {
            format!("{recipient}{tr}innate spell · {frequency}")
        };
        match cast_rank {
            Arcana {
                base,
                master,
                legendary,
            } => {
                notes.push(format!(
                    "Rank {master} if you’re a master in Arcana, or rank {legendary} if you’re legendary."
                ));
                ranked(notes, &text, base)
            }
            Exact { rank } => ranked(notes, &text, rank),
            HalfLevelMinus { ranks } => {
                format!("{text} · Half your level rounded up, minus {ranks}")
            }
            HalfLevelUp => format!("{text} · Heightens with level"),
            Highest { offset: 1 } => format!("{text} · One rank below your highest"),
            Heightening {
                initial,
                first_level,
                increment,
                interval,
                maximum,
            } => {
                let next = initial + increment;
                if next == maximum {
                    notes.push(format!("Rank {maximum} at level {first_level}."));
                } else {
                    notes.push(format!(
                        "Rank {next} at level {first_level}, then +{increment} every {interval} levels up to rank {maximum}."
                    ));
                }
                ranked(notes, &text, initial)
            }
            _ => text,
        }
    };
    use atlas_domain::{SpellBenefit as B, SpellRank::*};
    match spell.duration() {
        SpellDuration::Item { condition } => notes.push(item_requirement(condition).into()),
        SpellDuration::WithinTerritory => notes.push("Within your claimed territory.".into()),
        _ => {}
    }
    let label = match spell {
        SpellBenefit::Focus { rank, role, .. } => {
            use atlas_domain::{FocusSpell::*, SpellRank::Cantrip};
            match role {
                DomainSpell => "Initial domain spell".into(),
                AlternateDomain => "Alternate domain spell".into(),
                AdvancedDomain => "Advanced domain spell".into(),
                Grant {
                    recipient: atlas_domain::SpellRecipient::Eidolon,
                    ..
                } => "Eidolon casts · Shared focus pool".into(),
                FervorFocus => "Focus spell · Only during emotional fervor".into(),
                Grant { .. } => "Focus spell".into(),
                AccessibleFocusChoice => "Qi spell choice · Other accessible spells of this rank also qualify".into(),
                FocusChoice => "Choose one focus spell".into(),
                HexChoice => "Choose one initial hex".into(),
                Hex => "Hex".into(),
                Order | OrderChoice => "Order spell".into(),
                Conflux => "Conflux spell".into(),
                Grave if *rank == Cantrip => "Grave cantrip".into(),
                Grave => "Grave spell".into(),
                Link if *rank == Cantrip => "Link cantrip".into(),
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
                Composition => "Composition focus spell".into(),
            }
        }

        B::Innate {
            uses: InnateUses::SingleUse,
            duration: SpellDuration::OneDay,
            origin,
            ..
        } => {
            let tradition = origin.tradition().map_or("", |t| t.as_str());
            format!("Cast one {tradition} cantrip within the next day")
        }
        B::Innate {
            uses,
            cast_rank,
            origin,
            recipient,
            ..
        } => {
            use InnateUses::*;
            let tr = origin.tradition().map_or(String::new(), |t| format!("{t:?} "));
            let frequency = match *uses {
                PetSpell { hourly: true } => "choose one · Your pet only · Once per hour without a Focus Point".to_owned(),
                PetSpell { hourly: false } => "choose one · Your pet only · Once per day".to_owned(),
                AtWill | InnateChoice => "at will".to_owned(),
                PerDay { count: 2 } => "twice per day".to_owned(),
                PerDay { count } => format!("{count} times per day"),
                PerWeek { count: 1 } => "once per week".to_owned(),
                PerWeek { count: 2 } => "twice per week".to_owned(),
                PerWeek { count } => format!("{count} times per week"),
                OncePerHour => "once per hour".to_owned(),
                EveryTenMinutes => "once every 10 minutes".to_owned(),
                SingleUse => "single use".to_owned(),
                SharedInnateChoice { daily } => {
                    format!("choose one · {daily} daily uses shared with your hierophant")
                }
                MythicInnateChoice { .. } => "choose one · Once per day · Mythic proficiency".to_owned(),
                PermanentSelfChoice { lower, higher } => {
                    let option = |use_: atlas_domain::SpellUse| {
                        let duration = use_.minutes.map_or(String::new(), |m| format!(" for {m} minutes"));
                        let uses = match use_.daily {
                            1 => "once".to_owned(),
                            2 => "twice".to_owned(),
                            n => format!("{n} times"),
                        };
                        format!("rank {} {uses} per day{duration}", use_.rank)
                    };
                    format!("self only · Choose permanently between {} and {}", option(lower), option(higher))
                }
                DailyRoll { rolls, sides, face } => {
                    format!("roll {rolls}d{sides} during daily preparations · Cast once for each {face} rolled")
                }
                PreparedDailyChoice => "choose during daily preparations · Once that day".to_owned(),
                PreparedCantripChoice => "choose during daily preparations · At will".to_owned(),
                DailyChoice { count } => format!("choose {count} · Once per day each"),
                UnspecifiedFrequency => "frequency unspecified".to_owned(),

                SharedDaily => "choose when casting · One shared daily use".to_owned(),
                ConvertedFocus | ConvertedFocusCantrip | OncePerDayEach => "once per day".to_owned(),
            };
            innate(&mut notes, *recipient, *cast_rank, tr, frequency)
        }
        B::RepertoireEntry {
            grant,
            trigger,
            learned_rank,
            ..
        } => {
            use Entry::*;
            let title = match grant {
                AttunedSignature => {
                    notes.push(ATTUNED.into());
                    "Apparition repertoire"
                }
                TemporaryRepertoire => {
                    if let atlas_domain::SpellTrigger::AfterHarvestBlood { per_hour } = trigger {
                        notes.push(format!("Up to {per_hour} per hour, immediately after Harvest Blood."));
                    }
                    notes.push("Removed on reuse, at daily preparations or after 24 hours, whichever comes first.".into());
                    "Temporary repertoire spell"
                }
                ApparitionAddition => "Add to apparition repertoire",
                RepertoireChoice { .. } => "Repertoire choice",
                Gift => "Bloodline gift",
                MysteryGift => "Mystery spell",
                _ => "Add to repertoire",
            };
            match *learned_rank {
                Cantrip => format!("{title} · Cantrip"),
                BloodMagic { base, surging, exultant } => {
                    notes.push(format!(
                        "You can choose rank {surging} with Surging Blood Magic or rank {exultant} with Exultant Blood Magic."
                    ));
                    ranked(&mut notes, title, base)
                }
                Exact { rank } => ranked(&mut notes, title, rank),
                _ => title.into(),
            }
        }

        B::RitualChoice { .. } => "Choose a ritual you haven’t learned".into(),
        B::Study { grant, .. } => match grant {
            StudyGrant::StudiousSpell => "Add to your spellbook if missing",
            StudyGrant::FamiliarChoice => "Choose for your familiar",
            StudyGrant::FamiliarOffList => "Your familiar learns this spell even if it’s off your list",
            StudyGrant::Familiar => "Your familiar learns this spell",
            StudyGrant::Dirge => "Add to your dirge · Cast as occult",
            StudyGrant::Keepsake => "Add to keepsake",
        }
        .into(),
        B::FreeLearning { .. } => "Learn a Spell without paying the cost".into(),
        B::Substitute { replacement, .. } => match replacement {
            Replacement::TurnReplacement => "Exchange a prepared spell at the start of your turn · Same rank · Once per round",
            Replacement::PreparedReplacement => "Replace a prepared spell of the same rank · 10 minutes",
            Replacement::Channel => "Cast instead of a prepared healing font spell of the same rank",
        }
        .into(),
        B::Prepare { permission, .. } => match permission {
            PreparationGrant::Item {
                condition: SpellItemUse::WornOrBonded,
                ..
            } => "Add to your prepared cantrips",
            PreparationGrant::Item { .. } | PreparationGrant::Restricted { .. } => "Eligible for restricted preparation",
            PreparationGrant::Creed { .. } => "Eligible for creed slots · Prepare as divine",
            PreparationGrant::BattleFont => "Prepare in a battle font slot · Uses your class DC",
            PreparationGrant::BothFonts => "Either font permits this preparation",
        }
        .into(),
        B::SignatureIfKnown { .. } => "Signature if already in your repertoire".into(),
        B::HeightenGrant { cast_rank, .. } => match cast_rank {
            Exact { rank } => format!("Heighten the original grant to rank {rank}"),
            _ => "Heighten the original grant".into(),
        },
        B::SpellList { access, .. } => match access {
            ListAccess::FocusAccess => "Access to this focus spell · Requires the granting option",
            ListAccess::CurriculumAccess => "Eligible for preparation or repertoire in the qualifying tradition",
            ListAccess::ListOnly => "Add to your spell list · Learn separately",
        }
        .into(),
        B::Cast {
            uses,
            cast_rank,
            recipient,
            duration,
            ..
        } => match uses {
            Cast::FrequencyChoice { daily } => format!("Choose one innate spell · Increase to {daily} times per day"),
            Cast::Halcyon => "Rank-6 halcyon spell".into(),
            Cast::OnDeath => "Familiar casts on death · One rank below your highest slot".into(),
            Cast::RepertoireRequired => "Requires this spell in your repertoire · Use a spell slot".into(),
            Cast::Fervor => "During emotional fervor · Spend a slot of at least the spell’s rank and cast at that rank".into(),
            Cast::SlotFreeChoice => "Choose one · Cast once per day without a slot".into(),
            Cast::SlotFreeAlternative => "Cast at rank 8 instead · Shares the daily use".into(),
            Cast::DailyCast | Cast::DailyOneActionOnOwner => {
                let who = match recipient {
                    atlas_domain::SpellRecipient::Eidolon => "Eidolon casts",
                    atlas_domain::SpellRecipient::Familiar => "Familiar casts",
                    _ => "Cast",
                };
                let text = if *uses==Cast::DailyOneActionOnOwner {
                    format!("{who} on you once per day · One action")
                }else { format!("{who} once per day") };
                match cast_rank {
                    Exact { rank } => ranked(&mut notes, &text, *rank),
                    Highest{offset:2} =>format!("{text} · Two ranks below your highest slot"),
                    _=>text,
                }
            }
            Cast::RestrictedCast if duration.requires_item() => {
                if let Exact { rank } = cast_rank {
                    ranked(&mut notes, "Cast at will", *rank)
                } else {
                    "Cast at will".into()
                }
            }
            Cast::RestrictedCast => {
                if let Exact { rank } = cast_rank {
                    ranked(&mut notes, "Cast with the associated spell", *rank)
                } else {
                    "Cast from the restricted slot without adding to your repertoire".into()
                }
            }
        },
        SpellBenefit::Curriculum { pool, rank, .. } => {
            let count = selection_count(receipt)?;
            let scope = match pool {
                atlas_domain::SpellPool::CurriculumAndBranch => "the trunk and your chosen branch together",
                atlas_domain::SpellPool::CurriculumAndSin => "the school and your chosen sin together",
                _ => "the curriculum",
            };
            notes.push(format!("Choose {count} for your spellbook from {scope}."));
            match rank {
                atlas_domain::SpellRank::Exact { rank } => {
                    format!("Curriculum choice · Rank {rank}")
                }
                _ => "Curriculum cantrip".into(),
            }
        }
        SpellBenefit::FontPreparation { font } => match font {
            DivineFont::Heal => "Requires deity permission · Prepare in healing font slots".into(),
            DivineFont::Harm => "Requires deity permission · Prepare in harmful font slots".into(),
        },
        SpellBenefit::SacrificePreparation { .. } => "Cast by sacrificing a prepared spell".into(),
        SpellBenefit::ClericList { rank } => ranked(&mut notes, "Cleric spell list", *rank),
        SpellBenefit::Devotion { requires_font } => {
            if let Some(font) = requires_font {
                let font = font.as_str();
                notes.push(format!("Your deity must allow {font}."));
            }
            if receipt.role == ReceiptRole::Offer {
                "Divine devotion spell choice".into()
            } else {
                "Divine devotion spell".into()
            }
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
        SpellBenefit::Repertoire { rank } => ranked(&mut notes, "Psychic repertoire", *rank),
    };
    Some((label, notes))
}
