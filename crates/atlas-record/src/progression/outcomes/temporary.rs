//! Written proficiency effects with a bounded lifetime. Trigger, expiry and
//! restrictions have independent evidence. No character state is evaluated.
use super::*;
use atlas_domain::{Expiration, GrantLifetime, OutcomeTrigger, ProhibitedUse};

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
