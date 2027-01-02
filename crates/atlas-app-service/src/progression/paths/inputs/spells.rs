//! Earlier spell choices use the same checked, disposable path inputs as
//! other local decisions. Never treat a deity answer here as worship.
use super::*;
use atlas_record::progression::SpellDependency;

const PREPARATION: &str = "preparation-source";
const DEITY: &str = "domain-deity";
const MYSTERY: &str = "domain-mystery";
const INITIAL: &str = "initial-domain";
const STAGE: &str = "attunement-stage";
pub(super) const ATTUNED: &str = "attuned";
const PRIMARY_LIMIT: &str = "primary-limit";
const PRIMARY: &str = "primary-apparition";

fn selected_limit(answers: &Answers, input: &str, options: &[(RecordKey, u8, u8)]) -> Option<u8> {
    let selected = answers.get(input)?.first()?;
    options
        .iter()
        .find(|(key, _, _)| &key.to_string() == selected)
        .map(|(_, _, count)| *count)
}

pub(in crate::progression) fn attunement_instruction(
    reader: &ChoiceProjection<'_>,
    owner: &RecordKey,
) -> Option<String> {
    let SpellDependency::Attunement {
        stages,
        primary_limits,
    } = reader.catalog.spell_dependencies(owner).find(|d| {
        matches!(
            d,
            atlas_record::progression::SpellDependency::Attunement { .. }
        )
    })?
    else {
        return None;
    };
    let (first, _, initial) = stages.first()?;
    if first != owner {
        return None;
    }
    let count = selected_limit(&reader.answers, STAGE, stages).unwrap_or(*initial);
    let primary = selected_limit(&reader.answers, PRIMARY_LIMIT, primary_limits).unwrap_or(1);
    let choice = if primary == 1 {
        "Choose one as primary.".to_owned()
    } else {
        format!("Choose up to {primary} as primary apparitions.")
    };
    Some(format!("Attune to {count} apparitions. {choice}"))
}

pub(super) fn questions(
    reader: &ChoiceProjection<'_>,
    owner: &RecordKey,
    answers: &Answers,
    out: &mut Vec<Question>,
) -> AppServiceResult<()> {
    for dependency in reader.catalog.spell_dependencies(owner) {
        ask(reader, owner, dependency, answers, out)?;
    }
    Ok(())
}

fn ask(
    reader: &ChoiceProjection<'_>,
    owner: &RecordKey,
    dependency: &SpellDependency,
    answers: &Answers,
    out: &mut Vec<Question>,
) -> AppServiceResult<()> {
    match dependency {
        SpellDependency::PriorSelection { flag, members } => {
            let mut choice = Question::new(flag, "Your speaker tradition", 1);
            for answer in members.values() {
                choice
                    .values
                    .entry(answer.clone())
                    .or_insert_with(|| crate::progression::qualification::option_label(answer));
            }
            out.push(choice);
        }
        SpellDependency::Preparation { pool, candidates } => {
            let (label, mode) = match pool {
                atlas_domain::SpellPool::DeitySpells => {
                    ("Deity from Cleric Dedication", Terms::Devotion)
                }
                atlas_domain::SpellPool::BondedApparition => ("Bonded apparition", Terms::Literal),
                _ => return Err(invalid()),
            };
            if let Some(route) = reader
                .catalog
                .from_provider(candidates)
                .find(|r| r.decision.mode == mode)
                && !route.candidates.is_empty()
            {
                let mut question = Question::new(PREPARATION, label, 1);
                question.records(reader, &route.candidates)?;
                out.push(question);
            }
        }
        SpellDependency::InitialDomain { alternate, .. } => {
            let deities = reader
                .catalog
                .members
                .iter()
                .filter(|(_, m)| {
                    m.faith.is_some()
                        && if *alternate {
                            !m.alternate_spell_domains.is_empty()
                        } else {
                            !m.spell_domains.is_empty()
                        }
                })
                .map(|(k, _)| k.clone())
                .collect();
            let mut deity = Question::new(DEITY, "Deity granting the domain", 1);
            deity.records(reader, &deities)?;
            if !deity.values.is_empty() {
                out.push(deity)
            }
        }
        SpellDependency::MysteryDomain {
            domains,
            rows,
            advanced,
        } => {
            let mut question = Question::new(MYSTERY, "Oracle mystery", 1);
            question.records(reader, &domains.keys().cloned().collect())?;
            out.push(question);
            let current = answers
                .get(MYSTERY)
                .and_then(|set| set.first())
                .and_then(|s| RecordKey::parse(s).ok())
                .and_then(|key| domains.get(&key));
            if *advanced {
                let mut initial = Question::new(INITIAL, "Initial domain spell", 1);
                initial.records(
                    reader,
                    &rows
                        .iter()
                        .filter(|d| current.is_none_or(|ss| ss.contains(&d.slug)))
                        .map(|d| d.initial.clone())
                        .collect(),
                )?;
                out.push(initial);
            }
        }
        SpellDependency::AdvancedDomain(rows) => {
            let mut initial = Question::new(INITIAL, "Initial domain spell", 1);
            initial.records(reader, &rows.iter().map(|r| r.initial.clone()).collect())?;
            out.push(initial);
        }
        SpellDependency::Attunement {
            stages,
            primary_limits,
        } => {
            let Some((first, _, _)) = stages.first() else {
                return Err(invalid());
            };
            if first != owner {
                return Ok(());
            }
            let Some(route) = reader
                .catalog
                .from_provider(first)
                .find(|r| r.decision.mode == Terms::Literal)
            else {
                return Ok(());
            };
            let mut stage = Question::new(STAGE, "Attunement capacity", 1);
            let limit = selected_limit(answers, STAGE, stages).unwrap_or(route.decision.picks);
            for (key, level, count) in stages {
                stage.values.insert(
                    key.to_string(),
                    format!("Level {level} · {count} apparitions"),
                );
            }
            out.push(stage);
            let mut attuned = Question::new(ATTUNED, "Attuned apparitions", usize::from(limit));
            attuned.records(reader, &route.candidates)?;
            if let Some(chosen) = answers.get(ATTUNED).filter(|v| v.len() <= attuned.limit) {
                let mut limit = 1;
                let mut extra_choice = None;
                if chosen.len() > 1 && !primary_limits.is_empty() {
                    let mut extra =
                        Question::new(PRIMARY_LIMIT, "Additional primary apparitions", 1);
                    extra.records(
                        reader,
                        &primary_limits
                            .iter()
                            .map(|(k, _, _)| (*k).clone())
                            .collect(),
                    )?;
                    limit = usize::from(
                        selected_limit(answers, PRIMARY_LIMIT, primary_limits).unwrap_or(1),
                    );
                    for (key, level, count) in primary_limits {
                        let id = key.to_string();
                        if let Some(label) = extra.values.get_mut(&id) {
                            label.push_str(&format!(
                                " · Level {level} · {count} primary apparitions"
                            ));
                        }
                    }
                    extra_choice = Some(extra);
                }
                let mut primary = Question::new(PRIMARY, "Primary apparition", limit);
                primary.values = attuned
                    .values
                    .iter()
                    .filter(|(key, _)| chosen.contains(*key))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                out.push(attuned);
                out.extend(extra_choice);
                out.push(primary);
            } else {
                out.push(attuned);
            }
        }
        SpellDependency::Eidolon => eidolon::questions(reader, answers, out)?,
        other => learning::questions(reader, other, answers, out)?,
    }
    Ok(())
}

pub(in crate::progression::paths) fn restrict(
    reader: &ChoiceProjection<'_>,
    owner: &RecordKey,
    answers: &Answers,
    result: &mut Resolution,
) -> AppServiceResult<()> {
    if answers.is_empty() && reader.trace.is_empty() {
        return Ok(());
    }
    let mut excluded = BTreeMap::<_, Vec<_>>::new();
    for dependency in reader.catalog.spell_dependencies(owner) {
        let mut exclude = |key: &RecordKey| {
            excluded.entry(key.clone()).or_default().push(dependency);
        };
        match dependency {
            SpellDependency::PriorSelection { flag, members } => {
                if let Some(selected) = answers.get(flag) {
                    for (spell, branch) in members {
                        if !selected.contains(branch) {
                            exclude(spell);
                        }
                    }
                }
            }
            SpellDependency::Preparation { pool, .. } => {
                if let Some(source) = answers
                    .get(PREPARATION)
                    .and_then(|v| v.first())
                    .and_then(|s| RecordKey::parse(s).ok())
                {
                    result.contributions.spell_inputs.push((
                        dependency.clone(),
                        ProgressionSpellInputView::PreparationSource {
                            source,
                            pool: *pool,
                        },
                        None,
                    ));
                }
            }
            SpellDependency::InitialDomain { rows, alternate } => {
                let Some(deity) = answers
                    .get(DEITY)
                    .and_then(|v| v.first())
                    .and_then(|s| RecordKey::parse(s).ok())
                    .and_then(|k| reader.catalog.members.get(&k))
                else {
                    continue;
                };
                let eligible = if *alternate {
                    &deity.alternate_spell_domains
                } else {
                    &deity.spell_domains
                };
                for row in rows {
                    if !eligible.contains(&row.slug) {
                        exclude(&row.initial);
                    }
                }
            }
            SpellDependency::MysteryDomain {
                domains,
                rows,
                advanced,
            } => {
                let current = answers
                    .get(MYSTERY)
                    .and_then(|set| set.first())
                    .and_then(|s| RecordKey::parse(s).ok())
                    .and_then(|key| domains.get(&key));
                for row in rows {
                    if current.is_some_and(|ss| !ss.contains(&row.slug))
                        || (*advanced
                            && answers
                                .get(INITIAL)
                                .is_some_and(|v| !v.contains(&row.initial.to_string())))
                    {
                        exclude(if *advanced {
                            &row.advanced
                        } else {
                            &row.initial
                        });
                    }
                }
            }
            SpellDependency::AdvancedDomain(rows) => {
                if let Some(initial) = answers.get(INITIAL) {
                    for row in rows {
                        if !initial.contains(&row.initial.to_string()) {
                            exclude(&row.advanced);
                        }
                    }
                }
            }
            SpellDependency::Apparition { vessel } => {
                if reader
                    .trace
                    .get(PRIMARY)
                    .is_some_and(|primary| !primary.contains(&owner.to_string()))
                {
                    exclude(vessel);
                }
            }
            SpellDependency::Eidolon => {
                result.contributions.eidolon = eidolon::binding(reader, answers)
            }
            other => learning::restrict(owner, other, answers, result, exclude),
        }
    }
    if !excluded.is_empty() {
        let grants = reader.checked_progression_grants(
            owner,
            atlas_search::SourceRelationshipDirection::Outgoing,
        )?;
        result
            .contributions
            .filter_named(grants, excluded, &mut result.excluded);
    }
    Ok(())
}

pub(in crate::progression) fn attuned_actions(
    reader: &ChoiceProjection<'_>,
    owner: &RecordKey,
    page: &mut ProgressionAccessPageView,
) -> AppServiceResult<()> {
    let Some(active) = reader.answers.get(ATTUNED) else {
        return Ok(());
    };
    if !reader
        .catalog
        .spell_dependencies(owner)
        .any(|d| matches!(d, SpellDependency::Attunement { .. }))
    {
        return Err(invalid());
    }
    for entry in &mut page.entries {
        let key = &entry.navigation.record_key;
        if !active.contains(key) {
            return Err(invalid());
        }
        let subject = ProgressionSubject::Record {
            record_key: key.clone(),
        };
        let mut path = Path::parse(&subject, None)?;
        path.trace = reader.answers.clone();
        if reader.answers.get(PRIMARY).is_some_and(|p| p.contains(key)) {
            entry.qualifications.push("Primary apparition".into());
        }
        entry.actions = vec![ProgressionLinkView {
            proposition: None,
            step: None,
            offer_maximum: None,
            witness: entry.id.clone(),
            role: ProgressionLinkRole::Decision,
            subject,
            title: entry.title.clone(),
            visit_scope: path.encode()?,
            option_count: None,
            qualifications: vec![],
        }];
    }
    Ok(())
}

pub(in crate::progression::paths) fn restore(
    reader: &mut ChoiceProjection<'_>,
    path: &Path,
) -> AppServiceResult<()> {
    let ProgressionSubject::Record { record_key } = &path.target else {
        return Err(invalid());
    };
    if path.base.is_some()
        || path.origin.is_some()
        || !path.answers.is_empty()
        || !path
            .trace
            .get(ATTUNED)
            .is_some_and(|v| v.contains(record_key))
    {
        return Err(invalid());
    }
    let key = RecordKey::parse(record_key).map_err(|_| invalid())?;
    let provider = reader
        .catalog
        .routes
        .iter()
        .find(|route| {
            route.candidates.contains(&key)
                && reader
                    .catalog
                    .spell_dependencies(&route.provider)
                    .any(|d| matches!(d, SpellDependency::Attunement { .. }))
        })
        .ok_or_else(invalid)?
        .provider
        .clone();
    let mut all = vec![];
    questions(reader, &provider, &path.trace, &mut all)?;
    super::validate(&all, &path.trace)?;
    reader.trace.clone_from(&path.trace);
    Ok(())
}
