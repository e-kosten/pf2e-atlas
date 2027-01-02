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
                        .filter(|e| e.operation.picks().is_some())
                        .count()
                        == 1
            })
        {
            return Err(format!("Missing or ambiguous prior spell choice on {key}"));
        }
        if let Some(source) = &row.adapted_from
            && !rules.get(source).is_some_and(|prior| {
                row.kind == Kind::Adaptation
                    && prior.kind == Kind::Adaptation
                    && prior.adapted_from.is_none()
            })
        {
            return Err(format!(
                "Missing or ambiguous earlier alternate cantrip on {key}"
            ));
        }
    }
    let earlier: Vec<_> = rules
        .iter()
        .filter_map(|(key, row)| match &row.inherit {
            Some(Inherit::ExceptPrior(k)) => Some((key.clone(), k.clone())),
            _ => None,
        })
        .collect();
    for (key, owner) in earlier {
        let prior = rules
            .get(&owner)
            .filter(|p| {
                p.role == Some(Member::Focus(F::FocusChoice))
                    && p.resolved.spells.len() > 1
                    && p.inherit.is_none()
            })
            .ok_or_else(|| format!("Missing earlier focus choice on {key}"))?;
        let (spells, ranks, origin) = (
            prior.resolved.spells.clone(),
            prior.resolved.printed_ranks.clone(),
            prior.benefit_origin,
        );
        let row = rules
            .get_mut(&key)
            .ok_or_else(|| format!("Missing focus extension {key}"))?;
        if !row.resolved.spells.is_empty() || row.kind != Kind::Benefit {
            return Err(format!("Conflicting inherited focus choice on {key}"));
        }
        row.resolved.indirect = spells
            .iter()
            .map(|spell| (spell.clone(), vec![owner.clone()]))
            .collect();
        row.roles = vec![Member::Focus(F::FocusChoice); spells.len()];
        row.resolved.spells = spells;
        row.resolved.printed_ranks = ranks;
        row.benefit_origin = origin;
    }
    // Leaf and Cultivation both supply the same spell. The order, not
    // the destination spell, is the answer excluded on a later selection.
    let mut orders = BTreeMap::<RecordKey, Vec<RecordKey>>::new();
    for (key, order) in rules
        .iter()
        .filter(|(_, r)| r.kind == Kind::Roster && r.roles.contains(&Member::Focus(F::Order)))
    {
        if order.roles != [Member::Focus(F::Order)]
            || order.resolved.printed_ranks != [1]
            || order.resolved.spells.len() != 1
            || order.tradition != Some(SpellTradition::Primal)
            || key.pack().as_str() != "classfeatures"
        {
            return Err(format!("Invalid initial order spell on {key}"));
        }
        orders
            .entry(order.resolved.spells[0].clone())
            .or_default()
            .push(key.clone());
    }
    for (key, row) in rules
        .iter_mut()
        .filter(|(_, row)| matches!(row.inherit, Some(Inherit::Order(_))))
    {
        if row.kind != Kind::Benefit || !row.resolved.spells.is_empty() || orders.is_empty() {
            return Err(format!("Invalid order spell roster on {key}"));
        }
        row.resolved.indirect.clone_from(&orders);
        row.resolved.spells.extend(orders.keys().cloned());
        row.roles = vec![Member::Focus(F::Order); orders.len()];
        row.resolved.printed_ranks = vec![1; orders.len()];
    }
    // Access to a fixed curriculum does not grant the school’s own
    // spellbook picks, focus spells or additional slots.
    let dependencies: Vec<_> = rules
        .iter()
        .filter_map(|(key, row)| match &row.inherit {
            Some(Inherit::Curriculum(k)) => Some((key.clone(), k.clone())),
            _ => None,
        })
        .collect();
    for (owner, school) in dependencies {
        let curriculum = rules
            .get(&school)
            .filter(|s| s.kind == Kind::School && s.resolved.curriculum.len() == 10)
            .ok_or_else(|| format!("Missing curriculum on {owner}"))?
            .resolved
            .curriculum
            .clone();
        let row = rules
            .get_mut(&owner)
            .ok_or_else(|| format!("Missing provider {owner}"))?;
        if !row.resolved.spells.is_empty() {
            return Err(format!("Ambiguous curriculum on {owner}"));
        }
        for (rank, spells) in curriculum.into_iter().enumerate() {
            for spell in spells {
                if row
                    .resolved
                    .indirect
                    .insert(spell.clone(), vec![school.clone()])
                    .is_some()
                {
                    return Err(format!("Repeated curriculum member on {owner}"));
                }
                row.resolved.spells.push(spell);
                row.resolved.printed_ranks.push(rank as u8);
                row.roles.push(Member::Access(ListAccess::CurriculumAccess));
            }
        }
    }
    let keys: Vec<_> = rules
        .iter()
        .filter(|(_, row)| matches!(row.inherit, Some(Inherit::SchoolList { .. })))
        .map(|(key, _)| key.clone())
        .collect();
    for key in keys {
        let mut row = rules
            .remove(&key)
            .ok_or_else(|| format!("Missing roster {key}"))?;
        let Some(Inherit::SchoolList {
            source,
            include,
            schools,
        }) = &row.inherit
        else {
            return Err(format!("Missing roster source on {key}"));
        };
        let Some(&role @ Member::Innate(InnateUses::MythicInnateChoice { school_maximum })) =
            row.roles.first()
        else {
            return Err(format!("Missing roster terms on {key}"));
        };
        if row.roles.iter().any(|&r| r != role) || !(1..=9).contains(&school_maximum) {
            return Err(format!("Invalid roster terms on {key}"));
        }
        let branches = if source == &key {
            schools.clone()
        } else {
            let Some(Inherit::SchoolList {
                source: owner,
                schools: base,
                ..
            }) = rules.get(source).and_then(|r| r.inherit.as_ref())
            else {
                return Err(format!("Missing roster source {source}"));
            };
            if owner != source || !schools.is_empty() {
                return Err(format!("Conflicting roster source on {key}"));
            }
            base.clone()
        };
        let mut offered: BTreeMap<RecordKey, (u8, Vec<RecordKey>)> = BTreeMap::new();
        // Only the root refers to itself. Includes must be earlier,
        // narrower lists from the same series, so no cycle can be formed.
        for provider in (source != &key)
            .then_some(source)
            .into_iter()
            .chain(include)
        {
            let previous = rules.get(provider).filter(|r| {
                matches!(&r.inherit, Some(Inherit::SchoolList {source: root, ..}) if root == source)
                    && matches!(r.role, Some(Member::Innate(InnateUses::MythicInnateChoice {school_maximum: prior})) if prior < school_maximum)
            }).ok_or_else(|| format!("Invalid source {provider} on {key}"))?;
            for (target, rank) in previous
                .resolved
                .spells
                .iter()
                .zip(&previous.resolved.printed_ranks)
            {
                if !previous.resolved.indirect.contains_key(target)
                    && offered
                        .insert(target.clone(), (*rank, vec![provider.clone()]))
                        .is_some()
                {
                    return Err(format!("Repeated inherited choice {target} on {key}"));
                }
            }
        }
        if branches.is_empty() {
            return Err(format!("Missing schools on {source}"));
        }
        for provider in &branches {
            let school = rules
                .get(provider)
                .filter(|r| r.kind == Kind::Sin && r.resolved.curriculum.len() == 10)
                .ok_or_else(|| format!("Missing school {provider}"))?;
            for rank in 0..=school_maximum {
                for spell in &school.resolved.curriculum[usize::from(rank)] {
                    let (listed, witnesses) =
                        offered.entry(spell.clone()).or_insert((rank, Vec::new()));
                    if *listed != rank
                        || witnesses.contains(provider)
                        || witnesses.contains(source)
                        || row.resolved.spells.contains(spell)
                    {
                        return Err(format!(
                            "Ambiguous inherited rank or source for {spell} on {key}"
                        ));
                    }
                    witnesses.push(provider.clone());
                }
            }
        }
        if let Some(Inherit::SchoolList { schools, .. }) = &mut row.inherit {
            *schools = branches;
        }
        for (spell, (rank, witnesses)) in offered {
            row.resolved.indirect.insert(spell.clone(), witnesses);
            row.resolved.spells.push(spell);
            row.resolved.printed_ranks.push(rank);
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
        let witnesses = self.resolved.indirect.get(target)?;
        let (owner, order) = match self.inherit.as_ref()? {
            Inherit::ExceptPrior(owner) => {
                return Some(super::super::dependencies::excluded_pick(owner, target));
            }
            Inherit::Order(owner) => (owner, true),
            Inherit::SchoolList {
                source, schools, ..
            } if witnesses.iter().all(|k| schools.contains(k)) => (source, false),
            _ => return None,
        };
        let mut guards = witnesses
            .iter()
            .filter_map(|key| {
                let name = self.resolved.names.get(key)?;
                let selected = |by: &RecordKey, flag: &str, value: String| {
                    ActivationCondition::Test(GuardTest::PriorSelection {
                        providers: vec![by.to_string()],
                        flag: flag.to_owned(),
                        value,
                    })
                };
                Some(if order {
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
