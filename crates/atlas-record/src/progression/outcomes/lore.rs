//! A whole-skill declaration can define a specific Lore progression. Its label
//! and subject can differ from the provider's name (Elven Lore grants Elf Lore).
use super::*;
use ProficiencyRank::*;
use atlas_foundry_model::generated::SourceFromSchemaAELikeSchemaMode as Mode;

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
    /// Resolve the raw source field and option identifiers before comparing
    /// the written subject or applying a correction.
    fn slots(&self, index: usize, rule: &ActiveEffectLikeRule) -> Option<Vec<ProficiencyOutcome>> {
        let path = rule.path.as_value()?.strip_prefix("system.skills.")?;
        let field = format!("/system/rules/{index}");
        if let Some(subject) = lore(path) {
            return Some(vec![ProficiencyOutcome::fixed(field, subject, Trained)]);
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
                let mut row = ProficiencyOutcome::fixed(field.clone(), lore(slug)?, Trained);
                self.bind(&mut row, producer, i, prompt, entry)?;
                Some(row)
            })
            .collect()
    }
    pub(super) fn lore(
        &self,
        index: usize,
        rule: &ActiveEffectLikeRule,
    ) -> Option<Vec<ProficiencyOutcome>> {
        let (rank, _) = whole_skill(rule)?;
        let base = self.slots(index, rule)?;
        let mut rows = Vec::new();
        for row in base {
            if let Some(reviewed::evidence::Rule::ActionSkills { lore, formula, .. }) =
                self.review().map(|review| &review.rule)
                && row.producer.is_none()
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
    if !independent_tail(tail) {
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
            && !evidence.grants.iter().any(|p| {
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
            evidence.grants.fixed(row);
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
                || !target_text(text, &review.clause, repeat)
            {
                missing(evidence);
                return;
            }
            let mut row = open_lore(&format!("{} {repeat}", review.clause));
            row.restrictions.push(repeat.clone());
            evidence.grants.declare(
                "additional-lore:selection".into(),
                Picks::One,
                increases(row),
            );
            return;
        }
        let Some(award) = award(self.record, self.item, self.rules) else {
            return;
        };
        let schedule = support.schedule(ADDITIONAL_LORE);
        match award {
            Award::Unverified(fields) => {
                evidence.grants.retain(|row| !fields.contains(&row.field));
                missing(evidence);
            }
            Award::Open(span) => {
                if let Some((source, schedule)) = schedule {
                    evidence.grants.inherited(
                        "additional-lore:selection".into(),
                        Picks::One,
                        source,
                        schedule.apply(open_lore(&span)).collect(),
                    );
                } else {
                    missing(evidence)
                }
            }
            Award::Named {
                span,
                tail,
                names,
                fields,
                sources,
                valid,
                choice,
            } => {
                // A linked schedule cannot fall back to a set of independent
                // floors, even if a slot has drifted or support disappeared.
                let mut rows = Vec::new();
                evidence.grants.retain(|row| {
                    if fields.contains(&row.field) {
                        if row.rank == Trained && row.level.is_none() {
                            rows.push(row.clone())
                        }
                        false
                    } else {
                        true
                    }
                });
                let grants = rows
                    .iter()
                    .map(|r| &r.field)
                    .collect::<std::collections::BTreeSet<_>>();
                if !valid
                    || grants.len() != fields.len()
                    || (choice
                        && (fields.len() != 1
                            || rows.len() != names.len()
                            || rows.iter().any(|r| {
                                r.selection != OutcomeSelection::Named
                                    || r.producer.is_none()
                                    || r.producer != rows[0].producer
                            })))
                {
                    missing(evidence);
                    return;
                }
                let mut bound = Vec::new();
                for (index, &name) in names.iter().enumerate() {
                    let subject = ProficiencySubject::Lore { name: name.into() };
                    let position=rows.iter().position(|r|r.subject==subject || matches!(&r.subject,ProficiencySubject::Lore{name:raw} if correction(self.record,raw,span)==Some(name)));
                    let mut row = if let Some(i) = position {
                        rows.remove(i)
                    } else if !choice && names.len() == 1 && rows.len() == 1 {
                        rows.remove(0)
                    } else if !choice && (fields.is_empty() || sources.len() == names.len()) {
                        ProficiencyOutcome::fixed(
                            sources
                                .get(index)
                                .cloned()
                                .unwrap_or_else(|| super::super::access::description().into()),
                            subject.clone(),
                            Trained,
                        )
                    } else {
                        missing(evidence);
                        return;
                    };
                    if !choice && row.selection != OutcomeSelection::Fixed {
                        missing(evidence);
                        return;
                    }
                    row.subject = subject;
                    row.written = Some(span.to_owned());
                    bound.push(row);
                }
                if !rows.is_empty() {
                    missing(evidence);
                    return;
                }
                if let Some((source, schedule)) = schedule {
                    if choice {
                        bound.sort_by_key(|r| r.option);
                        let key = format!(
                            "/system/rules/{}:choice",
                            bound[0].producer.unwrap_or_default()
                        );
                        evidence.grants.inherited(
                            key,
                            Picks::One,
                            source,
                            bound.into_iter().flat_map(|r| schedule.apply(r)).collect(),
                        );
                    } else {
                        for row in bound {
                            evidence.grants.inherited(
                                grants::fixed_key(&row),
                                Picks::Fixed,
                                source,
                                schedule.apply(row).collect(),
                            );
                        }
                    }
                } else {
                    missing(evidence)
                }
                if !choice {
                    extra_choice(evidence, span, tail, &names)
                }
            }
        }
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

pub(super) struct Schedule(Vec<(Option<u8>, ProficiencyRank, atlas_domain::ProficiencyChange)>);
impl Schedule {
    fn apply(&self, base: ProficiencyOutcome) -> impl Iterator<Item = ProficiencyOutcome> + '_ {
        self.0
            .iter()
            .map(move |&(level, rank, change)| ProficiencyOutcome {
                level,
                rank,
                change,
                ..base.clone()
            })
    }
}

pub(super) fn verified_schedule(record: &SourceBackedRecord) -> Option<Schedule> {
    let evidence = proficiency_evidence(record);
    let [grant] = evidence.grants.as_slice() else {
        return None;
    };
    let [choice] = grant.alternatives.as_slice() else {
        return None;
    };
    let base = &choice.effects.first()?.effect;
    if choice.picks != 1
        || choice.distinct
        || choice.replacement.is_some()
        || base.selection != OutcomeSelection::Open
        || !base.lifetime.supports_permanent_training()
        || base.eligibility.is_some()
        || base.activation.is_some()
        || base.availability.is_some()
        || base.subject != open_lore("").subject
        || base.restrictions.is_empty()
        || !choice
            .effects
            .iter()
            .map(|b| b.effect.clone())
            .eq(increases(base.clone()))
    {
        return None;
    }
    Some(Schedule(
        choice
            .effects
            .iter()
            .map(|b| (b.effect.level, b.effect.rank, b.effect.change))
            .collect(),
    ))
}

enum Award<'a> {
    Unverified(Vec<String>),
    Open(String),
    Named {
        names: Vec<&'a str>,
        span: &'a str,
        tail: &'a str,
        fields: Vec<String>,
        sources: Vec<String>,
        valid: bool,
        choice: bool,
    },
}

use super::written::independent_tail;

fn complete_award(span: &str, tail: &str) -> bool {
    if span.ends_with(';') {
        tail.trim_start()
            .starts_with("if you were already trained in ")
    } else {
        independent_tail(tail)
            || tail
                .trim_start()
                .starts_with("If you were already trained in ")
    }
}

fn open_award(text: &str) -> Option<String> {
    [
        format!("You also gain the @UUID[{ADDITIONAL_LORE}] general feat for a lore skill of your choice."),
        "You gain the Additional Lore skill feat in one lore of your choice.".into(),
        format!("You gain the @UUID[{ADDITIONAL_LORE}] skill feat."),
        format!("You gain the @UUID[{ADDITIONAL_LORE}] feat."),
        "You gain the Additional Lore skill feat.".into(),
        format!("You gain the trained proficiency rank in one skill of your choice and the @UUID[{ADDITIONAL_LORE}] skill feat as a bonus feat."),
    ]
    .into_iter()
    .find(|span| reviewed::sentence(text,span).is_some_and(independent_tail))
}

/// Discover dependencies from exactly the same local claim as replay,
/// even when its target is currently missing.
pub(super) fn linked_grant(record: &SourceBackedRecord) -> Option<&'static str> {
    if !support::description(record)?.contains("Additional Lore") {
        return None;
    }
    let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
        return None;
    };
    award(record, item, &evidence_rules(record, item)).map(|_| ADDITIONAL_LORE)
}

fn award<'a>(
    record: &'a SourceBackedRecord,
    item: ItemSourceView<'_>,
    rules: &[Option<RuleSource>],
) -> Option<Award<'a>> {
    if !matches!(
        record.key().pack().as_str(),
        "feats-srd" | "heritages" | "backgrounds"
    ) {
        return None;
    }
    let text = support::description(record)?;
    if !text.contains("Additional Lore") {
        return None;
    }
    let mut grants = Vec::new();
    // An unusable link still identifies the award whose redundant
    // automation must be withdrawn. Do not turn it into independent floors.
    let mut valid = item
        .rules()
        .value()
        .into_iter()
        .flatten()
        .zip(rules)
        .all(|(raw, decoded)| {
            raw.key.as_value().is_none_or(|k| k != "GrantItem") || decoded.is_some()
        });
    let mut guarded = false;
    for (i, r) in rules.iter().enumerate() {
        let Some(RuleSource::GrantItem(g)) = r else {
            continue;
        };
        if g.uuid.as_value().is_none_or(|uuid| uuid != ADDITIONAL_LORE) {
            continue;
        }
        if !matches!(g.spinoff, SourcePresence::Missing)
            || g.reevaluate_on_update.as_value() == Some(&true)
        {
            valid = false;
            continue;
        }
        if class_choices::unaltered_grant(g) {
            grants.push(i)
        } else if g.predicate.as_value().is_some_and(|p| !p.is_empty()) {
            let mut copy = g.clone();
            copy.predicate = SourcePresence::Missing;
            guarded = true;
            valid &= class_choices::unaltered_grant(&copy);
        } else {
            valid = false
        }
    }
    valid &= !guarded || !grants.is_empty();
    if let Some(span) = open_award(text) {
        return (valid
            && grants.len() <= 1
            && (span.contains("@UUID[")
                || grants.len() == 1
                || record.key().pack().as_str() == "backgrounds"))
            .then_some(Award::Open(span));
    }
    let named = if let Some(review) = reviewed::CATALOG.as_ref().ok()?.get(record.key())
        && let reviewed::evidence::Rule::NamedLore {
            name,
            replaces: None,
        } = &review.rule
    {
        reviewed::sentence(text, &review.clause)
            .filter(|tail| complete_award(&review.clause, tail))
            .map(|tail| (review.clause.as_str(), tail, vec![name.as_str()]))
    } else {
        named_award(text)
    };
    let Some((span, tail, names)) = named else {
        return disputed_schedule(text, rules, record);
    };
    let choice = span.contains(" for either ");
    let required = if choice { 1 } else { names.len() };
    valid &= grants.is_empty() || grants.len() == required;
    let context = Context {
        record,
        item,
        rules,
    };
    let mut fields = Vec::new();
    let mut possible = Vec::new();
    for (index, entry) in rules.iter().enumerate() {
        let Some(RuleSource::ActiveEffectLike(rule)) = entry else {
            continue;
        };
        let Some(path) = rule
            .path
            .as_value()
            .and_then(|p| p.strip_prefix("system.skills."))
        else {
            continue;
        };
        let matches = matches!(lore(path),Some(ProficiencySubject::Lore{name:raw}) if names.contains(&raw.as_str()) || correction(record,&raw,span).is_some_and(|n|names.contains(&n)));
        let dynamic = choice && path.ends_with(".lore}");
        if !matches && !dynamic && lore(path).is_none() {
            continue;
        }
        let schedule = whole_skill(rule)
            .filter(|(r, _)| *r == SCHEDULE && super::super::subjects::supported_fields(rule));
        let field = format!("/system/rules/{index}");
        if matches || dynamic {
            valid &= schedule.is_some() && context.slots(index, rule).is_some();
            fields.push(field);
        } else if schedule.is_some_and(
            |(_, v)| matches!(member(v,"label"),Some(SourceValue::String(v)) if v=="{item|name}"),
        ) {
            possible.push(field)
        }
    }
    if fields.is_empty() && names.len() == 1 && !grants.is_empty() && possible.len() == 1 {
        fields = possible;
    }
    let mut sources = grants
        .into_iter()
        .map(|i| format!("/system/rules/{i}/uuid"))
        .collect::<Vec<_>>();
    if let ItemSourceView::BackgroundSource(bg) = item
        && let Some(slots) = bg
            .system
            .as_value()
            .and_then(|s| s.trained_skills.as_value())
            .and_then(|t| t.lore.as_value())
        && let Some(index) = linked_background_slot(text, slots)
    {
        sources = vec![format!("/system/trainedSkills/lore/{index}")];
    }
    Some(Award::Named {
        valid,
        sources,
        names,
        span,
        tail,
        fields,
        choice,
    })
}

/// A qualification or changed clause can prevent a positive reading. A
/// schedule on that same subject is still a dependent witness, never a
/// separate grant of four independent minimum ranks.
fn disputed_schedule<'a>(
    text: &str,
    rules: &[Option<RuleSource>],
    record: &SourceBackedRecord,
) -> Option<Award<'a>> {
    // Inline emphasis cannot make a disputed award independent. Inspect
    // each mention, stopping at a sentence or paragraph boundary.
    let clauses = text
        .split("Additional Lore")
        .skip(1)
        .map(|tail| {
            let clause = tail.split("</p>").next().unwrap_or_default();
            let fragment = scraper::Html::parse_fragment(clause);
            let plain = fragment.root_element().text().collect::<String>();
            plain
                .split(['.', ';'])
                .next()
                .unwrap_or_default()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>();
    let mut fields = Vec::new();
    for (i, r) in rules.iter().enumerate() {
        let Some(RuleSource::ActiveEffectLike(rule)) = r else {
            continue;
        };
        let Some(path) = rule
            .path
            .as_value()
            .and_then(|p| p.strip_prefix("system.skills."))
        else {
            continue;
        };
        if !matches!(whole_skill(rule), Some((SCHEDULE, _))) {
            continue;
        }
        let mirrors = clauses.iter().any(|clause| if let Some(ProficiencySubject::Lore { name }) = lore(path) {
            clause.contains(&name)
                || matches!(reviewed::CATALOG.as_ref().ok().and_then(|c|c.get(record.key())).map(|r|&r.rule),
                Some(reviewed::evidence::Rule::NamedLore{replaces:Some(raw),name:target}) if raw==&name && clause.contains(target))
        } else {
            path.ends_with(".lore}") && clause.contains("either ")
        });
        if mirrors {
            fields.push(format!("/system/rules/{i}"))
        }
    }
    (!fields.is_empty()).then_some(Award::Unverified(fields))
}

fn missing(evidence: &mut SourceDecisions) {
    evidence.diagnostics.push(ProficiencyDiagnostic {
        field: super::super::access::description().into(),
        reason: ProficiencyIssue::MissingWitness,
    });
}

/// Bind an affirmative clause, including co-awards in the same sentence.
fn clause_start(before: &str) -> Option<usize> {
    let start = before
        .rfind(". ")
        .map_or(0, |p| p + 2)
        .max(before.rfind('>').map_or(0, |p| p + 1));
    let clause = before[start..].trim_start();
    let start = before.len() - clause.len();
    let ordinary = matches!(
        clause,
        "You gain the " | "You also gain the " | "In addition, you gain the "
    );
    let conjunction = clause.starts_with("You gain the @UUID[Compendium.pf2e.feats-srd.Item.")
        && clause.ends_with("] feat and the ");
    (ordinary || conjunction).then_some(start)
}

/// A background's sole unaccounted-for Lore slot can mirror the feat.
/// Training in an unrelated skill does not supply independent evidence.
pub(in crate::progression) fn linked_background_slot(
    text: &str,
    slots: &[String],
) -> Option<usize> {
    let (_, _, names) = named_award(text)?;
    let [name] = names.as_slice() else {
        return None;
    };
    let independent = |s: &str| {
        text.split_inclusive('.').any(|sentence| {
            let clause = sentence.rsplit('>').next().unwrap_or("").trim();
            let Some(training) = clause
                .strip_prefix("You're trained in ")
                .or_else(|| clause.strip_prefix("You become trained in "))
            else {
                return false;
            };
            let last = training
                .rsplit_once(" and ")
                .map_or(training, |(_, last)| last);
            let last = last.strip_prefix("the ").unwrap_or(last);
            last.strip_suffix(" skill.")
                .or_else(|| last.strip_suffix('.'))
                == Some(s)
        })
    };
    if independent(name) {
        return None;
    }
    if let Some(index) = slots.iter().position(|s| s == name) {
        return Some(index);
    }
    let mut unbound = slots.iter().enumerate().filter(|(_, s)| !independent(s));
    let (index, _) = unbound.next()?;
    unbound.next().is_none().then_some(index)
}

fn named_award(text: &str) -> Option<(&str, &str, Vec<&str>)> {
    let link = format!("@UUID[{ADDITIONAL_LORE}]");
    let (before, after) = text
        .split_once(&link)
        .or_else(|| text.split_once("Additional Lore"))?;
    if after.contains(&link) {
        return None;
    }
    let start = clause_start(before)?;
    let rest = [" feat for ", " general feat for ", " skill feat for "]
        .into_iter()
        .find_map(|p| after.strip_prefix(p))?;
    let end = rest.find(['.', ';'])?;
    let span = &text[start..text.len() - rest.len() + end + 1];
    let tail = reviewed::sentence(text, span)?;
    if !complete_award(span, tail) {
        return None;
    }
    let subject = rest[..end].trim();
    let subject = ["em", "strong", "b", "i"]
        .into_iter()
        .find_map(|tag| {
            subject
                .strip_prefix(&format!("<{tag}>"))?
                .strip_suffix(&format!("</{tag}>"))
        })
        .unwrap_or(subject);
    let names = if let Some(pair) = subject.strip_prefix("both ") {
        let (a, b) = pair.split_once(" and ")?;
        if a == b {
            return None;
        }
        vec![a, b]
    } else if let Some((a, b)) = subject.split_once(" and ") {
        if a == b {
            return None;
        }
        vec![a, b]
    } else if let Some(pair) = subject.strip_prefix("either ") {
        let (a, b) = pair.split_once(" or ")?;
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
    if !independent_tail(after) {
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
    evidence
        .grants
        .declare("additional-lore:extra".into(), Picks::One, [other]);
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
