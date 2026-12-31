//! Only independently defined categories get collections. The other
//! class prompts, fixed awards, specializations and literal alternatives
//! retain the direct choice or grant as their authority.
use super::*;

fn collection(choice: BuildChoice) -> bool {
    matches!(
        choice,
        BuildChoice::Deity
            | BuildChoice::Tactics
            | BuildChoice::Lesson
            | BuildChoice::SpellcastingArchetype
    )
}

impl Builder<'_> {
    fn local_pool(&self, terms: Terms) -> Option<PoolKey> {
        use Terms::*;
        let class = |slug: &str| self.classes.get(slug).cloned().map(PoolKey::Class);
        let heritage = |slug: &str| self.ancestries.get(slug).cloned().map(PoolKey::Heritages);
        Some(match terms {
            General | AdvancedGeneral | Officer => PoolKey::General,
            Skill => PoolKey::Skill,
            Multiclass => PoolKey::MulticlassDedication,
            Dedication => PoolKey::Dedication,
            Lineage => PoolKey::Lineage("nephilim".into()),
            Goblin => PoolKey::Ancestry("goblin".into()),
            Oread => PoolKey::Ancestry("oread".into()),
            Kashrishi => PoolKey::Ancestry("kashrishi".into()),
            Surki => heritage("surki")?,
            GoblinHeritage => heritage("goblin")?,
            Wizard => class("wizard")?,
            Fury | InstinctAbility => class("barbarian")?,
            Synergy => class("summoner")?,
            Monk => class("monk")?,
            Kinetic => class("kineticist")?,
            Spellshape => PoolKey::Spellshape(self.classes.get("wizard")?.clone()),
            Evolution => PoolKey::Evolution,
            Armor => PoolKey::Armor,
            AirImpulse => PoolKey::Impulse("air".into()),
            WaterImpulse => PoolKey::Impulse("water".into()),
            EarthImpulse => PoolKey::Impulse("earth".into()),
            WoodImpulse => PoolKey::Impulse("wood".into()),
            MetalImpulse => PoolKey::Impulse("metal".into()),
            FireImpulse => PoolKey::Impulse("fire".into()),
            _ => return None,
        })
    }

    pub(super) fn facets(&mut self, slot_roles: bool) -> Result<(), IndexError> {
        for (member, data) in self.catalog.members.iter() {
            if !self.scope.includes(member) {
                continue;
            }
            for &choice in &data.families {
                let key = PoolKey::Decision(choice);
                if collection(choice) && self.scope.wants(&key) {
                    self.result
                        .pools
                        .entry(key)
                        .or_default()
                        .members
                        .insert(member.clone());
                }
            }
            if data.armor_modification && self.scope.wants(&PoolKey::Armor) {
                self.result
                    .pools
                    .entry(PoolKey::Armor)
                    .or_default()
                    .members
                    .insert(member.clone());
            }
        }
        for key in [
            PoolKey::General,
            PoolKey::Skill,
            PoolKey::Dedication,
            PoolKey::MulticlassDedication,
            PoolKey::Evolution,
        ] {
            if self.scope.wants(&key) {
                self.result.pools.entry(key).or_default();
            }
        }
        if !self.scope.has(|k| {
            matches!(
                k,
                PoolKey::General
                    | PoolKey::Skill
                    | PoolKey::Dedication
                    | PoolKey::MulticlassDedication
                    | PoolKey::Impulse(_)
                    | PoolKey::Lineage(_)
                    | PoolKey::Spellshape(_)
                    | PoolKey::Evolution
            )
        }) && !self.catalog.routes.iter().any(|r| {
            r.decision.choice.is_none()
                && self.catalog.deferred.contains(&r.provider)
                && self
                    .local_pool(r.decision.mode)
                    .is_some_and(|k| self.scope.wants(&k))
        }) {
            return Ok(());
        }
        let focus = if self.scope.records.is_some() {
            "AND t.record_key IN (SELECT value FROM json_each(?2))"
        } else {
            ""
        };
        let sql = if slot_roles {
            super::super::choices::slot_roles_sql()
        } else {
            super::super::choices::local_domains_sql(focus, true)
        };
        let roots = serde_json::to_string(&self.scope.records)?;
        self.reader.count_statement();
        let mut stmt = self.reader.native()?.prepare_cached(&sql)?;
        let mut rows = stmt.query(params_from_iter(
            std::iter::once(self.packs).chain(self.scope.records.map(|_| roots.as_str())),
        ))?;
        while let Some(row) = rows.next()? {
            let family = row.get::<_, String>(3)?;
            let member = indexed_key(row.get(0)?)?;
            let key = match family.as_str() {
                "officer" => Some(PoolKey::General),
                "skill" => Some(PoolKey::Skill),
                "dedication" => Some(PoolKey::Dedication),
                "multiclass" => Some(PoolKey::MulticlassDedication),
                "lineage" => Some(PoolKey::Lineage("nephilim".into())),
                "all_spellshape" => self.classes.get("wizard").cloned().map(PoolKey::Spellshape),
                "all_evolution" => Some(PoolKey::Evolution),
                s => s
                    .strip_prefix("impulse_")
                    .map(|e| PoolKey::Impulse(e.into())),
            };
            if let Some(key) = key
                && self.scope.wants(&key)
            {
                self.result
                    .pools
                    .entry(key)
                    .or_default()
                    .members
                    .insert(member.clone());
            }
            if self.scope.records.is_none() && !self.catalog.deferred.is_empty() {
                self.local.entry(family).or_default().insert(member);
            }
        }
        Ok(())
    }
    pub(super) fn decisions(&mut self) -> Result<(), IndexError> {
        for route in &self.catalog.routes {
            let key = match route.decision.choice {
                Some(choice) if collection(choice) => PoolKey::Decision(choice),
                Some(_) => continue,
                None => match self.local_pool(route.decision.mode) {
                    Some(key) => key,
                    None => continue,
                },
            };
            if !self.scope.wants(&key) || !self.scope.includes(&route.provider) {
                continue;
            }
            if self.catalog.routes.iter().any(|origin| {
                origin.decision.via.as_ref() == Some(&route.provider)
                    && origin.provider.pack().as_str() == "classes"
                    && origin.decision.choice == route.decision.choice
            }) {
                continue;
            }
            let pool = self.result.pools.entry(key).or_default();
            let mut offer = PoolOffer::new(
                route.provider.clone(),
                PoolSource::Decision(route.decision.clone()),
            );
            let label = serde_json::to_value(route.decision.mode)?;
            let candidates = if route.decision.choice.is_none()
                && self.catalog.deferred.contains(&route.provider)
            {
                self.local
                    .get(label.as_str().unwrap_or_default())
                    .unwrap_or(&route.candidates)
            } else {
                &route.candidates
            };
            offer.members = pool
                .members
                .intersection(candidates)
                .filter(|k| *k != &route.provider)
                .cloned()
                .collect();
            pool.offers.push(offer);
        }
        self.bind_catalog_members();
        Ok(())
    }

    pub(super) fn bind_catalog_members(&mut self) {
        for pool in self.result.pools.values_mut() {
            for offer in &mut pool.offers {
                if matches!(
                    offer.source,
                    PoolSource::Native | PoolSource::Heritage(_) | PoolSource::Archetype
                ) || matches!(&offer.source,PoolSource::Decision(d) if d.choice==Some(BuildChoice::Ancestry))
                {
                    offer.grant_catalog(&pool.members);
                }
            }
        }
    }
}
