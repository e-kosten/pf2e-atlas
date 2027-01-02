//! Compose a named allowance from verified rosters. Each extension keeps
//! its own pick, even where its candidate set reuses the previous list.
use super::*;

pub(super) fn expand(rules: &mut BTreeMap<RecordKey, SourceRule>) -> Result<(), String> {
    for (key, row) in rules.iter() {
        if let Some(source) = &row.choice_from
            && !rules.get(source).is_some_and(|prior| {
                prior.choice_from.is_none()
                    && prior
                        .effects
                        .iter()
                        .filter(|e| e.terms(prior.origin()).picks().is_some())
                        .count()
                        == 1
            })
        {
            return Err(format!("Missing or ambiguous prior spell choice on {key}"));
        }
        if let Some(source) = &row.adapted_from
            && !rules.get(source).is_some_and(|prior| {
                prior.effects.iter().any(|e| {
                    e.change == Change::LearnPermission
                        && e.limit == Some(Limit::OtherTradition)
                        && e.learned_rank == Some(Rank::Cantrip)
                })
            })
        {
            return Err(format!("Missing earlier alternate cantrip on {key}"));
        }
    }
    let earlier: Vec<_> = rules
        .iter()
        .filter_map(|(key, row)| Some((key.clone(), row.exclude_from.clone()?)))
        .collect();
    for (key, owner) in earlier {
        let prior = rules
            .get(&owner)
            .filter(|p| {
                p.role == Some(Limit::FocusChoice) && p.spells.len() > 1 && p.exclude_from.is_none()
            })
            .ok_or_else(|| format!("Missing earlier focus choice on {key}"))?;
        let (spells, ranks, origin) = (
            prior.spells.clone(),
            prior.printed_ranks.clone(),
            prior.benefit_origin,
        );
        let row = rules
            .get_mut(&key)
            .ok_or_else(|| format!("Missing focus extension {key}"))?;
        if !row.spells.is_empty() || row.kind != Kind::Benefit {
            return Err(format!("Conflicting inherited focus choice on {key}"));
        }
        row.indirect = spells
            .iter()
            .map(|spell| (spell.clone(), vec![owner.clone()]))
            .collect();
        row.roles = vec![Limit::FocusChoice; spells.len()];
        row.spells = spells;
        row.printed_ranks = ranks;
        row.benefit_origin = origin;
    }
    // Leaf and Cultivation both supply the same spell. The order, not
    // the destination spell, is the answer excluded on a later selection.
    let mut orders = BTreeMap::<RecordKey, Vec<RecordKey>>::new();
    for (key, order) in rules
        .iter()
        .filter(|(_, r)| r.kind == Kind::Roster && r.roles.contains(&Limit::Order))
    {
        if order.roles != [Limit::Order]
            || order.printed_ranks != [1]
            || order.spells.len() != 1
            || order.tradition != Some(SpellTradition::Primal)
            || key.pack().as_str() != "classfeatures"
        {
            return Err(format!("Invalid initial order spell on {key}"));
        }
        orders
            .entry(order.spells[0].clone())
            .or_default()
            .push(key.clone());
    }
    for (key, row) in rules
        .iter_mut()
        .filter(|(_, row)| row.order_explorer.is_some())
    {
        if row.kind != Kind::Benefit || !row.spells.is_empty() || orders.is_empty() {
            return Err(format!("Invalid order spell roster on {key}"));
        }
        row.indirect.clone_from(&orders);
        row.spells.extend(orders.keys().cloned());
        row.roles = vec![Limit::Order; orders.len()];
        row.printed_ranks = vec![1; orders.len()];
    }
    // Access to a fixed curriculum does not grant the school’s own
    // spellbook picks, focus spells or additional slots.
    let dependencies: Vec<_> = rules
        .iter()
        .filter_map(|(key, row)| Some((key.clone(), row.curriculum_source.clone()?)))
        .collect();
    for (owner, school) in dependencies {
        let curriculum = rules
            .get(&school)
            .filter(|s| s.kind == Kind::School && s.curriculum.len() == 10)
            .ok_or_else(|| format!("Missing curriculum on {owner}"))?
            .curriculum
            .clone();
        let row = rules
            .get_mut(&owner)
            .ok_or_else(|| format!("Missing provider {owner}"))?;
        if !row.spells.is_empty() || row.roster_source.is_some() {
            return Err(format!("Ambiguous curriculum on {owner}"));
        }
        for (rank, spells) in curriculum.into_iter().enumerate() {
            for spell in spells {
                if row
                    .indirect
                    .insert(spell.clone(), vec![school.clone()])
                    .is_some()
                {
                    return Err(format!("Repeated curriculum member on {owner}"));
                }
                row.spells.push(spell);
                row.printed_ranks.push(rank as u8);
                row.roles.push(Limit::CurriculumAccess);
            }
        }
    }
    let keys: Vec<_> = rules
        .iter()
        .filter_map(|(key, row)| row.roster_source.as_ref().map(|_| key.clone()))
        .collect();
    for key in keys {
        let mut row = rules
            .remove(&key)
            .ok_or_else(|| format!("Missing roster {key}"))?;
        let source = row
            .roster_source
            .as_ref()
            .ok_or_else(|| format!("Missing roster source on {key}"))?;
        let Some(&role @ Limit::MythicInnateChoice { school_maximum }) = row.roles.first() else {
            return Err(format!("Missing roster terms on {key}"));
        };
        if row.roles.iter().any(|&r| r != role) || !(1..=9).contains(&school_maximum) {
            return Err(format!("Invalid roster terms on {key}"));
        }
        let base = if source == &key {
            &row
        } else {
            rules
                .get(source)
                .ok_or_else(|| format!("Missing roster source {source}"))?
        };
        let mut offered: BTreeMap<RecordKey, (u8, Vec<RecordKey>)> = BTreeMap::new();
        for provider in std::iter::once(source)
            .chain(&row.roster_includes)
            .filter(|k| *k != &key)
        {
            let previous = rules
                .get(provider)
                .filter(|r| r.roster_source.as_ref() == Some(source))
                .ok_or_else(|| format!("Invalid source {provider} on {key}"))?;
            for (target, rank) in previous.spells.iter().zip(&previous.printed_ranks) {
                if !previous.indirect.contains_key(target)
                    && offered
                        .insert(target.clone(), (*rank, vec![provider.clone()]))
                        .is_some()
                {
                    return Err(format!("Repeated inherited choice {target} on {key}"));
                }
            }
        }
        let branches = base.allowed_schools.clone();
        if branches.is_empty() {
            return Err(format!("Missing schools on {source}"));
        }
        for provider in &branches {
            let school = rules
                .get(provider)
                .filter(|r| r.kind == Kind::Sin && r.curriculum.len() == 10)
                .ok_or_else(|| format!("Missing school {provider}"))?;
            for rank in 0..=school_maximum {
                for spell in &school.curriculum[usize::from(rank)] {
                    let (listed, witnesses) =
                        offered.entry(spell.clone()).or_insert((rank, Vec::new()));
                    if *listed != rank
                        || witnesses.contains(provider)
                        || witnesses.contains(source)
                        || row.spells.contains(spell)
                    {
                        return Err(format!(
                            "Ambiguous inherited rank or source for {spell} on {key}"
                        ));
                    }
                    witnesses.push(provider.clone());
                }
            }
        }
        row.allowed_schools = branches;
        for (spell, (rank, witnesses)) in offered {
            row.indirect.insert(spell.clone(), witnesses);
            row.spells.push(spell);
            row.printed_ranks.push(rank);
            row.roles.push(role);
        }
        rules.insert(key, row);
    }
    Ok(())
}

impl SourceRule {
    pub(super) fn inherited_condition(
        &self,
        provider: &RecordKey,
        target: &RecordKey,
    ) -> Option<ActivationCondition> {
        let witnesses = self.indirect.get(target)?;
        if let Some(owner) = &self.exclude_from {
            return Some(ActivationCondition::Not(Box::new(
                ActivationCondition::Test(GuardTest::PriorSelection {
                    providers: vec![owner.to_string()],
                    flag: "focus-spell".into(),
                    value: target.to_string(),
                }),
            )));
        }
        let owner = self
            .order_explorer
            .as_ref()
            .or(self.roster_source.as_ref())?;
        if self.order_explorer.is_none()
            && witnesses
                .iter()
                .any(|provider| !self.allowed_schools.contains(provider))
        {
            return None;
        }
        let mut guards = witnesses
            .iter()
            .filter_map(|key| {
                let name = self.names.get(key)?;
                let selected = |by: &RecordKey, flag: &str, value: String| {
                    ActivationCondition::Test(GuardTest::PriorSelection {
                        providers: vec![by.to_string()],
                        flag: flag.to_owned(),
                        value,
                    })
                };
                Some(if self.order_explorer.is_some() {
                    let value = crate::source_record::foundry_slug(name);
                    ActivationCondition::All(vec![
                        selected(owner, "order", value.clone()),
                        ActivationCondition::Not(Box::new(selected(provider, "order", value))),
                    ])
                } else {
                    selected(owner, "sin", name.to_ascii_lowercase())
                })
            })
            .collect::<Vec<_>>();
        if guards.len() == 1 {
            guards.pop()
        } else {
            Some(ActivationCondition::Any(guards))
        }
    }
}
