//! Narrow written rules which cannot be inferred from generic rank automation.
//! The owner, effect, and exact supporting span must agree.
use super::*;
use ProficiencyIssue::*;
use ProficiencyRank::*;
use atlas_domain::GrantOption;
use atlas_foundry_model::generated::{SourceFromSchemaAELikeSchemaMode as Mode, StringOrNumber};

const SKILL_MASTERY: &str = "Increase your proficiency rank in one of your skills from expert to master and in another of your skills from trained to expert.";
const ROSE_WARDEN: &str = "You become trained in Deception. If you're already trained in Deception, you become an expert in your choice of Deception or Stealth.";
const ENHANCEMENT: &str = "Increase your proficiency rank in your choice of either Arcana or Crafting to expert. If you were already an expert in the chosen skill, increase your rank to master instead.";
const HUNT: &str = "If you already have Hunt Prey, you become an expert in Survival.";

fn test(
    skill: &str,
    comparison: GrantComparison,
    rank: Option<ProficiencyRank>,
) -> OutcomeCondition {
    OutcomeCondition::PriorRank {
        subject: atlas_domain::ProficiencySubject::Skill { name: skill.into() },
        comparison,
        rank: rank.map_or(
            atlas_domain::ProficiencyState::Untrained,
            atlas_domain::ProficiencyState::Ranked,
        ),
    }
}

pub(super) fn token(family: GrantOption, value: &str) -> OutcomeCondition {
    OutcomeCondition::Grant(GrantExpression::Option {
        family,
        value: value.into(),
        producer: None,
        label_token: None,
    })
}

impl Context<'_> {
    pub(super) fn reviewed(
        &self,
        index: usize,
        rule: &ActiveEffectLikeRule,
        path: &str,
    ) -> Option<Result<Vec<ProficiencyOutcome>, ProficiencyIssue>> {
        if self.record.key().pack().as_str() != "feats-srd" {
            return None;
        }
        let field = format!("/system/rules/{index}");
        let id = self.record.key().id().as_str();
        if id == "Z30nSkai5UmZCyKu"
            && super::super::subjects::supported_rank_change(rule, Mode::Add)
        {
            // Retain an increment only if its own guard proves the exact
            // input. The Medicine option in the pinned data checks Arcana.
            let text = "You become trained in a skill of your choice";
            let binding = path.strip_prefix("system.skills.")?.strip_suffix(".rank")?;
            let mut rows =
                self.selected_skill(index, binding, rule.value.as_value()?, &field, None)?;
            if !matches!(rule.predicate, SourcePresence::Missing)
                || !self.description()?.contains(text)
                || rows.is_empty()
            {
                return Some(Err(MissingWitness));
            }
            rows.retain_mut(|row|{
                row.written=Some(text.into());
                row.selection=OutcomeSelection::Open;
                matches!(&row.subject, ProficiencySubject::Skill{name} if row.rank==Trained && row.eligibility==Some(test(name,GrantComparison::Exact,None)))
            });
            return Some(Ok(rows));
        }
        if !supported_upgrade(rule) {
            return None;
        }
        let [guard] = rule.predicate.as_value()?.as_slice() else {
            return None;
        };
        let JSONValue::Number(n) = rule.value.as_value()? else {
            return None;
        };
        let rank = numeric_rank(n.as_u64())?;
        let name = path.strip_prefix("system.skills.")?.strip_suffix(".rank")?;
        let mut row = ProficiencyOutcome::fixed(field, named_skill(name)?, rank);
        row.selection = OutcomeSelection::Automatic;
        let span = match (id, guard) {
            ("CF43oiymCFVVEkVS", Statement::String(s)) => {
                let (option, prior) = match (name, rank, s.as_str()) {
                    ("arcana", Expert, "enhancement:automaton-lore:arc-expert") => (0, Trained),
                    ("crafting", Expert, "enhancement:automaton-lore:cra-expert") => (1, Trained),
                    ("arcana", Master, "enhancement:automaton-lore:arc-master") => (2, Expert),
                    ("crafting", Master, "enhancement:automaton-lore:cra-master") => (3, Expert),
                    _ => return None,
                };
                row.option = Some(option);
                row.selection = OutcomeSelection::Named;
                row.activation = Some(token(GrantOption::Enhancement, "automaton-lore"));
                row.eligibility = Some(test(name, GrantComparison::Exact, Some(prior)));
                ENHANCEMENT
            }
            ("CowQy8gXP9POjuxq" | "tKaesXO5nlZ2sspx", Statement::GreaterThan(gt))
                if matches!(gt.gt.as_value(),Some((key,StringOrNumber::Number(n))) if key=="grants-hunt-prey"&&n.as_u64()==Some(1))
                    && name == "survival"
                    && rank == Expert =>
            {
                if id == "tKaesXO5nlZ2sspx" {
                    return Some(Err(Conflict));
                }
                row.activation = Some(token(GrantOption::Runtime, "grants-hunt-prey"));
                HUNT
            }
            ("IzNyByUBNH94MDOr", Statement::String(branch))
                if branch == "fey-influence:unicorn" && name == "medicine" && rank == Trained =>
            {
                let text =
                    "You become trained in Medicine, or an expert if you were already trained.";
                if !self
                    .description()?
                    .contains(&format!("<strong>Unicorn</strong> {text}"))
                {
                    return Some(Err(MissingWitness));
                }
                row.activation = Some(token(GrantOption::Runtime, branch));
                row.written = Some(text.into());
                let mut expert = row.clone();
                row.eligibility = Some(test("Medicine", GrantComparison::Exact, None));
                expert.rank = Expert;
                expert.eligibility =
                    Some(test("Medicine", GrantComparison::AtLeast, Some(Trained)));
                return Some(Ok(vec![row, expert]));
            }
            _ => return None,
        };
        if !self.description()?.contains(span) {
            return Some(Err(MissingWitness));
        }
        row.written = Some(span.into());
        Some(Ok(vec![row]))
    }

    pub(super) fn written(&self, evidence: &mut ProficiencyEvidence) {
        if self.record.key().pack().as_str() != "feats-srd" {
            return;
        }
        let id = self.record.key().id().as_str();
        let field = "/system/description/value";
        if id == "Z30nSkai5UmZCyKu" {
            for (i, rule) in self.rules.iter().enumerate() {
                let Some(RuleSource::ChoiceSet(prompt)) = rule else {
                    continue;
                };
                let Some(Choices::Array(entries)) = prompt.choices.as_value() else {
                    continue;
                };
                for (j, entry) in entries.iter().enumerate() {
                    if matches!(entry.value.as_value(),Some(Value::String(skill)) if skill=="medicine")
                        && self.eligibility(entry)
                            != Some(Some(test("Medicine", GrantComparison::Exact, None)))
                    {
                        evidence.diagnostics.push(ProficiencyDiagnostic {
                            field: format!("/system/rules/{i}/choices/{j}/predicate"),
                            reason: Conflict,
                        });
                    }
                }
            }
        }
        if id == "OqGNcUTqaZTp2YND" {
            const TEXT: &str = "If you're trained in both skills, you become trained in a different skill of your choice instead and can choose from either skill feat.";
            if self.description().is_some_and(|s|s.contains(TEXT)) && evidence.outcomes.iter().filter(|r|r.rank==Trained && matches!(&r.subject,ProficiencySubject::Skill{name} if name=="Deception"||name=="Diplomacy")).count()==2 {
                for (i,skill) in STANDARD_SKILLS.iter().enumerate() {
                    if matches!(*skill,"Deception"|"Diplomacy") {continue;}
                    let subject = ProficiencySubject::Skill { name: (*skill).into() };
                    let mut row = ProficiencyOutcome::fixed(field.into(), subject, Trained);
                    row.written=Some(TEXT.into());
                    row.availability=Some(OutcomeCondition::All(["Deception","Diplomacy"].map(|s|test(s,GrantComparison::AtLeast,Some(Trained))).to_vec()));
                    row.option=Some(i);
                    row.selection=OutcomeSelection::Open;
                    evidence.outcomes.push(row);
                }
            }
        }
        if id == "LlV0KHIebzdczgyD" {
            if !self.description().is_some_and(|s| s.contains(ROSE_WARDEN))
                || !self.rules.is_empty()
            {
                evidence.diagnostics.push(ProficiencyDiagnostic {
                    field: field.into(),
                    reason: MissingWitness,
                });
                return;
            }
            for (skill, rank, option) in [
                ("Deception", Trained, None),
                ("Deception", Expert, Some(0)),
                ("Stealth", Expert, Some(1)),
            ] {
                let mut row = ProficiencyOutcome::fixed(
                    field.into(),
                    ProficiencySubject::Skill { name: skill.into() },
                    rank,
                );
                row.written = Some(ROSE_WARDEN.into());
                row.option = option;
                if rank == Expert {
                    row.selection = OutcomeSelection::Named;
                    row.eligibility =
                        Some(test("Deception", GrantComparison::AtLeast, Some(Trained)));
                }
                evidence.outcomes.push(row);
            }
        }
        if id == "c9rhGmKft1BVT4JO" {
            let valid = self
                .description()
                .is_some_and(|s| s.contains(SKILL_MASTERY));
            evidence.outcomes.retain_mut(|row| {
                let ProficiencySubject::Skill { name } = &row.subject else {
                    return true;
                };
                let prior = match row.rank {
                    Expert => Trained,
                    Master => Expert,
                    _ => return true,
                };
                if !valid
                    || row.eligibility != Some(test(name, GrantComparison::AtLeast, Some(prior)))
                {
                    return false;
                }
                row.eligibility = Some(test(name, GrantComparison::Exact, Some(prior)));
                row.written = Some(SKILL_MASTERY.into());
                true
            });
            if !valid {
                evidence.diagnostics.push(ProficiencyDiagnostic {
                    field: field.into(),
                    reason: MissingWitness,
                });
            }
        }
    }
}
