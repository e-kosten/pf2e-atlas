use super::*;
use atlas_domain::GuardTest;

impl Context<'_> {
    pub(super) fn linked_prompts(&self, rows: &[(usize, ProficiencyOutcome)]) -> Vec<[usize; 2]> {
        // A second training prompt may exclude the first pick explicitly.
        // Sequential prompts alone do not establish a joint decision.
        let mut producers = std::collections::BTreeSet::new();
        let mut pairs = std::collections::BTreeSet::new();
        for (_, row) in rows {
            let Some(index) = row.producer else { continue };
            if row.selection != OutcomeSelection::Open
                || row.rank != ProficiencyRank::Trained
                || row.lifetime.duration() != OutcomeDuration::Permanent
                || row.level.is_some()
                || row.availability.is_some()
                || row.activation.is_some()
                || row.decision.is_some()
            {
                continue;
            }
            let Some(Some(RuleSource::ChoiceSet(prompt))) = self.rules.get(index) else {
                continue;
            };
            let Some(Choices::ChoiceSetConfig(config)) = prompt.choices.as_value() else {
                continue;
            };
            if config.config.as_value().is_none_or(|s| s != "skills") {
                continue;
            }
            let untrained = |guard: &ActivationCondition| {
                matches!(guard, ActivationCondition::Test(GuardTest::PriorRank{
                    subject,
                    rank:atlas_domain::ProficiencyState::Untrained,
                    comparison:GrantComparison::Exact,
                }) if *subject==row.subject)
            };
            match &row.eligibility {
                Some(c) if untrained(c) => {
                    producers.insert(index);
                }
                Some(ActivationCondition::All(terms))
                    if let [
                        rank,
                        ActivationCondition::Test(GuardTest::DifferentPick { producer }),
                    ]
                    | [
                        ActivationCondition::Test(GuardTest::DifferentPick { producer }),
                        rank,
                    ] = terms.as_slice()
                        && untrained(rank)
                        && *producer < index =>
                {
                    pairs.insert([*producer, index]);
                }
                _ => {}
            }
        }
        if !pairs.is_empty() {
            return pairs
                .into_iter()
                .filter(|p| producers.contains(&p[0]))
                .collect();
        }
        let candidates = producers.into_iter().collect::<Vec<_>>();
        if let [a, b] = candidates.as_slice()
            && self.description().is_some_and(|s| {
                reviewed::sentence(
                    s,
                    "You gain the trained proficiency rank in two skills of your choice.",
                )
                .is_some()
            })
            && rows
                .iter()
                .any(|(consumer, r)| r.producer == Some(*a) && consumer < b)
        {
            vec![[*a, *b]]
        } else {
            vec![]
        }
    }

    pub(super) fn choice(&self, row: &ProficiencyOutcome) -> Option<ProficiencyDecision> {
        let RuleSource::ChoiceSet(prompt) = self.rules.get(row.producer?)?.as_ref()? else {
            return None;
        };
        match prompt.choices.as_value()? {
            Choices::Array(entries) if row.selection == OutcomeSelection::Named => {
                let entry = entries.get(row.option?)?;
                if let Value::String(_) = entry.value.as_value()?
                    && matches!(&row.subject, ProficiencySubject::Skill { .. })
                    && let Some(label) = entry.label.as_value()
                    && label.starts_with("PF2E.")
                    && !label.starts_with("PF2E.Skill.")
                {
                    return Some(ProficiencyDecision::OptionLabel {
                        token: label.clone(),
                        tradition: None,
                    });
                }
                let Value::Object(SourceValue::Object(object)) = entry.value.as_value()? else {
                    return None;
                };
                // Here the player chooses a clan or tradition and the skill
                // is a consequence. Ordinary skill choices already name it.
                if !matches!(row.subject, ProficiencySubject::Skill { .. })
                    || (member(object, "clan").is_none() && member(object, "tradition").is_none())
                {
                    return None;
                }
                Some(ProficiencyDecision::OptionLabel {
                    token: entry.label.as_value()?.clone(),
                    tradition: match member(object, "tradition") {
                        Some(SourceValue::String(value)) => Some(value.clone()),
                        _ => None,
                    },
                })
            }
            _ => None,
        }
    }

    pub(super) fn prompt(&self, index: usize, flag: &str) -> Option<(usize, &ChoiceSetRule)> {
        let (producer, prompt) = awards::unique_producer(
            self.rules
                .iter()
                .enumerate()
                .filter_map(|(i, r)| Some((i, r.as_ref()?))),
            self.item,
            flag,
        )?;
        (producer < index).then_some((producer, prompt))
    }

    /// An optional prompt can offer background training. Other awards
    /// continue to require an actual selection before establishing a rank.
    pub(super) fn skill_prompt(&self, index: usize, flag: &str) -> Option<(usize, &ChoiceSetRule)> {
        if !matches!(self.item, ItemSourceView::BackgroundSource(_)) {
            return self.prompt(index, flag);
        }
        let (producer, prompt) = awards::item_producer(
            self.rules
                .iter()
                .enumerate()
                .filter_map(|(i, r)| Some((i, r.as_ref()?))),
            self.item,
            flag,
        )?;
        if producer >= index || matches!(prompt.actor_flag, SourcePresence::Value(true)) {
            return None;
        }
        Some((producer, prompt))
    }

    pub(super) fn bind_activation(&self, index: usize, row: &mut ProficiencyOutcome) -> Option<()> {
        if let Some(ActivationCondition::Test(GuardTest::Choice {
            producer, option, ..
        })) = &row.activation
        {
            let RuleSource::ChoiceSet(prompt) = self.rules.get(*producer)?.as_ref()? else {
                return None;
            };
            if *producer >= index || !class_choices::pending_on_branch(prompt) {
                return None;
            }
            let Choices::Array(entries) = prompt.choices.as_value()? else {
                return None;
            };
            self.bind(row, *producer, *option, prompt, entries.get(*option)?)?;
        } else if row.activation.is_some() {
            row.selection = OutcomeSelection::Automatic;
        }
        Some(())
    }

    pub(super) fn bind(
        &self,
        row: &mut ProficiencyOutcome,
        producer: usize,
        option: usize,
        prompt: &ChoiceSetRule,
        entry: &Entry,
    ) -> Option<()> {
        row.producer = Some(producer);
        row.optional_choice = matches!(prompt.allow_no_selection, SourcePresence::Value(true));
        row.option = Some(option);
        row.selection = OutcomeSelection::Named;
        row.availability = self.condition(&prompt.predicate, None)?;
        row.eligibility = self.eligibility(entry)?;
        Some(())
    }

    /// The chosen value sets the floor, rather than choosing the affected skill.
    pub(super) fn automatic(
        &self,
        index: usize,
        flag: &str,
        field: &str,
        subject: ProficiencySubject,
        activation: Option<ActivationCondition>,
    ) -> Option<Vec<ProficiencyOutcome>> {
        let (producer, prompt) = self.prompt(index, flag)?;
        let Choices::Array(entries) = prompt.choices.as_value()? else {
            return None;
        };
        let mut rows = Vec::new();
        for (i, entry) in entries.iter().enumerate() {
            let Value::Number(value) = entry.value.as_value()? else {
                return None;
            };
            let mut row = ProficiencyOutcome::fixed(
                field.into(),
                subject.clone(),
                numeric_rank(value.as_u64())?,
            );
            self.bind(&mut row, producer, i, prompt, entry)?;
            row.activation = activation.clone();
            rows.push(row);
        }
        // A numerical value alone does not prove there was no decision.
        if let [a, b] = rows.as_mut_slice()
            && (complements(a, b) || complements(b, a))
        {
            a.selection = OutcomeSelection::Automatic;
            b.selection = OutcomeSelection::Automatic;
        }
        Some(rows)
    }

    pub(super) fn selected_path(
        &self,
        index: usize,
        path: &str,
        value: &JSONValue,
        field: &str,
        activation: Option<ActivationCondition>,
    ) -> Option<Vec<ProficiencyOutcome>> {
        let (producer, prompt) = self.prompt(index, awards::binding_flag(path)?)?;
        let Choices::Array(entries) = prompt.choices.as_value()? else {
            return None;
        };
        let mut results = Vec::new();
        for (i, entry) in entries.iter().enumerate() {
            let Value::String(path) = entry.value.as_value()? else {
                return None;
            };
            let subject = match path.as_str() {
                path if path.starts_with("system.skills.") => {
                    let slug = path.strip_prefix("system.skills.")?.strip_suffix(".rank")?;
                    if slug != slug.to_ascii_lowercase() {
                        return None;
                    }
                    named_skill(slug)?
                }
                "system.perception.rank" => ProficiencySubject::Perception,
                "system.saves.fortitude.rank" => ProficiencySubject::SavingThrow {
                    save: ActorSave::Fortitude,
                },
                "system.saves.reflex.rank" => ProficiencySubject::SavingThrow {
                    save: ActorSave::Reflex,
                },
                "system.saves.will.rank" => ProficiencySubject::SavingThrow {
                    save: ActorSave::Will,
                },
                _ => return None,
            };
            for (level, rank) in stages(value)? {
                let mut row = ProficiencyOutcome::fixed(field.into(), subject.clone(), rank);
                self.bind(&mut row, producer, i, prompt, entry)?;
                row.level = level;
                row.activation = activation.clone();
                results.push(row);
            }
        }
        Some(results)
    }

    pub(super) fn selected_skill(
        &self,
        index: usize,
        binding: &str,
        value: &JSONValue,
        field: &str,
        activation: Option<ActivationCondition>,
    ) -> Option<Vec<ProficiencyOutcome>> {
        let PromptRef { flag, member: key } = PromptRef::parse(binding)?;
        let mut rows = Vec::new();
        if self.has_schedule(flag) {
            if key.is_some() {
                return None;
            }
            return self.scheduled_skill(index, flag, value, field, activation);
        }
        if let Some((producer, prompt)) = self.skill_prompt(index, flag) {
            let optional = matches!(prompt.allow_no_selection, SourcePresence::Value(true));
            match prompt.choices.as_value()? {
                Choices::ChoiceSetConfig(config) if key.is_none() => {
                    rows = self.configured_choice(config, producer, field, value)?;
                    for row in &mut rows {
                        row.availability = self.condition(&prompt.predicate, None)?;
                    }
                }
                Choices::Array(_)
                    if key.is_none()
                        && self.open_skill_domain(prompt)
                        && let Some((mut row, issues)) =
                            self.literal_training(prompt, producer, field, value, true)
                        && issues.is_empty()
                        && row.members.len() == STANDARD_SKILLS.len()
                        && row.availability.is_none() =>
                {
                    row.activation = activation;
                    row.optional_choice = optional;
                    return Some(vec![row]);
                }
                Choices::Array(entries) => {
                    // A bare flag sometimes selects an object. Only the
                    // complete printed list can confirm a missing slug path.
                    let mut missing_slug_path = false;
                    let correction = if key.is_none()
                        && entries
                            .iter()
                            .any(|e| matches!(e.value, SourcePresence::Missing))
                    {
                        if activation.is_some()
                            || stages(value)? != [(None, ProficiencyRank::Trained)]
                        {
                            return None;
                        }
                        Some(self.corrected_option(prompt, entries)?)
                    } else {
                        None
                    };
                    for (i, entry) in entries.iter().enumerate() {
                        let (subject, schedule) = match (entry.value.as_value(), key) {
                            (None, None) => (named_skill(correction?.0)?, stages(value)?),
                            (Some(Value::Object(SourceValue::Object(object))), None)
                                if matches!(self.item, ItemSourceView::BackgroundSource(_)) =>
                            {
                                let SourceValue::String(slug) = member(object, "slug")? else {
                                    return None;
                                };
                                let subject = named_skill(slug)?;
                                let ProficiencySubject::Skill { name } = &subject else {
                                    return None;
                                };
                                if entry.label.as_value()? != &format!("PF2E.Skill.{name}") {
                                    return None;
                                }
                                missing_slug_path = true;
                                (subject, stages(value)?)
                            }
                            (Some(option), None | Some("skill")) => {
                                let skill =
                                    class_choices::literal_skill_option(option, key.is_some())?;
                                (named_skill(&skill)?, stages(value)?)
                            }
                            (
                                Some(Value::Object(SourceValue::Object(object))),
                                Some(name @ ("slug" | "skillOne" | "skillTwo" | "value")),
                            ) => {
                                let SourceValue::String(skill) = member(object, name)? else {
                                    return None;
                                };
                                let schedule = if matches!(value,JSONValue::String(s) if s==&format!("@item.flags.system.rulesSelections.{flag}.rank"))
                                {
                                    let SourceValue::Number(n) = member(object, "rank")? else {
                                        return None;
                                    };
                                    vec![(None, numeric_rank(n.as_u64())?)]
                                } else {
                                    stages(value)?
                                };
                                (named_skill(skill)?, schedule)
                            }
                            _ => return None,
                        };
                        for (level, rank) in schedule {
                            let mut row =
                                ProficiencyOutcome::fixed(field.into(), subject.clone(), rank);
                            self.bind(&mut row, producer, i, prompt, entry)?;
                            row.level = level;
                            row.written = correction.map(|(_, clause)| clause.to_owned());
                            rows.push(row);
                        }
                    }
                    let paired = self.paired_options(flag, entries, missing_slug_path);
                    if missing_slug_path
                        && (paired.is_none()
                            || stages(value)? != [(None, ProficiencyRank::Trained)])
                    {
                        return None;
                    }
                    if let Some(checked) = paired
                        && rows.len() == checked.len()
                        && activation.is_none()
                        && class_choices::pending_choice(prompt)
                        && stages(value)? == [(None, ProficiencyRank::Trained)]
                    {
                        let clause = self.paired()?.clause.as_str();
                        let mut grouped = Vec::new();
                        for (row, award) in rows.into_iter().zip(checked) {
                            let lore = award.lore.as_ref().map(|name| {
                                let mut lore = row.clone();
                                lore.field = crate::progression::access::description().into();
                                lore.written = Some(clause.to_owned());
                                lore.subject = ProficiencySubject::Lore { name: name.clone() };
                                lore
                            });
                            grouped.push(row);
                            grouped.extend(lore);
                        }
                        rows = grouped;
                    }
                }
                _ => return None,
            }
            for row in &mut rows {
                row.optional_choice = optional;
            }
        } else if key.is_none() {
            let option = crate::source_record::foundry_slug(flag);
            let (producer, config) = self.temporary_prompt(index, &option)?;
            rows = self.configured(config, producer, field, value)?;
            self.daily_choice(&option, &mut rows)?;
        }
        for row in &mut rows {
            row.activation = activation.clone();
        }
        Some(rows)
    }

    /// An exhaustive literal selector can express the same open choice as
    /// config:skills. Preserve source ordinals, even for a differently ordered list.
    fn open_skill_domain(&self, prompt: &ChoiceSetRule) -> bool {
        if prompt.prompt.as_value().map(String::as_str) != Some("PF2E.SpecificRule.Prompt.Skill") {
            return false;
        }
        let grants_choice = |text: &str| {
            text.split(['>', '.']).any(|part| {
                let part = part.trim();
                part == "You gain the trained proficiency rank in one skill of your choice"
                    || part == "You become trained in a skill of your choice"
                    || part.starts_with(
                        "You gain the trained proficiency rank in one skill of your choice and the @UUID[",
                    )
            })
        };
        self.description().is_some_and(grants_choice)
    }

    /// Bind directly from the authored options. A reviewed subset keeps
    /// the original option numbers even when an option has a conflicting guard.
    pub(super) fn literal_training(
        &self,
        prompt: &ChoiceSetRule,
        producer: usize,
        field: &str,
        value: &JSONValue,
        requires_untrained: bool,
    ) -> Option<(ProficiencyOutcome, Vec<ProficiencyDiagnostic>)> {
        let Choices::Array(entries) = prompt.choices.as_value()? else {
            return None;
        };
        if stages(value)? != [(None, ProficiencyRank::Trained)] {
            return None;
        }
        let untrained = |subject| {
            ActivationCondition::Test(GuardTest::PriorRank {
                subject,
                comparison: GrantComparison::Exact,
                rank: atlas_domain::ProficiencyState::Untrained,
            })
        };
        let mut row =
            ProficiencyOutcome::fixed(field.into(), selected_skill(), ProficiencyRank::Trained);
        row.selection = OutcomeSelection::Open;
        row.producer = Some(producer);
        row.availability = self.condition(&prompt.predicate, None)?;
        row.eligibility = requires_untrained.then(|| untrained(selected_skill()));
        let mut issues = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for (i, entry) in entries.iter().enumerate() {
            let skill = class_choices::literal_skill_option(entry.value.as_value()?, false)?;
            let subject = named_skill(&skill)?;
            let ProficiencySubject::Skill { name } = &subject else {
                return None;
            };
            if !seen.insert(name.clone()) {
                return None;
            }
            if self.eligibility(entry)? == requires_untrained.then(|| untrained(subject.clone())) {
                row.members.push(atlas_domain::SkillBinding {
                    name: name.clone(),
                    option: Some(i),
                });
            } else {
                issues.push(ProficiencyDiagnostic {
                    field: format!("/system/rules/{producer}/choices/{i}/predicate"),
                    reason: ProficiencyIssue::Conflict,
                });
            }
        }
        (!row.members.is_empty()).then_some((row, issues))
    }

    pub(super) fn temporary_prompt(
        &self,
        index: usize,
        option: &str,
    ) -> Option<(usize, &ChoiceSetConfig)> {
        use atlas_foundry_model::generated::SourceFromSchemaAELikeSchemaPhase::BeforeDerived;
        let mut prompts = self
            .rules
            .iter()
            .enumerate()
            .filter_map(|(i, rule)| match rule {
                Some(RuleSource::RollOption(r))
                    if r.option.as_value().is_some_and(|v| v == option) =>
                {
                    Some((i, r))
                }
                _ => None,
            });
        let (producer, roll) = prompts.next()?;
        if producer >= index
            || prompts.next().is_some()
            || roll.always_active.as_value() != Some(&true)
            || roll.toggleable.as_value() != Some(&Toggle::Boolean(true))
            || roll.phase.as_value() != Some(&BeforeDerived)
            || roll.mergeable.as_value() == Some(&true)
            || roll.domain.as_value().is_some_and(|d| d != "all")
            || !matches!(roll.disabled_if, SourcePresence::Missing)
            || !matches!(roll.selection, SourcePresence::Missing)
            || !roll.additional_fields.fields().is_empty()
            || !class_choices::unconditional(
                &roll.ignored,
                &roll.predicate,
                &roll.requires_equipped,
                &roll.requires_investment,
            )
            || !matches!(roll.spinoff, SourcePresence::Missing)
        {
            return None;
        }
        let Suboptions::SourceFromSchemaSuboptionConfigSchema(config) =
            roll.suboptions.as_value()?
        else {
            return None;
        };
        if config.config.as_value()?.as_str() != "skills"
            || !config.additional_fields.fields().is_empty()
        {
            return None;
        }
        Some((producer, config))
    }

    pub(super) fn configured(
        &self,
        config: &ChoiceSetConfig,
        producer: usize,
        field: &str,
        value: &JSONValue,
    ) -> Option<Vec<ProficiencyOutcome>> {
        if config.config.as_value().map(String::as_str) != Some("skills") {
            return None;
        }
        let mut rows = Vec::new();
        for (level, rank) in stages(value)? {
            let mut row = ProficiencyOutcome::fixed(field.into(), selected_skill(), rank);
            row.members = members().collect();
            row.producer = Some(producer);
            row.level = level;
            row.selection = OutcomeSelection::Open;
            row.eligibility = self.condition(&config.predicate, Some(&selected_skill()))?;
            rows.push(row);
        }
        Some(rows)
    }
}

fn complements(high: &ProficiencyOutcome, low: &ProficiencyOutcome) -> bool {
    use GrantComparison::*;

    let Some(ActivationCondition::Test(GuardTest::PriorRank {
        subject: skill,
        comparison,
        rank: atlas_domain::ProficiencyState::Ranked(ProficiencyRank::Trained),
    })) = &high.eligibility
    else {
        return false;
    };
    match (comparison, &low.eligibility) {
        (
            AtLeast,
            Some(ActivationCondition::Test(GuardTest::PriorRank {
                subject: other,
                comparison: Exact | AtMost,
                rank: atlas_domain::ProficiencyState::Untrained,
            })),
        ) => skill == other,
        (Exact, Some(ActivationCondition::Not(test))) => {
            Some(test.as_ref()) == high.eligibility.as_ref()
        }
        _ => false,
    }
}

// The correction is restricted to an otherwise ordinary, verified prompt.
// A repaired option takes the normal path and fails the stale-evidence audit.
impl Context<'_> {
    fn corrected_option(
        &self,
        prompt: &ChoiceSetRule,
        entries: &[Entry],
    ) -> Option<(&'static str, &'static str)> {
        let review = self.review()?;
        let reviewed::evidence::Rule::MiskeyedOption {
            flag,
            field: misplaced,
            options,
            skill,
        } = &review.rule
        else {
            return None;
        };
        let text = self.description()?;
        if prompt.flag.as_value() != Some(flag)
            || !class_choices::pending_choice(prompt)
            || entries.len() != options.len()
            || text.matches(&review.clause).count() != 1
            || reviewed::sentence(text, &review.clause).is_none()
        {
            return None;
        }
        for (entry, name) in entries.iter().zip(options) {
            let slug = match (&entry.value, entry.additional_fields.fields()) {
                (SourcePresence::Missing, [(key, SourceValue::String(slug))])
                    if skill == name && key == misplaced =>
                {
                    slug
                }
                (SourcePresence::Value(Value::String(slug)), []) => slug,
                _ => return None,
            };
            if *slug != name.to_ascii_lowercase()
                || entry.label.as_value()? != &format!("PF2E.Skill.{name}")
                || !matches!(entry.predicate, SourcePresence::Missing)
            {
                return None;
            }
        }
        Some((skill, &review.clause))
    }
}
