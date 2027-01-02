//! Context belongs to a particular award, not to the spell's own entry.
use atlas_app_model::ProgressionAccessOccurrenceView as Occurrence;
use atlas_domain::{
    DivineFont, InnateUses, PsiCantripRole, Receipt, ReceiptRole, SourceRecordSummary,
    SpellBenefit, SpellDuration, SpellItemUse,
};

pub(super) fn picker_heading(receipt: &Receipt) -> Option<&'static str> {
    use atlas_domain::{SpellChange, SpellLimit};
    Some(match receipt.spell.as_ref()? {
        SpellBenefit::ClericList { .. } => "Cleric spell list",
        SpellBenefit::Curriculum { .. } => "Curriculum",
        SpellBenefit::Rule { rule }
            if matches!(
                rule.limit,
                SpellLimit::InitialSchool | SpellLimit::AdvancedSchool
            ) =>
        {
            "School spells"
        }
        benefit
            if benefit.change() == SpellChange::Repertoire
                && receipt.role == ReceiptRole::Automatic =>
        {
            "Repertoire grants"
        }
        _ => return None,
    })
}

fn curriculum_count(receipt: &Receipt) -> Option<u8> {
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
    if matches!(receipt.spell, Some(SpellBenefit::FontPreparation { .. })) {
        return Some(format!("Font spells · Level {}", timing.earliest_level?));
    }
    if let Some(SpellBenefit::Innate {
        origin,
        uses: InnateUses::SharedDaily,
        ..
    }) = receipt.spell
    {
        let tradition = origin
            .tradition()
            .filter(|_| !member_tradition)
            .map_or(String::new(), |t| format!("{t:?} · "));
        return Some(format!(
            "{tradition}Once per day · Choose when casting · Level {}",
            timing.earliest_level?
        ));
    }
    if let Some(SpellBenefit::Curriculum { rank, .. }) = &receipt.spell {
        let level = timing.earliest_level?;
        let count = curriculum_count(receipt)?;
        let label = match rank {
            atlas_domain::SpellRank::Cantrip => "Cantrips".to_owned(),
            atlas_domain::SpellRank::Exact { rank } => format!("Rank {rank}"),
            _ => return None,
        };
        return Some(format!("{label} · Level {level} · Choose {count}"));
    }
    let SpellBenefit::Rule { rule } = receipt.spell.as_ref()? else {
        return None;
    };
    use atlas_domain::{SpellChange as Change, SpellLimit as Limit};
    let level = timing.earliest_level?;
    if rule.change == Change::Preparation {
        match rule.limit {
            Limit::BothFonts => return Some(format!("Either font · Level {level}")),
            Limit::BattleFont => return Some(format!("Battle auras · Level {level}")),
            _ => {}
        }
    }
    let choice = match rule.limit {
        Limit::DailyRoll { .. } | Limit::TemporaryRepertoire => return None,
        Limit::FrequencyChoice { daily } => {
            Some(format!("Choose one · Increase to {daily} times per day"))
        }
        Limit::PetSpell { .. } => Some(
            "Choose one for your pet · Once per day, or once per hour for Phase Familiar"
                .to_owned(),
        ),
        Limit::InnateChoice => Some("Choose one cantrip · At will".to_owned()),
        Limit::SharedInnateChoice { daily } => Some(format!(
            "Choose one · {daily} daily uses shared with your hierophant"
        )),
        Limit::MythicInnateChoice { school_maximum } => Some(format!(
            "Choose one · Once per day · Your chosen sin’s spells through rank {school_maximum} also qualify"
        )),
        Limit::NewRituals => Some(format!("Learn {} new rituals", rule.picks()?)),
        Limit::PreparedDailyChoice => Some("Choose one each day · Cast once".to_owned()),
        Limit::PreparedCantripChoice => Some("Choose one cantrip each day".to_owned()),
        Limit::SlotFreeChoice => Some("Choose one · Cast once per day without a slot".into()),
        Limit::DailyChoice => Some(format!("Choose {} · Once per day each", rule.picks()?)),
        Limit::FocusChoice => Some("Choose one focus spell".to_owned()),
        Limit::AccessibleFocusChoice => {
            Some("Choose one · Other accessible qi spells of this rank also qualify".to_owned())
        }
        _ => None,
    };
    if let Some(choice) = choice {
        let tradition = rule
            .tradition()
            .filter(|_| !member_tradition)
            .map_or(String::new(), |t| format!("{t:?} · "));
        let rank = match (rule.limit, rule.cast_rank) {
            (
                Limit::DailyChoice | Limit::SlotFreeChoice,
                atlas_domain::SpellRank::Heightening { initial, .. },
            ) => format!("Rank {initial} · "),
            _ => String::new(),
        };
        return Some(format!("{tradition}{choice} · {rank}Level {level}"));
    }
    let series = series_note(receipt);
    let count = rule.picks();
    let rank = match rule.listed_rank {
        atlas_domain::SpellRank::Cantrip => "Cantrips".to_owned(),
        atlas_domain::SpellRank::Exact { rank } => format!("Rank {rank}"),
        _ => return None,
    };
    if series.is_some() && count.is_none() {
        return Some(format!("{rank} · Level {level}"));
    }
    Some(format!("{rank} · Level {level} · Choose {}", count?))
}

const ATTUNED: &str = "Spells from this apparition are signature spells while attuned. Dispersal removes this source.";

pub(super) fn series_note(receipt: &Receipt) -> Option<String> {
    use atlas_domain::{SpellChange as Change, SpellLimit as Limit};
    let SpellBenefit::Rule { rule } = receipt.spell.as_ref()? else {
        return None;
    };
    match (rule.change, rule.limit) {
        (Change::Repertoire, Limit::AttunedSignature) => Some(ATTUNED.into()),
        (Change::Repertoire, Limit::MysteryGift) => {
            Some("Your mystery adds these spells to your repertoire.".into())
        }
        (Change::Repertoire, Limit::Gift) => {
            Some("Your bloodline adds these spells to your repertoire.".into())
        }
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
                notes.push(format!("Rank {master} if you’re a master in Arcana, or rank {legendary} if you’re legendary."));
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
                    notes.push(format!("Rank {next} at level {first_level}, then +{increment} every {interval} levels up to rank {maximum}."));
                }
                ranked(notes, &text, initial)
            }
            _ => text,
        }
    };
    let label = match spell {
        SpellBenefit::Innate {
            uses,
            origin,
            cast_rank,
            ..
        } => {
            match uses.duration() {
                SpellDuration::Item { condition } => notes.push(item_requirement(condition).into()),
                SpellDuration::WithinTerritory => {
                    notes.push("Within your claimed territory.".into())
                }
                _ => {}
            }
            let tr = origin
                .tradition()
                .map_or(String::new(), |t| format!("{t:?} "));
            let frequency = match uses {
                InnateUses::AtWill { .. } => "at will",
                InnateUses::SharedDaily => "choose when casting · One shared daily use",
            };
            innate(
                &mut notes,
                atlas_domain::SpellRecipient::Caster,
                *cast_rank,
                tr,
                frequency.into(),
            )
        }
        SpellBenefit::Rule { rule } => {
            use atlas_domain::{SpellChange::*, SpellLimit::*, SpellRank::*};
            match rule.duration {
                SpellDuration::Item { condition } => notes.push(item_requirement(condition).into()),
                SpellDuration::WithinTerritory => {
                    notes.push("Within your claimed territory.".into())
                }
                _ => {}
            }
            if let (Casting, FrequencyChoice { daily }) = (rule.change, rule.limit) {
                return Some((
                    format!("Choose one innate spell · Increase to {daily} times per day"),
                    notes,
                ));
            }
            match rule.change {
                Learned if matches!(rule.limit, NewRituals) => "Choose a ritual you haven’t learned".into(),
                Book if rule.limit == StudiousSpell => "Add to your spellbook if missing".into(),
                atlas_domain::SpellChange::Familiar => {
                    if rule.picks().is_some() {
                        "Choose for your familiar".into()
                    } else {
                        "Your familiar learns this spell".into()
                    }
                }
                atlas_domain::SpellChange::Dirge => "Add to your dirge · Cast as occult".into(),
                Book if rule.limit == Keepsake => "Add to keepsake".into(),
                LearnPermission if rule.limit == FreeLearning => {
                    "Learn a Spell without paying the cost".into()
                }
                Substitution if rule.limit == TurnReplacement => "Exchange a prepared spell at the start of your turn · Same rank · Once per round".into(),
                Casting if rule.limit == Halcyon => "Rank-6 halcyon spell".into(),
                Substitution if rule.limit == PreparedReplacement => {
                    "Replace a prepared spell of the same rank · 10 minutes".into()
                }
                Preparation if matches!(rule.duration, SpellDuration::Item { condition: SpellItemUse::WornOrBonded }) => {
                    "Add to your prepared cantrips".into()
                }
                Preparation if rule.limit == SlotPermission => {
                    "Eligible for restricted preparation".into()
                }
                Signature if rule.limit == SignatureIfKnown => {
                    "Signature if already in your repertoire".into()
                }
                Repertoire => {
                    let title = match rule.limit {
                        AttunedSignature => {
                            notes.push(ATTUNED.into());
                            "Apparition repertoire"
                        }
                        TemporaryRepertoire => {
                            if let atlas_domain::SpellTrigger::AfterHarvestBlood { per_hour } = rule.trigger {
                                notes.push(format!("Up to {per_hour} per hour, immediately after Harvest Blood."));
                            }
                            notes.push("Removed on reuse, at daily preparations or after 24 hours, whichever comes first.".into());
                            "Temporary repertoire spell"
                        }
                        ApparitionAddition => "Add to apparition repertoire",
                        RepertoireChoice => "Repertoire choice",
                        Gift => "Bloodline gift",
                        MysteryGift => "Mystery spell",
                        _ => "Add to repertoire",
                    };
                    match rule.learned_rank {
                        Cantrip => format!("{title} · Cantrip"),
                        BloodMagic { base, surging, exultant } => {
                            notes.push(format!("You can choose rank {surging} with Surging Blood Magic or rank {exultant} with Exultant Blood Magic."));
                            ranked(&mut notes, title, base)
                        }
                        Exact { rank } => ranked(&mut notes, title, rank),
                        _ => title.into(),
                    }
                }
                Preparation if rule.limit == Creed => {
                    "Eligible for creed slots · Prepare as divine".into()
                }
                Preparation if rule.limit == BattleFont => {
                    "Prepare in a battle font slot · Uses your class DC".into()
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
                Heighten if rule.limit==HeightenedGrant => match rule.cast_rank {
                    Exact{rank} => format!("Heighten the original grant to rank {rank}"),
                    _ => "Heighten the original grant".into(),
                },
                List if rule.limit==FocusAccess => "Access to this focus spell · Requires the granting option".into(),
                Casting if rule.limit==OnDeath => "Familiar casts on death · One rank below your highest slot".into(),
                List if rule.limit==CurriculumAccess => "Eligible for preparation or repertoire in the qualifying tradition".into(),
                List => "Add to your spell list · Learn separately".into(),
                Casting if rule.limit == RepertoireRequired => {
                    "Requires this spell in your repertoire · Use a spell slot".into()
                }
                Casting if rule.limit == Fervor => "During emotional fervor · Spend a slot of at least the spell’s rank and cast at that rank".into(),
                Casting if rule.limit == SlotFreeChoice => "Choose one · Cast once per day without a slot".into(),
                Casting if rule.limit == SlotFreeAlternative => "Cast at rank 8 instead · Shares the daily use".into(),
                Casting if rule.limit == DailyCast => {
                    let who = match rule.recipient {
                        atlas_domain::SpellRecipient::Eidolon => "Eidolon casts",
                        atlas_domain::SpellRecipient::Familiar => "Familiar casts",
                        _ => "Cast",
                    };
                    let text = format!("{who} once per day");
                    if let Exact { rank } = rule.cast_rank {
                        ranked(&mut notes, &text, rank)
                    } else {
                        text
                    }
                }
                Casting if rule.limit == Medic => {
                    "Familiar casts Heal on you once per day · Two ranks below your highest slot"
                        .into()
                }
                Casting if rule.duration.requires_item() => {
                    if let Exact { rank } = rule.cast_rank {
                        ranked(&mut notes, "Cast at will", rank)
                    } else {
                        "Cast at will".into()
                    }
                }
                Casting => match (rule.limit, rule.cast_rank) {
                    (RestrictedCast, Exact { rank }) => ranked(&mut notes, "Cast with the associated spell", rank),
                    _ => "Cast from the restricted slot without adding to your repertoire".into(),
                },
                Innate if rule.duration == SpellDuration::OneDay && rule.limit == SingleUse => {
                    let tradition = rule.tradition().map_or("", |t| t.as_str());
                    format!("Cast one {tradition} cantrip within the next day")
                }
                Innate => {
                    let tr = rule
                        .tradition()
                        .map_or(String::new(), |t| format!("{t:?} "));
                    let frequency = match rule.limit {
                        PetSpell { hourly: true } => {
                            "choose one · Your pet only · Once per hour without a Focus Point"
                                .to_owned()
                        }
                        PetSpell { hourly: false } => {
                            "choose one · Your pet only · Once per day".to_owned()
                        }
                        AtWillDamage { .. } | InnateChoice => "at will".to_owned(),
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
                        MythicInnateChoice { .. } => {
                            "choose one · Once per day · Mythic proficiency".to_owned()
                        }
                        PermanentSelfChoice { lower, higher } => {
                            let option = |use_: atlas_domain::SpellUse| {
                                let duration = use_
                                    .minutes
                                    .map_or(String::new(), |m| format!(" for {m} minutes"));
                                let uses = match use_.daily {
                                    1 => "once".to_owned(),
                                    2 => "twice".to_owned(),
                                    n => format!("{n} times"),
                                };
                                format!("rank {} {uses} per day{duration}", use_.rank)
                            };
                            format!(
                                "self only · Choose permanently between {} and {}",
                                option(lower),
                                option(higher)
                            )
                        }
                        DailyRoll {rolls,sides,face} => format!("roll {rolls}d{sides} during daily preparations · Cast once for each {face} rolled"),
                        PreparedDailyChoice => {
                            "choose during daily preparations · Once that day".to_owned()
                        }
                        PreparedCantripChoice => {
                            "choose during daily preparations · At will".to_owned()
                        }
                        DailyChoice => format!("choose {} · Once per day each",rule.picks()?),
                        UnspecifiedFrequency => "frequency unspecified".to_owned(),
                        _ => "once per day".to_owned(),
                    };
                    innate(&mut notes,rule.recipient,rule.cast_rank,tr,frequency)
                }
                Focus => match rule.limit {
                    DomainSpell => "Initial domain spell".into(),
                    AlternateDomain => "Alternate domain spell".into(),
                    AdvancedDomain => "Advanced domain spell".into(),
                    FocusGrant if rule.recipient == atlas_domain::SpellRecipient::Eidolon => {
                        "Eidolon casts · Shared focus pool".into()
                    }
                    FervorFocus => "Focus spell · Only during emotional fervor".into(),
                    FocusGrant => "Focus spell".into(),
                    AccessibleFocusChoice => {
                        "Qi spell choice · Other accessible spells of this rank also qualify".into()
                    }
                    FocusChoice => "Choose one focus spell".into(),
                    HexChoice => "Choose one initial hex".into(),
                    Hex => "Hex".into(),
                    Order => "Order spell".into(),
                    Conflux => "Conflux spell".into(),
                    Grave if rule.listed_rank == Cantrip => "Grave cantrip".into(),
                    Grave => "Grave spell".into(),
                    Link if rule.listed_rank == Cantrip => "Link cantrip".into(),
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
        SpellBenefit::Curriculum { pool, rank, .. } => {
            let count = curriculum_count(receipt)?;
            let scope = match pool {
                atlas_domain::SpellPool::CurriculumAndBranch => {
                    "the trunk and your chosen branch together"
                }
                atlas_domain::SpellPool::CurriculumAndSin => {
                    "the school and your chosen sin together"
                }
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
            DivineFont::Heal => "Prepare in healing font slots".into(),
            DivineFont::Harm => "Prepare in harmful font slots".into(),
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
