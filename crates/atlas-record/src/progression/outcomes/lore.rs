//! A whole-skill declaration can define a specific Lore progression. Its label
//! and subject can differ from the provider's name (Elven Lore grants Elf Lore).
use super::clauses::independent_tail;
use super::*;
use ProficiencyRank::*;
use atlas_domain::GuardTest;
use atlas_foundry_model::generated::SourceFromSchemaAELikeSchemaMode as Mode;
use reviewed::evidence::{
    Rule,
    lore::{Binding, Extra, Inheritance, Source},
};

pub(super) fn lore(slug: &str) -> Option<ProficiencySubject> {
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

fn legendary_guard(formula: &str) -> Option<ActivationCondition> {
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
        guards.push(ActivationCondition::Test(GuardTest::PriorRank {
            subject: atlas_domain::ProficiencySubject::Skill { name },
            comparison: GrantComparison::AtLeast,
            rank: atlas_domain::ProficiencyState::Ranked(Legendary),
        }));
        clauses = remaining;
    }
    match guards.len() {
        0 => None,
        1 => guards.pop(),
        _ => Some(ActivationCondition::Any(guards)),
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
    /// Resolve the raw source field and option identifiers before comparing
    /// the written subject or applying a correction.
    fn slots(&self, index: usize, rule: &ActiveEffectLikeRule) -> Option<Vec<PendingRank>> {
        let path = rule.path.as_value()?.strip_prefix("system.skills.")?;
        let field = format!("/system/rules/{index}");
        if let Some(subject) = lore(path) {
            return Some(vec![PendingRank::fixed(field, subject, Trained)]);
        }
        let flag = path
            .strip_prefix("{item|flags.system.rulesSelections.")?
            .strip_suffix(".lore}")?;
        let (producer, prompt) = self.prompt(index, flag)?;
        let Choices::Array(entries) = prompt.choices.as_value()? else {
            return None;
        };
        entries
            .iter()
            .enumerate()
            .map(|(i, entry)| {
                let Value::Object(SourceValue::Object(values)) = entry.value.as_value()? else {
                    return None;
                };
                let SourceValue::String(slug) = member(values, "lore")? else {
                    return None;
                };
                let mut row = PendingRank::fixed(field.clone(), lore(slug)?, Trained);
                self.bind(&mut row, producer, i, prompt, entry)?;
                Some(row)
            })
            .collect()
    }
    pub(super) fn lore(
        &self,
        index: usize,
        rule: &ActiveEffectLikeRule,
    ) -> Option<Vec<PendingRank>> {
        let (rank, _) = whole_skill(rule)?;
        let base = self.slots(index, rule)?;
        let mut rows = Vec::new();
        for row in base {
            if let Some(reviewed::evidence::Rule::ActionSkills { lore, formula, .. }) =
                self.review().map(|review| &review.rule)
                && row.effect.producer.is_none()
                && matches!(&row.effect.subject, ProficiencySubject::Lore { name } if name == lore)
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
                let mut upgrade = row;
                upgrade.effect.rank = Expert;
                if upgrade.effect.producer.is_none() {
                    upgrade.effect.selection = OutcomeSelection::Automatic;
                }
                upgrade.activation = Some(legendary_guard(rank)?);
                rows.push(upgrade);
            }
        }
        Some(rows)
    }
}

const ADDITIONAL_LORE: &str = "Compendium.pf2e.feats-srd.Item.Additional Lore";

fn open_lore(written: &str) -> PendingRank {
    let mut row = PendingRank::fixed(
        super::super::access::description().into(),
        ProficiencySubject::SkillGroup {
            group: atlas_domain::SkillGroup::AnyLore,
        },
        Trained,
    );
    row.effect.selection = OutcomeSelection::Open;

    row.effect.written = Some(written.into());
    row
}

/// A corrected subject is valid only for the original slot and exact source clause.
pub(in crate::progression) fn correction(
    record: &SourceBackedRecord,
    original: &str,
    clause: &str,
) -> Option<&'static str> {
    let review = reviewed::review_for(record)?;
    let reviewed::evidence::Rule::NamedLore {
        name,
        replaces: expected,
    } = &review.rule
    else {
        return None;
    };
    (original == expected && clause == review.clause).then_some(name)
}

fn increases(base: PendingRank) -> impl Iterator<Item = PendingRank> {
    lore_stages(base).map(|mut stage| {
        if stage.effect.rank != Trained {
            stage.effect.change = atlas_domain::ProficiencyChange::IncreaseOne;
        }
        stage
    })
}

pub(in crate::progression) fn binding(record: &SourceBackedRecord) -> Option<&'static Binding> {
    reviewed::CATALOG
        .as_ref()
        .ok()?
        .get(record.key())?
        .lore
        .as_ref()
}

pub(super) fn inheritance(record: &SourceBackedRecord) -> Option<&'static Inheritance> {
    binding(record)?.inherit.as_ref()
}

/// The target's own grant and every provider use this same evidence and
/// schedule. Extra automation could change the award and requires review.
pub(super) fn schedule_base(record: &SourceBackedRecord) -> Option<PendingRank> {
    let review = reviewed::review_for(record)?;
    let Rule::LoreIncreases { title, repeat } = &review.rule else {
        return None;
    };
    let node = SourceNodeView::from(record.source());
    let SourceNodeView::Item(ItemSourceView::FeatSource(feat)) = node else {
        return None;
    };
    let system = feat.system.as_value()?;
    if node.name().value() != Some(title)
        || !system.rules.as_value().is_some_and(Vec::is_empty)
        || !matches!(system.subfeatures, SourcePresence::Missing)
        || !target_text(support::description(record)?, &review.clause, repeat)
    {
        return None;
    }
    let mut row = open_lore(&format!("{} {repeat}", review.clause));
    row.effect.restrictions.push(repeat.clone());
    Some(row)
}

fn missing(evidence: &mut SourceDecisions) {
    evidence.diagnostics.push(ProficiencyDiagnostic {
        field: super::super::access::description().into(),
        reason: ProficiencyIssue::MissingWitness,
    });
}

impl Context<'_> {
    /// Reserve the raw mirror even if verification later fails. An undeclared
    /// mention can disqualify an overlapping schedule, never establish it.
    pub(super) fn lore_mirror(&self, path: &str, rule: &ActiveEffectLikeRule) -> bool {
        let Some(slot) = path.strip_prefix("system.skills.") else {
            return false;
        };
        if slot.ends_with(".rank") {
            return false;
        }
        let claim = inheritance(self.record);
        let direct = || {
            self.rules.slots.iter().flatten().any(|r| {
            matches!(r, RuleSource::GrantItem(g) if g.uuid.as_value().is_some_and(|s| s.as_str()==ADDITIONAL_LORE))
        })
        };
        let text = self.description().unwrap_or_default();
        if slot.ends_with(".lore}") {
            return claim.is_some_and(|b| b.either) || text.contains("Additional Lore") || direct();
        }
        let Some(ProficiencySubject::Lore { name }) = lore(slot) else {
            return false;
        };
        if let Some(b) = claim {
            if b.topics.contains(&name) || correction(self.record, &name, &b.clause).is_some() {
                return true;
            }
            if b.via != Source::Schedule || b.either {
                return false;
            }
        } else {
            if text
                .split("</p>")
                .any(|paragraph| paragraph.contains("Additional Lore") && paragraph.contains(&name))
            {
                return true;
            }
            if !text.contains("Additional Lore") {
                // A direct grant and a matching schedule may be duplicate
                // automation even when the written award has disappeared.
                return matches!(whole_skill(rule), Some((SCHEDULE, _))) && direct();
            }
        }
        // A sole owner-labelled schedule can be automation under the
        // wrong name. Unrelated named schedules remain independent.
        let Some((SCHEDULE, data)) = whole_skill(rule) else {
            return false;
        };
        matches!(member(data, "label"), Some(SourceValue::String(v)) if v=="{item|name}")
            && self.rules.slots.iter().flatten().filter(|r| {
                matches!(r, RuleSource::ActiveEffectLike(a) if matches!(whole_skill(a), Some((SCHEDULE, _))))
            }).count() == 1
    }

    pub(super) fn written_lore(
        &self,
        support: &ProficiencySupport,
        links: &[ProficiencyLink],
        evidence: &mut SourceDecisions,
        mirrors: &[usize],
        creation: &CreationInput,
    ) {
        if matches!(
            self.review().map(|r| &r.rule),
            Some(Rule::LoreIncreases { .. })
        ) {
            if let Some(row) = schedule_base(self.record) {
                evidence.grants.declare(
                    "additional-lore:selection".into(),
                    Picks::One,
                    increases(row),
                );
            } else {
                missing(evidence)
            }
            return;
        }
        let Some(b) = inheritance(self.record) else {
            if !mirrors.is_empty() {
                missing(evidence);
            }
            return;
        };
        let Some((tail, fields)) = self.lore_inputs(b) else {
            missing(evidence);
            return;
        };
        let Some(rows) = self.lore_topics(b, mirrors, &fields, creation) else {
            missing(evidence);
            return;
        };
        let source = support.additional_lore.filter(|source| {
            let confirms =
                |field: &str| ProficiencyLink::confirms(links, field, ADDITIONAL_LORE, source);
            if b.clause.contains(ADDITIONAL_LORE) {
                confirms(super::super::access::description())
            } else {
                fields.iter().all(|f| confirms(f))
            }
        });
        if let Some(source) = source {
            if b.topics.is_empty() || b.either {
                let key = match rows[0].effect.producer {
                    Some(i) => format!("/system/rules/{i}:choice"),
                    None => "additional-lore:selection".into(),
                };
                evidence.grants.inherited(
                    key,
                    Picks::One,
                    source,
                    rows.into_iter().flat_map(increases).collect(),
                );
            } else {
                for row in rows {
                    evidence.grants.inherited(
                        grants::fixed_key(&row.effect),
                        Picks::Fixed,
                        source,
                        increases(row).collect(),
                    );
                }
            }
        } else {
            missing(evidence)
        }
        // The conditional choice is printed on this provider. Neither a
        // changed extra nor a missing target withdraws its independent sibling.
        if let Some(extra) = &b.extra {
            let clause = format!("{}, {} {}.", extra.when, extra.recipient, extra.object);
            if tail.strip_prefix(&clause).is_some_and(independent_tail) {
                extra_choice(evidence, b, &clause);
            } else {
                missing(evidence);
            }
        }
    }

    fn lore_inputs<'a>(&'a self, b: &Inheritance) -> Option<(&'a str, Vec<String>)> {
        let text = self.description()?;
        let tail = reviewed::sentence(text, &b.clause)?.trim_start();
        // A second, conditional choice may change independently. A limit
        // attached to the primary award must instead withdraw that award.
        let separate = b
            .extra
            .as_ref()
            .is_some_and(|extra| extra.separate(tail, &b.topics));
        if text.matches(&b.clause).count() != 1
            || tail.split("</p>").next()?.contains("Additional Lore")
            || if b.extra.is_some() && !tail.split("</p>").next()?.trim().is_empty() {
                !separate
            } else {
                !independent_tail(tail)
            }
        {
            return None;
        }
        let mut fields = Vec::new();
        let mut guarded = false;
        for (i, (raw, decoded)) in self
            .item
            .rules()
            .value()
            .into_iter()
            .flatten()
            .zip(&self.rules.slots)
            .enumerate()
        {
            if raw.key.as_value().is_none_or(|k| k != "GrantItem") {
                continue;
            }
            let RuleSource::GrantItem(grant) = decoded.as_ref()? else {
                return None;
            };
            if grant.uuid.as_value()?.as_str() != ADDITIONAL_LORE {
                continue;
            }
            if !matches!(grant.spinoff, SourcePresence::Missing)
                || grant.reevaluate_on_update.as_value() == Some(&true)
            {
                return None;
            }
            if class_choices::unaltered_grant(grant) {
                fields.push(format!("/system/rules/{i}/uuid"));
            } else {
                let mut plain = grant.clone();
                if !plain.predicate.as_value().is_some_and(|p| !p.is_empty()) {
                    return None;
                }
                plain.predicate = SourcePresence::Missing;
                if !class_choices::unaltered_grant(&plain) {
                    return None;
                }
                guarded = true;
            }
        }
        let count = if b.either { 1 } else { b.topics.len().max(1) };
        if fields.len() != count && (guarded || !fields.is_empty() || b.via == Source::Grant) {
            return None;
        }
        crate::source_record::collect_feature_grants(self.item, &mut |field, uuid| {
            if uuid.value().is_some_and(|id| id == ADDITIONAL_LORE) {
                fields.push(field.into());
            }
        });
        Some((tail, fields))
    }

    fn lore_topics(
        &self,
        b: &Inheritance,
        mirrors: &[usize],
        fields: &[String],
        creation: &CreationInput,
    ) -> Option<Vec<PendingRank>> {
        let expects_mirrors = b.via == Source::Schedule;
        if expects_mirrors == mirrors.is_empty() {
            return None;
        }
        if b.topics.is_empty() {
            return Some(vec![open_lore(&b.clause)]);
        }
        let mut slots = Vec::new();
        for &i in mirrors {
            let RuleSource::ActiveEffectLike(rule) = self.rules.slots.get(i)?.as_ref()? else {
                return None;
            };
            if whole_skill(rule)?.0 != SCHEDULE || !super::super::subjects::supported_fields(rule) {
                return None;
            }
            slots.extend(self.slots(i, rule)?);
        }
        // A missing redundant fixed slot may still be proved by its own
        // unchanged GrantItem. A choice needs the actual source options.
        let mut rows = Vec::new();
        for (i, topic) in b.topics.iter().enumerate() {
            let subject = ProficiencySubject::Lore {
                name: topic.clone(),
            };
            let position = slots.iter().position(|row| {
                row.effect.subject == subject
                    || matches!(&row.effect.subject, ProficiencySubject::Lore {name}
                    if correction(self.record,name,&b.clause)==Some(topic))
            });
            let mut row = if let Some(pos) = position {
                slots.remove(pos)
            } else {
                let field = match b.via {
                    Source::Background => creation.background_field(topic)?,
                    Source::Written => super::super::access::description().into(),
                    Source::Grant | Source::Schedule => fields.get(i)?.clone(),
                };
                PendingRank::fixed(field, subject.clone(), Trained)
            };
            if b.either {
                if mirrors.len() != 1
                    || row.effect.producer.is_none()
                    || row.effect.selection != OutcomeSelection::Named
                {
                    return None;
                }
            } else if row.effect.selection != OutcomeSelection::Fixed {
                return None;
            }
            row.effect.subject = subject;
            row.effect.written = Some(b.clause.clone());
            rows.push(row);
        }
        if b.either {
            rows.sort_by_key(|r| r.effect.option);
        }
        slots.is_empty().then_some(rows)
    }
}

impl CreationInput<'_> {
    fn background_field(&self, name: &str) -> Option<String> {
        let slots = self.lore.value()?;
        let mut indices = slots.iter().enumerate().filter(|(_, s)| *s == name);
        let (index, _) = indices.next()?;
        indices
            .next()
            .is_none()
            .then(|| format!("/system/trainedSkills/lore/{index}"))
    }
}

impl Extra {
    /// A changed recipient, topic or duration may still leave the first award
    /// intact. Require the complete reviewed object in its own clause. This
    /// check never authorizes the changed extra itself.
    fn separate(&self, tail: &str, topics: &[String]) -> bool {
        let paragraph = tail.split("</p>").next().unwrap_or_default().trim();
        let Some((sentence, after)) = clauses::sentence(paragraph) else {
            return false;
        };
        let Some((when, body)) = sentence.split_once(", ") else {
            return false;
        };
        let Some((recipient, limit)) = body.split_once(&self.object) else {
            return false;
        };
        let Some(recipient) = recipient.strip_suffix(' ') else {
            return false;
        };
        let same_condition = when == self.when;
        let same_recipient = recipient == self.recipient;
        let changed_topic = topics.iter().any(|name| {
            self.when
                .strip_suffix(name)
                .and_then(|prefix| when.strip_prefix(prefix))
                .is_some_and(crate::progression::skills::is_named_lore)
        });
        if !(same_condition || same_recipient && changed_topic)
            || !same_recipient
                && (recipient.split_whitespace().count() > 3
                    || !recipient.chars().all(|c| c.is_alphabetic() || c == ' '))
            || !(limit.is_empty() || limit.starts_with(' '))
            || body.matches(&self.object).count() != 1
            || clauses::qualifies_previous(&body.to_ascii_lowercase())
            || body.contains([',', ';'])
            || topics.iter().any(|topic| body.contains(topic))
        {
            return false;
        }
        // An explicit qualification of the original topic defeats independence.
        !topics
            .iter()
            .any(|topic| after.contains(topic) && !independent_tail(after))
    }
}

fn target_text(text: &str, clause: &str, repeat: &str) -> bool {
    let Some(tail) = reviewed::sentence(text, clause) else {
        return false;
    };
    let Some((between, end)) = tail.split_once(repeat) else {
        return false;
    };
    text.matches(clause).count() == 1
        && text.matches(repeat).count() == 1
        && matches!(
            between.trim(),
            "" | "</p><hr /><p><strong>Special</strong> You can select this feat more than once."
        )
        && matches!(end.trim(), "" | "</p>")
}

fn extra_choice(evidence: &mut SourceDecisions, b: &Inheritance, conditional: &str) {
    let span = &b.clause;
    let names = &b.topics;
    let mut other = open_lore(&format!("{span} {conditional}"));
    let mut guards = names
        .iter()
        .map(|name| {
            ActivationCondition::Test(GuardTest::PriorRank {
                subject: ProficiencySubject::Lore { name: name.into() },
                comparison: GrantComparison::AtLeast,
                rank: atlas_domain::ProficiencyState::Ranked(Trained),
            })
        })
        .collect::<Vec<_>>();
    other.effect.eligibility = if guards.len() == 1 {
        guards.pop()
    } else {
        Some(ActivationCondition::Any(guards))
    };
    evidence
        .grants
        .declare("additional-lore:extra".into(), Picks::One, [other]);
}

fn lore_stages(base: PendingRank) -> impl Iterator<Item = PendingRank> {
    [
        (None, Trained),
        (Some(3), Expert),
        (Some(7), Master),
        (Some(15), Legendary),
    ]
    .into_iter()
    .map(move |(level, rank)| {
        let mut stage = base.clone();
        stage.effect.level = level;
        stage.effect.rank = rank;
        stage
    })
}

#[cfg(test)]
mod audit;
