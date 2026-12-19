//! Written proficiency effects with a bounded lifetime. Trigger, expiry and
//! restrictions have independent evidence. No character state is evaluated.
use super::*;
use atlas_domain::{Expiration, GrantLifetime, OutcomeTrigger, ProhibitedUse};

pub(super) fn daily(text: &str) -> GrantLifetime {
    let mut prohibited = vec![];
    if text.contains("you can't use it as a prerequisite for a skill increase or a permanent character option")
        || text.contains("you can't use them as a prerequisite for a skill increase or a permanent character option")
        || text.contains("you can't use it as a prerequisite for a permanent character option like a skill increase or a feat") {
        prohibited.extend([ProhibitedUse::SkillIncrease,ProhibitedUse::PermanentOption]);
    }
    GrantLifetime::daily(prohibited)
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
        let mut lifetime = daily(end.split("</p>").next().unwrap_or(end));
        if !sentence.starts_with("During your daily preparations, ")
            && let GrantLifetime::Temporary { trigger, .. } = &mut lifetime
        {
            *trigger = OutcomeTrigger::Unknown;
        }
        result = Some(lifetime);
    }
    result
}

/// RollOption establishes the prompt and its eligible ranks. Its lifetime is
/// supplied by the checked passage. Linked triggers still need parent evidence.
impl Context<'_> {
    pub(super) fn daily_choice(&self, option: &str, rows: &mut [ProficiencyOutcome]) -> Option<()> {
        let review = self.review()?;
        let reviewed::evidence::Rule::DailyChoice {
            option: expected,
            rank,
            expiry,
            prohibited,
            name,
            ..
        } = &review.rule
        else {
            return None;
        };
        let text = self.description()?;
        if expected != option || text.matches(&review.clause).count() != 1 {
            return None;
        }
        reviewed::sentence(text, &review.clause)?;
        for row in rows {
            if row.rank != *rank
                || !matches!(&row.eligibility,Some(OutcomeCondition::PriorRank{subject,comparison:GrantComparison::Exact,rank: prior}) if subject==&row.subject && *prior==rank.preceding())
            {
                return None;
            }
            row.lifetime = GrantLifetime::Temporary {
                trigger: OutcomeTrigger::DailyPreparations,
                expires: name
                    .as_ref()
                    .map_or(Expiration::NextDailyPreparations, |source| {
                        Expiration::WithSource {
                            source: source.clone(),
                        }
                    }),
                prohibited: prohibited.clone(),
                permission: None,
            };
            row.written = Some(expiry.clone());
        }
        Some(())
    }
}
