//! Written proficiency effects with a bounded lifetime. Trigger, expiry and
//! restrictions have independent evidence. No character state is evaluated.
use super::*;
use atlas_domain::GuardTest;
use atlas_domain::{Expiration, GrantLifetime, OutcomeTrigger};

/// A rank rule can look unconditional even when the text limits the
/// corresponding skill. Check the same subject for discovery and co-awards.
pub(in crate::progression) fn limited(
    record: &SourceBackedRecord,
    skill: &str,
    selected: bool,
) -> bool {
    let Some(text) = super::support::description(record) else {
        return false;
    };
    if !text.contains("This proficiency lasts ") {
        return false;
    }
    let target = if selected {
        "one skill of your choice"
    } else {
        let Some(name) = STANDARD_SKILLS
            .iter()
            .find(|s| s.eq_ignore_ascii_case(skill))
        else {
            return false;
        };
        *name
    };
    text.match_indices("This proficiency lasts ")
        .any(|(offset, _)| {
            let Some(sentence) = text[..offset]
                .trim()
                .strip_suffix('.')
                .and_then(|s| s.rsplit('>').next()?.rsplit(". ").next())
                .map(str::trim)
            else {
                return false;
            };
            // A linked co-award belongs to this same sentence. UUID components
            // contain periods, so only a sentence boundary separates grants.
            let sentence = sentence
                .split_once(" and gain the @UUID[")
                .map_or(sentence, |(training, _)| training);
            sentence.ends_with(&format!("trained in {target}"))
                || sentence.ends_with(&format!("proficiency rank in {target}"))
        })
}

/// The source field identifies the consumer, not the effect it supplies.
/// Compare every other fact, including the producer and activation.
pub(super) fn same_effect(witness: &PendingRank, mut other: PendingRank) -> bool {
    other.effect.field.clone_from(&witness.effect.field);
    *witness == other
}

/// RollOption establishes the prompt and its eligible ranks. Its lifetime is
/// supplied by the checked passage. Linked triggers still need parent evidence.
impl Context<'_> {
    pub(super) fn daily_consumer(&self, path: &str) -> bool {
        let Some(flag) = reviewed::skill_flag(path) else {
            return false;
        };
        matches!(self.review().map(|r| &r.rule), Some(reviewed::evidence::Rule::DailyChoice { option, .. }) if crate::source_record::foundry_slug(flag) == *option)
    }

    /// The reviewed daily option names a single pick and a single rank change.
    /// Keep the first consumer as the witness only if every claim agrees.
    pub(super) fn daily_effect(
        &self,
        consumers: Vec<(usize, &ActiveEffectLikeRule, &str)>,
        diagnostics: &mut Vec<ProficiencyDiagnostic>,
    ) -> Option<PendingRank> {
        let mut first: Option<PendingRank> = None;
        for (index, rule, path) in consumers {
            let result = self.rows(index, rule, path, diagnostics);
            let mut reject = |reason| {
                diagnostics.push(ProficiencyDiagnostic {
                    field: format!("/system/rules/{index}"),
                    reason,
                });
                None
            };
            let rows = match result {
                Ok(rows) => rows,
                Err(reason) => return reject(reason),
            };
            let Ok([row]) = <[_; 1]>::try_from(rows) else {
                return reject(ProficiencyIssue::Conflict);
            };
            if !matches!(row.effect.lifetime, GrantLifetime::Temporary { .. }) {
                return reject(ProficiencyIssue::Conflict);
            }
            if let Some(witness) = &first {
                if !same_effect(witness, row) {
                    return reject(ProficiencyIssue::Conflict);
                }
            } else {
                first = Some(row);
            }
        }
        first
    }

    pub(super) fn daily_choice(&self, option: &str, rows: &mut [PendingRank]) -> Option<()> {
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
            if row.effect.rank != *rank
                || !matches!(&row.effect.eligibility,Some(ActivationCondition::Test(GuardTest::PriorRank{subject,comparison:GrantComparison::Exact,rank: prior})) if subject==&row.effect.subject && *prior==rank.preceding())
            {
                return None;
            }
            row.effect.lifetime = GrantLifetime::Temporary {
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
            row.effect.written = Some(expiry.clone());
        }
        Some(())
    }
}
