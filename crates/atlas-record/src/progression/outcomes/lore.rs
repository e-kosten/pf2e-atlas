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
            rank: atlas_domain::ProficiencyState::Ranked(Legendary),
        });
        clauses = remaining;
    }
    match guards.len() {
        0 => None,
        1 => guards.pop(),
        _ => Some(OutcomeCondition::Any(guards)),
    }
}

fn whole_skill(rule: &ActiveEffectLikeRule) -> Option<(&str, &atlas_foundry_model::SourceObject)> {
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
    Some((rank, object))
}

impl Context<'_> {
    pub(super) fn lore(
        &self,
        index: usize,
        rule: &ActiveEffectLikeRule,
    ) -> Option<Vec<ProficiencyOutcome>> {
        let (rank, _) = whole_skill(rule)?;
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
            if let Some(reviewed::evidence::Rule::ActionSkills {
                effect,
                lore,
                formula,
                ..
            }) = self.review().map(|review| &review.rule)
                && *effect == index
                && matches!(&row.subject, ProficiencySubject::Lore { name } if name == lore)
                && rank != formula.as_str()
            {
                // The baseline survives a changed legendary guard only when
                // the parsed formula still establishes Trained independently.
                legendary_guard(rank)?;
                rows.push(row);
            } else if rank == SCHEDULE {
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

fn open_lore(written: &str) -> ProficiencyOutcome {
    let mut row = ProficiencyOutcome::fixed(
        super::super::access::description().into(),
        ProficiencySubject::SkillGroup {
            group: atlas_domain::SkillGroup::AnyLore,
        },
        Trained,
    );
    row.selection = OutcomeSelection::Open;
    row.grant_key = Some("additional-lore:selection".into());
    row.written = Some(written.into());
    row
}

/// A corrected subject is valid only for the original slot and exact source clause.
pub(in crate::progression) fn correction(
    record: &SourceBackedRecord,
    original: &str,
    clause: &str,
) -> Option<&'static str> {
    let review = reviewed::CATALOG.as_ref().ok()?.get(record.key())?;
    let reviewed::evidence::Rule::NamedLore {
        name,
        replaces: Some(expected),
    } = &review.rule
    else {
        return None;
    };
    (original == expected && clause == review.clause).then_some(name)
}

// Ordinary training is not a grant of the Additional Lore feat. A qualifier,
// example or following restriction is not a fixed training award.
fn named_training(record: &SourceBackedRecord) -> Option<ProficiencyOutcome> {
    if !matches!(record.key().pack().as_str(), "feats-srd" | "heritages") {
        return None;
    }
    const PREFIX: &str = "You also become trained in ";
    let text = support::description(record)?;
    let (_, after) = text.split_once(PREFIX)?;
    if after.contains(PREFIX) {
        return None;
    }
    let (name, _) = after.split_once('.')?;
    let subject @ ProficiencySubject::Lore { .. } = super::super::parse::proficiency_subject(name)?
    else {
        return None;
    };
    let clause = format!("{PREFIX}{name}.");
    let tail = reviewed::sentence(text, &clause)?;
    if !ends_before_new_rule(tail) {
        return None;
    }
    let mut effect =
        ProficiencyOutcome::fixed(super::super::access::description().into(), subject, Trained);
    effect.written = Some(clause);
    Some(effect)
}

fn increases(base: ProficiencyOutcome) -> impl Iterator<Item = ProficiencyOutcome> {
    lore_stages(base).map(|mut stage| {
        if stage.rank != Trained {
            stage.change = atlas_domain::ProficiencyChange::IncreaseOne;
        }
        stage
    })
}

impl Context<'_> {
    pub(super) fn append_named_training(&self, evidence: &mut SourceDecisions) {
        if let Some(row) = named_training(self.record)
            && !evidence.effects.iter().any(|p| {
                p.subject == row.subject
                    && p.selection == OutcomeSelection::Fixed
                    && p.rank == Trained
                    && p.level.is_none()
                    && p.activation.is_none()
                    && p.eligibility.is_none()
                    && p.availability.is_none()
                    && p.lifetime.supports_permanent_training()
            })
        {
            evidence.effects.push(row);
        }
    }

    pub(super) fn written_lore(
        &self,
        support: &ProficiencySupport,
        evidence: &mut SourceDecisions,
    ) {
        use reviewed::evidence::Rule;
        if let Some(review) = self.review()
            && let Rule::LoreIncreases { title, repeat } = &review.rule
        {
            let text = self.description().unwrap_or_default();
            if SourceNodeView::from(self.record.source()).name().value() != Some(title)
                || !self.rules.is_empty()
                || reviewed::sentence(text, &review.clause)
                    .and_then(|tail| reviewed::sentence(tail, repeat))
                    .is_none()
            {
                missing(evidence);
                return;
            }
            let mut row = open_lore(&format!("{} {repeat}", review.clause));
            row.restrictions.push(repeat.clone());
            evidence.effects.extend(increases(row));
            return;
        }
        match award(self.record) {
            None => {}
            Some(Award::Missing) => missing(evidence),
            Some(Award::Open(span)) => {
                if support.verifies_grant(ADDITIONAL_LORE) {
                    evidence.effects.push(open_lore(&span));
                } else {
                    missing(evidence);
                }
            }
            Some(Award::Fixed {
                field,
                name,
                span,
                tail,
            }) => {
                if support.verifies_grant(ADDITIONAL_LORE) {
                    fixed(evidence, field, name, span);
                } else {
                    missing(evidence);
                }
                // The provider explicitly grants this independent training.
                extra_choice(evidence, span, tail, &[name]);
            }
            Some(Award::LinkedSchedule {
                field,
                name,
                span,
                tail,
            }) => {
                // Only the linked feat establishes the stages of the written
                // subject. Do not leave a second schedule under the old name.
                evidence.effects.retain(|p| p.field != field);
                if support.verifies_grant(ADDITIONAL_LORE) {
                    let mut row = ProficiencyOutcome::fixed(
                        field,
                        ProficiencySubject::Lore { name: name.into() },
                        Trained,
                    );
                    row.written = Some(span.into());
                    evidence.effects.extend(increases(row));
                }
                extra_choice(evidence, span, tail, &[name]);
            }
            Some(Award::Structured { names, span, tail })
                if names.iter().all(|n| {
                    evidence.effects.iter().any(|row| {
                        row.rank == Trained
                            && row.selection == OutcomeSelection::Fixed
                            && matches!(&row.subject,ProficiencySubject::Lore{name} if name==*n)
                    })
                }) =>
            {
                extra_choice(evidence, span, tail, &names)
            }
            Some(Award::Structured { .. }) => {}
        }
    }
}

enum Award<'a> {
    Missing,
    Open(String),
    Fixed {
        field: String,
        name: &'a str,
        span: &'a str,
        tail: &'a str,
    },
    LinkedSchedule {
        field: String,
        name: &'a str,
        span: &'a str,
        tail: &'a str,
    },
    Structured {
        names: Vec<&'a str>,
        span: &'a str,
        tail: &'a str,
    },
}

// Stay within the current paragraph. A second sentence may qualify
// the grant just as much as a trailing clause on the first sentence.
fn ends_before_new_rule(tail: &str) -> bool {
    let tail = tail.trim_start();
    tail.is_empty()
        || tail.starts_with("</p>")
        || [
            "You gain ",
            "You can use ",
            "You know ",
            "While wearing ",
            "When you choose ",
        ]
        .iter()
        .any(|prefix| tail.starts_with(prefix))
}

fn complete_award(span: &str, tail: &str) -> bool {
    if span.ends_with(';') {
        tail.trim_start()
            .starts_with("if you were already trained in ")
    } else {
        ends_before_new_rule(tail)
            || tail
                .trim_start()
                .starts_with("If you were already trained in ")
    }
}

fn open_award(text: &str) -> Option<String> {
    [
        format!("You also gain the @UUID[{ADDITIONAL_LORE}] general feat for a lore skill of your choice."),
        "You gain the Additional Lore skill feat in one lore of your choice.".into(),
    ]
    .into_iter()
    .find(|span| reviewed::sentence(text,span).is_some_and(ends_before_new_rule))
}

/// Discover shared dependencies from the same local evidence used in replay.
/// A whole-skill declaration establishes its own rank without a linked feat.
pub(super) fn linked_grant(record: &SourceBackedRecord) -> Option<&'static str> {
    match award(record)? {
        Award::Fixed { .. } | Award::LinkedSchedule { .. } | Award::Open(_) => {
            Some(ADDITIONAL_LORE)
        }
        Award::Structured { .. } | Award::Missing => None,
    }
}

fn award(record: &SourceBackedRecord) -> Option<Award<'_>> {
    if !matches!(record.key().pack().as_str(), "feats-srd" | "heritages") {
        return None;
    }
    let text = support::description(record)?;
    let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
        return None;
    };
    if let Some(review) = reviewed::CATALOG.as_ref().ok()?.get(record.key())
        && let reviewed::evidence::Rule::NamedLore {
            name,
            replaces: None,
        } = &review.rule
    {
        return Some(
            if let Some(tail) = reviewed::sentence(text, &review.clause)
                && complete_award(&review.clause, tail)
                && item.rules().value().is_none_or(|rules| rules.is_empty())
            {
                Award::Fixed {
                    field: super::super::access::description().into(),
                    name,
                    span: &review.clause,
                    tail,
                }
            } else {
                Award::Missing
            },
        );
    }
    if !text.contains("Additional Lore") {
        return None;
    }
    let rules = class_choices::rules(item)?;
    let mut grants = Vec::new();
    for (i, rule) in rules.iter().enumerate() {
        if let RuleSource::GrantItem(grant) = rule
            && grant.uuid.as_value().is_some_and(|s| s == ADDITIONAL_LORE)
        {
            if !class_choices::unaltered_grant(grant)
                || !matches!(grant.spinoff, SourcePresence::Missing)
                || grant.reevaluate_on_update.as_value() == Some(&true)
            {
                return None;
            }
            grants.push(i);
        }
    }
    let first = grants.first()?;
    if grants.len() == 1
        && let Some(span) = open_award(text)
    {
        return Some(Award::Open(span));
    }
    let (span, tail, names) = named_award(text)?;
    if grants.len() != names.len() {
        return Some(Award::Missing);
    }
    let declared = rules
        .iter()
        .enumerate()
        .filter_map(|(i, rule)| {
            let RuleSource::ActiveEffectLike(effect) = rule else {
                return None;
            };
            let path = effect.path.as_value()?.strip_prefix("system.skills.")?;
            let ProficiencySubject::Lore { name } = lore(path)? else {
                return None;
            };
            Some((i, name, effect))
        })
        .collect::<Vec<_>>();
    if let [name] = names.as_slice()
        && !declared.iter().any(|(_, subject, _)| subject == name)
    {
        // A scoped override binds just one schedule. For an unreviewed source,
        // only a single owner-labelled schedule can be tied to this award.
        let mut schedules = declared.iter().filter(|(_, original, rule)| {
            let Some((SCHEDULE, value)) = whole_skill(rule) else {
                return false;
            };
            let owner_label = matches!(member(value, "label"), Some(SourceValue::String(label)) if label == "{item|name}");
            matches!(rule.test_domains, SourcePresence::Missing)
                && rule.additional_fields.fields().is_empty()
                && (correction(record, original, span) == Some(*name)
                    || (declared.len() == 1 && owner_label))
        });
        if let Some((index, _, _)) = schedules.next()
            && schedules.next().is_none()
        {
            return Some(Award::LinkedSchedule {
                field: format!("/system/rules/{index}"),
                name,
                span,
                tail,
            });
        }
    }
    if !declared.is_empty() || names.len() > 1 {
        Some(Award::Structured { names, span, tail })
    } else {
        Some(Award::Fixed {
            field: format!("/system/rules/{first}/uuid"),
            name: names[0],
            span,
            tail,
        })
    }
}

fn missing(evidence: &mut SourceDecisions) {
    evidence.diagnostics.push(ProficiencyDiagnostic {
        field: super::super::access::description().into(),
        reason: ProficiencyIssue::MissingWitness,
    });
}

fn fixed(evidence: &mut SourceDecisions, field: String, name: &str, span: &str) {
    let mut row = ProficiencyOutcome::fixed(
        field,
        ProficiencySubject::Lore { name: name.into() },
        Trained,
    );
    row.written = Some(span.into());
    evidence.effects.push(row);
}

/// Accept a complete named award, never a qualified pool or an example.
/// A second grant may supply a second named subject only when each has
/// an independent whole-skill declaration.
fn named_award(text: &str) -> Option<(&str, &str, Vec<&str>)> {
    let link = format!("@UUID[{ADDITIONAL_LORE}]");
    let (before, after) = text.split_once(&link)?;
    if after.contains(&link) {
        return None;
    }
    let prefix = [
        "You gain the ",
        "You also gain the ",
        "In addition, you gain the ",
    ]
    .into_iter()
    .find(|p| before.ends_with(p))?;
    let start = before.len() - prefix.len();
    let rest = [" feat for ", " general feat for ", " skill feat for "]
        .into_iter()
        .find_map(|p| after.strip_prefix(p))?;
    let end = rest.find(['.', ';'])?;
    let span = &text[start..text.len() - rest.len() + end + 1];
    let tail = reviewed::sentence(text, span)?;
    if !complete_award(span, tail) {
        return None;
    }
    let subject = &rest[..end];
    let names = if let Some(pair) = subject.strip_prefix("both ") {
        let (a, b) = pair.split_once(" and ")?;
        if a == b {
            return None;
        }
        vec![a, b]
    } else {
        vec![subject]
    };
    names
        .iter()
        .all(|s| {
            matches!(
                super::super::parse::proficiency_subject(s),
                Some(ProficiencySubject::Lore { .. })
            )
        })
        .then_some((span, tail, names))
}

fn extra_choice(evidence: &mut SourceDecisions, span: &str, tail: &str, names: &[&str]) {
    let prior = match names {
        [name] => *name,
        [_, _] => "one or both of those Lore skills",
        _ => return,
    };
    let start = if span.ends_with(';') { "if" } else { "If" };
    let tail = tail.trim_start();
    let condition = format!("{start} you were already trained in {prior}, you ");
    let Some(rest) = tail.strip_prefix(&condition) else {
        if tail.starts_with(&format!("{start} you were already trained")) {
            missing(evidence);
        }
        return;
    };
    let rest = rest.strip_prefix("also ").unwrap_or(rest);
    let Some(after) = rest.strip_prefix("become trained in a Lore skill of your choice.") else {
        missing(evidence);
        return;
    };
    if !ends_before_new_rule(after) {
        missing(evidence);
        return;
    }
    let conditional = &tail[..tail.len() - after.len()];
    let mut other = open_lore(&format!("{span} {conditional}"));
    let mut guards = names
        .iter()
        .map(|&name| OutcomeCondition::PriorRank {
            subject: ProficiencySubject::Lore { name: name.into() },
            comparison: GrantComparison::AtLeast,
            rank: atlas_domain::ProficiencyState::Ranked(Trained),
        })
        .collect::<Vec<_>>();
    other.eligibility = if guards.len() == 1 {
        guards.pop()
    } else {
        Some(OutcomeCondition::Any(guards))
    };
    other.grant_key = Some("additional-lore:extra".into());
    evidence.effects.push(other);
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

#[cfg(test)]
mod audit;
