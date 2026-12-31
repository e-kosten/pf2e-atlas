//! Compose a named allowance from verified rosters. Each extension keeps
//! its own pick, even where its candidate set reuses the previous list.
use super::*;

pub(super) fn expand(rules: &mut BTreeMap<RecordKey, SourceRule>) -> Result<(), String> {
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
        let source = row.roster_source.as_ref().unwrap();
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
    pub(super) fn inherited_condition(&self, target: &RecordKey) -> Option<ActivationCondition> {
        let owner = self.roster_source.as_ref()?;
        let witnesses = self.indirect.get(target)?;
        if witnesses
            .iter()
            .any(|provider| !self.allowed_schools.contains(provider))
        {
            return None;
        }
        let mut guards = witnesses
            .iter()
            .filter_map(|key| {
                let value = source(key)?.name.to_ascii_lowercase();
                Some(ActivationCondition::Test(GuardTest::PriorSelection {
                    providers: vec![owner.to_string()],
                    flag: "sin".to_owned(),
                    value,
                }))
            })
            .collect::<Vec<_>>();
        if guards.len() == 1 {
            guards.pop()
        } else {
            Some(ActivationCondition::Any(guards))
        }
    }
}
