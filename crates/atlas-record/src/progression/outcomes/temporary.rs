//! Written proficiency effects with a bounded lifetime. Trigger, expiry and
//! restrictions have independent evidence. No character state is evaluated.
use super::*;
use atlas_domain::{
    Expiration, GrantLifetime, OutcomeTrigger, ProficiencyChange, ProficiencyState, ProhibitedUse,
    ScopedPermission,
};

pub(super) fn daily(text: &str, parent: Option<&str>) -> GrantLifetime {
    let mut prohibited = vec![];
    if text.contains("you can't use it as a prerequisite for a skill increase or a permanent character option")
        || text.contains("you can't use them as a prerequisite for a skill increase or a permanent character option")
        || text.contains("you can't use it as a prerequisite for a permanent character option like a skill increase or a feat") {
        prohibited.extend([ProhibitedUse::SkillIncrease,ProhibitedUse::PermanentOption]);
    }
    GrantLifetime::Temporary {
        trigger: OutcomeTrigger::DailyPreparations,
        expires: parent.map_or(Expiration::NextDailyPreparations, |source| {
            Expiration::WithSource {
                source: source.into(),
            }
        }),
        prohibited,
        permission: None,
    }
}

/// A rank rule can look unconditional even when the text limits the
/// corresponding skill. Check the same subject for discovery and co-awards.
pub(in crate::progression) fn declaration(
    record: &SourceBackedRecord,
    skill: &str,
    selected: bool,
) -> Option<GrantLifetime> {
    let text = super::support::description(record)?;
    if !text.contains("This proficiency lasts ") {
        return None;
    }
    let target = if selected {
        "one skill of your choice"
    } else {
        STANDARD_SKILLS
            .iter()
            .copied()
            .find(|s| s.eq_ignore_ascii_case(skill))?
    };
    let mut result = None;
    for (offset, _) in text.match_indices("This proficiency lasts ") {
        let Some(sentence) = text[..offset]
            .trim()
            .strip_suffix('.')
            .and_then(|s| s.rsplit('>').next()?.rsplit(". ").next())
            .map(str::trim)
        else {
            continue;
        };
        // A linked co-award belongs to this same sentence. UUID components
        // contain periods, so only a sentence boundary separates grants.
        let sentence = sentence
            .split_once(" and gain the @UUID[")
            .map_or(sentence, |(training, _)| training);
        if !sentence.ends_with(&format!("trained in {target}"))
            && !sentence.ends_with(&format!("proficiency rank in {target}"))
        {
            continue;
        }
        if result.is_some() {
            return Some(GrantLifetime::Unknown);
        }
        let end = &text[offset..];
        if !end.starts_with("This proficiency lasts until you prepare again.") {
            return Some(GrantLifetime::Unknown);
        }
        let mut lifetime = daily(end.split("</p>").next().unwrap_or(end), None);
        if !sentence.starts_with("During your daily preparations, ")
            && let GrantLifetime::Temporary { trigger, .. } = &mut lifetime
        {
            *trigger = OutcomeTrigger::Unknown;
        }
        result = Some(lifetime);
    }
    result
}

/// A RollOption supplies the choice, not its timing. For a dependent
/// choice, the referenced source must independently establish the trigger.
pub(super) fn daily_choice(text: &str, rows: &mut [ProficiencyOutcome]) -> Option<()> {
    let prefix = "When you choose a skill in which to become trained with @UUID[Compendium.pf2e.feats-srd.Item.";
    let (parent, statement, expected) = if let Some((_, tail)) = text.split_once(prefix) {
        let (parent, tail) = tail.split_once("], you can also choose a skill in which ")?;
        let statement = format!("This lasts until your {parent} expires.");
        let tail = tail
            .strip_prefix("you're ")
            .or_else(|| tail.strip_prefix("you are "))?;
        if !tail.starts_with(&format!(
            "already trained and become an expert in that skill. {statement}"
        )) {
            return None;
        }
        (Some(parent), statement, ProficiencyRank::Expert)
    } else {
        let statement = "This proficiency lasts until you prepare again.";
        let (_, tail) = text.split_once("During your daily preparations, you can ")?;
        let (grant, _) = tail.split_once(&format!(" in one skill of your choice. {statement}"))?;
        if !matches!(
            grant,
            "reflect upon your life experiences to gain the trained proficiency rank"
                | "meditate upon fragmentary memories of your past lives to gain the trained proficiency rank"
                | "explore your memories of your past lives to become trained"
                | "cram on a certain subject to become temporarily trained"
                | "gain the trained proficiency rank"
                | "become trained"
                | "become temporarily trained"
        ) {
            return None;
        }
        (None, statement.to_owned(), ProficiencyRank::Trained)
    };
    for row in rows {
        if row.rank != expected
            || !matches!(&row.eligibility,Some(OutcomeCondition::PriorRank{subject,comparison:GrantComparison::Exact,rank}) if subject==&row.subject && *rank==expected.preceding())
        {
            return None;
        }
        row.lifetime = daily(text, parent);
        row.written = Some(statement.clone());
    }
    Some(())
}

const STEP: &str = "Choose one skill. You temporarily increase your proficiency rank with that skill by one step for ";
const STEPS: &str = " (from untrained to trained, trained to expert, and expert to master). This temporary increase adjusts your proficiency bonus and allows you to use skill actions based on this increased proficiency as normal. ";
const PREPARE: &str = "When you make your daily preparations, you can either gain the expert proficiency rank in one skill in which you're untrained or raise your proficiency rank to master in one skill in which you're trained or better.";
const PAIRED: &str = "You also gain one skill feat with a minimum requirement of your new rank in the chosen skill. For the purpose of meeting level prerequisites for this feat, your level is equal to half your level.";
const EXPIRY: &str = "This proficiency and feat last until you make your daily preparations again. Since the proficiency is temporary, you can't use it as a prerequisite for any permanent character option.";

fn complete_clause<'a>(text: &'a str, start: &str) -> Option<&'a str> {
    let (prefix, rest) = text.split_once(start)?;
    if !prefix.ends_with(". ") && !prefix.ends_with("<p>") && !prefix.is_empty() {
        return None;
    }
    if rest.contains(start) {
        return None;
    }
    Some(
        text[prefix.len()..]
            .strip_suffix("</p>")
            .unwrap_or(&text[prefix.len()..]),
    )
}

fn step_minutes(clause: &str, name: &str) -> Option<u16> {
    let (time, cap) = clause.strip_prefix(STEP)?.split_once(STEPS)?;
    let n = time
        .strip_suffix(" minute")
        .or_else(|| time.strip_suffix(" minutes"))?
        .parse::<u16>()
        .ok()?;
    let title = cap.strip_suffix(" can't increase a skill's proficiency rank beyond master.")?;
    (n > 0 && title == name && !title.is_empty()).then_some(n)
}

impl Context<'_> {
    pub(super) fn temporary_benefits(&self, evidence: &mut ProficiencyEvidence) {
        use atlas_foundry_model::generated::AbilitySystemSourceActionTypeSourceFromSchemaValue::{
            Action, Passive,
        };
        let ItemSourceView::FeatSource(feat) = self.item else {
            return;
        };
        let Some(action) = feat
            .system
            .as_value()
            .and_then(|s| s.action_type.as_value())
            .and_then(|a| a.value.as_value())
        else {
            return;
        };
        if !self.rules.is_empty() {
            return;
        }
        let Some(text) = self.description() else {
            return;
        };
        use ProficiencyRank::*;
        use ProficiencyState::*;
        let choices = if let Some(clause) = complete_clause(text, STEP)
            && action == &Action
            && let Some(name) = SourceNodeView::Item(self.item).name().value()
            && let Some(minutes) = step_minutes(clause, name)
        {
            [Trained, Expert, Master]
                .into_iter()
                .map(|rank| {
                    (
                        rank,
                        GrantComparison::Exact,
                        rank.preceding(),
                        ProficiencyChange::IncreaseOne,
                        GrantLifetime::event(Expiration::Minutes { minutes }),
                        clause,
                    )
                })
                .collect::<Vec<_>>()
        } else if action == &Passive
            && let Some(clause) = complete_clause(text, PREPARE)
            && clause == format!("{PREPARE} {PAIRED}</p>\n<p>{EXPIRY}")
        {
            [
                (Expert, GrantComparison::Exact, Untrained),
                (Master, GrantComparison::AtLeast, Ranked(Trained)),
            ]
            .into_iter()
            .map(|(rank, comparison, prior)| {
                (
                    rank,
                    comparison,
                    prior,
                    ProficiencyChange::GrantMinimum,
                    GrantLifetime::Temporary {
                        trigger: OutcomeTrigger::DailyPreparations,
                        expires: Expiration::NextDailyPreparations,
                        prohibited: vec![ProhibitedUse::PermanentOption],
                        permission: Some(ScopedPermission::PairedSkillFeat {
                            minimum_rank: rank,
                            level_divisor: 2,
                        }),
                    },
                    clause,
                )
            })
            .collect()
        } else {
            return;
        };
        for (rank, comparison, prior, change, lifetime, clause) in choices {
            for (option, name) in STANDARD_SKILLS.iter().enumerate() {
                let subject = ProficiencySubject::Skill {
                    name: (*name).into(),
                };
                let mut row = ProficiencyOutcome::fixed(
                    super::super::access::description().into(),
                    subject.clone(),
                    rank,
                );
                row.option = Some(option);
                row.selection = OutcomeSelection::Open;
                row.eligibility = Some(OutcomeCondition::PriorRank {
                    subject,
                    comparison,
                    rank: prior,
                });
                row.change = change;
                row.lifetime = lifetime.clone();
                row.written = Some(clause.into());
                evidence.outcomes.push(row);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(text: &str) -> Vec<ProficiencyOutcome> {
        with_action(
            text,
            if text.starts_with(PREPARE) {
                "passive"
            } else {
                "action"
            },
        )
    }
    fn with_action(text: &str, action: &str) -> Vec<ProficiencyOutcome> {
        let source = super::super::super::tests::record(
            "feats-srd",
            serde_json::json!({"_id":"OtherTemporary01","name":"Other Training","type":"feat","system":{"actionType":{"value":action},"level":{"value":9},"description":{"value":format!("<p>{text}</p>")},"rules":[]}}),
        );
        proficiency_outcomes(&source)
    }
    #[test]
    fn elapsed_skill_steps_have_an_explicit_zero_input_and_no_permanent_proof() {
        let clause = format!(
            "{STEP}2 minutes{STEPS}Other Training can't increase a skill's proficiency rank beyond master."
        );
        let rows = fixture(&clause);
        assert_eq!(rows.len(), 48);
        assert!(with_action(&clause, "passive").is_empty());
        assert!(fixture(&clause.replace("Other Training", "Another Feat")).is_empty());
        for row in rows {
            assert!(
                matches!(row.lifetime,GrantLifetime::Temporary{expires:Expiration::Minutes{minutes:2},ref prohibited,permission:None,..} if prohibited.is_empty())
            );
            assert!(!row.lifetime.supports_permanent_training());
            assert_eq!(row.increase_from(), Some(row.rank.preceding()));
            assert_eq!(
                crate::progression::timing::proficiency(Some(9), &row).trigger,
                OutcomeTrigger::Event
            );
            assert_ne!(row.rank, ProficiencyRank::Legendary);
        }
        for invalid in [
            clause.replace("master.", "expert."),
            clause.replace("2 minutes", "0 minutes"),
            format!("Unless you {clause}"),
            format!("{clause} Only if trained."),
        ] {
            assert!(fixture(&invalid).is_empty());
        }
    }
    #[test]
    fn permission_does_not_cancel_prohibition() {
        let text = format!("{PREPARE} {PAIRED}</p>\n<p>{EXPIRY}");
        let rows = fixture(&text);
        assert_eq!(rows.len(), 32);
        for row in rows {
            assert!(!row.lifetime.supports_permanent_training());
            assert!(
                matches!(row.lifetime,GrantLifetime::Temporary{permission:Some(ScopedPermission::PairedSkillFeat{minimum_rank,level_divisor:2}),prohibited,..} if minimum_rank==row.rank && prohibited==[ProhibitedUse::PermanentOption])
            );
        }
        assert!(fixture(&text.replace("half your level", "your level")).is_empty());
    }
}
