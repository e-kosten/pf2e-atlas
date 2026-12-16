//! A whole-skill declaration can define a specific Lore progression. Its label
//! and subject can differ from the provider's name (Elven Lore grants Elf Lore).
use super::*;
use ProficiencyRank::*;
use atlas_foundry_model::generated::SourceFromSchemaAELikeSchemaMode as Mode;

fn lore(slug: &str) -> Option<ProficiencySubject> {
    let qualifier = slug.strip_suffix("-lore")?;
    let words = qualifier
        .split('-')
        .map(|s| {
            if !s.bytes().all(|b| b.is_ascii_lowercase()) {
                return None;
            }
            let mut chars = s.chars();
            Some(format!(
                "{}{}",
                chars.next()?.to_ascii_uppercase(),
                chars.as_str()
            ))
        })
        .collect::<Option<Vec<_>>>()?;
    let subject = super::super::parse::proficiency_subject(&format!("{} Lore", words.join(" ")))?;
    matches!(subject, ProficiencySubject::Lore { .. }).then_some(subject)
}

const SCHEDULE: &str = "match(when(gte(@actor.level, 15), 4), when(gte(@actor.level, 7), 3),when(gte(@actor.level, 3), 2),1)";

fn legendary_guard(formula: &str) -> Option<OutcomeCondition> {
    // The only admitted clauses set Expert when another named skill reaches Legendary.
    let mut clauses = formula.strip_prefix("match(")?.strip_suffix("1)")?;
    let mut guards = vec![];
    while !clauses.is_empty() {
        let (skill, remaining) = clauses
            .strip_prefix("when(gte(@actor.system.skills.")?
            .split_once(".rank, 4), 2),")?;
        let ProficiencySubject::Skill { name } = named_skill(skill)? else {
            return None;
        };
        guards.push(OutcomeCondition::PriorRank {
            subject: atlas_domain::ProficiencySubject::Skill { name },
            comparison: GrantComparison::AtLeast,
            rank: Some(Legendary),
        });
        clauses = remaining;
    }
    match guards.len() {
        0 => None,
        1 => guards.pop(),
        _ => Some(OutcomeCondition::Any(guards)),
    }
}

impl Context<'_> {
    pub(super) fn lore(
        &self,
        index: usize,
        rule: &ActiveEffectLikeRule,
    ) -> Option<Vec<ProficiencyOutcome>> {
        if !super::super::subjects::supported_rank_change(rule, Mode::Override)
            || !matches!(rule.predicate, SourcePresence::Missing)
        {
            return None;
        }
        let JSONValue::Object(SourceValue::Object(object)) = rule.value.as_value()? else {
            return None;
        };
        let SourceValue::String(rank) = member(object, "rank")? else {
            return None;
        };
        let path = rule.path.as_value()?.strip_prefix("system.skills.")?;
        let field = format!("/system/rules/{index}");
        let mut base = vec![];
        if let Some(subject) = lore(path) {
            base.push(ProficiencyOutcome::fixed(field, subject, Trained));
        } else {
            let flag = path
                .strip_prefix("{item|flags.system.rulesSelections.")?
                .strip_suffix(".lore}")?;
            let (producer, prompt) = self.prompt(index, flag)?;
            let Choices::Array(entries) = prompt.choices.as_value()? else {
                return None;
            };
            for (i, entry) in entries.iter().enumerate() {
                let Value::Object(SourceValue::Object(values)) = entry.value.as_value()? else {
                    return None;
                };
                let SourceValue::String(slug) = member(values, "lore")? else {
                    return None;
                };
                let mut row = ProficiencyOutcome::fixed(field.clone(), lore(slug)?, Trained);
                self.bind(&mut row, producer, i, prompt, entry)?;
                base.push(row);
            }
        }
        let mut rows = Vec::new();
        for row in base {
            if rank == SCHEDULE {
                rows.extend(lore_stages(row));
            } else {
                rows.push(row.clone());
                rows.push(ProficiencyOutcome {
                    rank: Expert,
                    selection: if row.producer.is_none() {
                        OutcomeSelection::Automatic
                    } else {
                        row.selection
                    },
                    activation: Some(legendary_guard(rank)?),
                    ..row
                });
            }
        }
        Some(rows)
    }
}

const ADDITIONAL_LORE: &str = "Compendium.pf2e.feats-srd.Item.Additional Lore";
const CHOOSE: &str = "Choose a Lore skill subcategory. You become trained in it.";
const INCREASES: &str = "At 3rd, 7th, and 15th levels, you gain an additional skill increase you can apply only to the chosen Lore subcategory.";
const REPEAT: &str = "Each time you must select a new subcategory of Lore and you gain the additional skill increases to that subcategory for the listed levels.";

fn open_lore(written: &str) -> ProficiencyOutcome {
    let mut row = ProficiencyOutcome::fixed(
        super::super::access::description().into(),
        ProficiencySubject::SkillGroup {
            group: atlas_domain::SkillGroup::AnyLore,
        },
        Trained,
    );
    row.selection = OutcomeSelection::Open;
    row.written = Some(written.into());
    row
}

impl Context<'_> {
    pub(super) fn written_lore(&self, evidence: &mut ProficiencyEvidence) {
        let key = self.record.key();
        let id = key.id().as_str();
        let pack = key.pack().as_str();
        if !matches!(pack, "feats-srd" | "heritages") {
            return;
        }
        if pack == "feats-srd" && id == "BocFD2KV0qgUC76x" {
            let text = self.description().unwrap_or_default();
            let span = format!("{CHOOSE} {INCREASES}");
            if !text.contains(&span) || !text.contains(REPEAT) || !self.rules.is_empty() {
                evidence.diagnostics.push(ProficiencyDiagnostic {
                    field: super::super::access::description().into(),
                    reason: ProficiencyIssue::MissingWitness,
                });
                return;
            }
            // These are possible floors on the same chosen subcategory. None
            // of the increases grants an additional, independently chosen Lore.
            let row = open_lore(&format!("{span} {REPEAT}"));
            evidence.outcomes.extend(lore_stages(row).map(|mut stage| {
                stage.increase_from = match stage.rank {
                    Trained => None,
                    Expert => Some(Trained),
                    Master => Some(Expert),
                    Legendary => Some(Master),
                };
                stage
            }));
            return;
        }

        let Some((name, fallback)) = reviewed_subject(pack, id) else {
            return;
        };
        let Some(text) = self.description() else {
            return;
        };
        let Some(grant) = self.additional_lore_grant() else {
            return;
        };
        let Some(span) = named_lore_sentence(text, name, fallback) else {
            evidence.diagnostics.push(ProficiencyDiagnostic {
                field: super::super::access::description().into(),
                reason: ProficiencyIssue::MissingWitness,
            });
            return;
        };
        if let Some(name) = name {
            let subject = ProficiencySubject::Lore { name: name.into() };
            let mut row = ProficiencyOutcome::fixed(
                format!("/system/rules/{grant}/uuid"),
                subject.clone(),
                Trained,
            );
            row.written = Some(span.clone());
            evidence.outcomes.push(row);
            if fallback {
                let mut other = open_lore(&span);
                other.eligibility = Some(OutcomeCondition::PriorRank {
                    subject,
                    comparison: GrantComparison::AtLeast,
                    rank: Some(Trained),
                });
                evidence.outcomes.push(other);
            }
        } else {
            evidence.outcomes.push(open_lore(&span));
        }
    }

    /// Verify an ordinary Additional Lore grant separately from the words
    /// that specify its subject. The linked feat owns the later increases.
    fn additional_lore_grant(&self) -> Option<usize> {
        let rules = class_choices::rules(self.item)?;
        let mut grants = rules.iter().enumerate().filter_map(|(i, rule)| {
            let RuleSource::GrantItem(grant) = rule else {
                return None;
            };
            (grant.uuid.as_value()? == ADDITIONAL_LORE).then_some((i, grant))
        });
        let (index, grant) = grants.next()?;
        (grants.next().is_none()
            && class_choices::unaltered_grant(grant)
            && matches!(grant.spinoff, SourcePresence::Missing)
            && grant.reevaluate_on_update.as_value() != Some(&true))
        .then_some(index)
    }
}

fn lore_stages(base: ProficiencyOutcome) -> impl Iterator<Item = ProficiencyOutcome> {
    [
        (None, Trained),
        (Some(3), Expert),
        (Some(7), Master),
        (Some(15), Legendary),
    ]
    .into_iter()
    .map(move |(level, rank)| ProficiencyOutcome {
        level,
        rank,
        ..base.clone()
    })
}

/// Restrict the reviewed cases to an explicit named subcategory or an
/// unrestricted choice. Examples, culture, settlement and lineage stay out.
fn reviewed_subject(pack: &str, id: &str) -> Option<(Option<&'static str>, bool)> {
    if pack == "heritages" {
        return matches!(id, "NUUWs7jFwsIPmx3p" | "B3eATjjSusACHqBR").then_some((None, false));
    }
    let subject = match id {
        "pI97a5xSg4LbBY1g" => ("Dueling Lore", true),
        "PWKHlkSx7baAcPw4" => ("Warfare Lore", true),
        "qhs0mWbaLKsdckZX" => ("Hell Lore", true),
        "RcIJECtYnV9Vi8CK" => ("Bugbear Lore", false),
        "izuErgHfh90KctAL" => ("Netherworld Lore", false),
        "13zaW8ZHRWnRe2pj" => ("Hobgoblin Lore", false),
        "HOXxEa7sAeAxpKHb" => ("Strix Lore", false),
        "LeQLGSemx7x0sL7s" => ("Yaksha Lore", false),
        "FL3H9LtPQmuOKMvT" => ("Yaoguai Lore", false),
        "uhfn5IuLPekAYCDf" => ("Dragon Lore", false),
        "2shqQYK6l3RUEqiQ" => ("Politics Lore", false),
        "2z583cNP2e585eJC" | "w9HxCfZLsFcwXJRS" | "OlGO7dCLaghUXlQb" => ("Warfare Lore", false),
        "zNxbsYgQgPVxdTLV" | "q8xL4l04rFcc126W" => ("Espionage Lore", false),
        "UChWjUmCHLTny5QA" => ("Devil Lore", false),
        "pwiUuuUtifbAkaHl" => ("Demon Lore", false),
        _ => return None,
    };
    Some((Some(subject.0), subject.1))
}

fn named_lore_sentence(text: &str, name: Option<&str>, fallback: bool) -> Option<String> {
    let link = format!("@UUID[{ADDITIONAL_LORE}]");
    let Some(name) = name else {
        return [
            format!("You also gain the {link} general feat for a lore skill of your choice."),
            "You gain the Additional Lore skill feat in one lore of your choice.".into(),
        ]
        .into_iter()
        .find(|span| text.contains(span));
    };
    let suffix = if fallback {
        format!(
            "; if you were already trained in {name}, you also become trained in a Lore skill of your choice."
        )
    } else {
        ".".into()
    };
    for prefix in ["You gain", "You also gain", "In addition, you gain"] {
        for kind in ["", "general ", "skill "] {
            let span = format!("{prefix} the {link} {kind}feat for {name}{suffix}");
            if text.contains(&span) {
                return Some(span);
            }
        }
    }
    None
}
