//! Canonical class and ancestry membership, journal-backed archetype
//! catalogs and exact access paths. Bound comparisons precede paging.
use super::*;
use atlas_record::progression::AncestryFeatAccess;

impl SqliteIndexReader {
    /// Map admitted multiclass dedications to their class, never to a class
    /// merely because it shares feat access. This is the inverse of the
    /// class slot on a checked multiclass selector.
    pub fn multiclass_classes(
        &self,
        catalog: &BuildCatalog,
        dedications: &BTreeSet<RecordKey>,
    ) -> Result<BTreeMap<RecordKey, RecordKey>, IndexError> {
        let Some(packs) = self.family_pack_policy()? else {
            return Ok(BTreeMap::new());
        };
        let source = admitted_pack("s", "?1");
        let class = admitted_pack("c", "?1");
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(&format!(
            "SELECT DISTINCT json_extract(e.mechanism_json,'$.dedication'),c.key
             FROM progression_edges e JOIN records s ON e.source_record_id=s.record_id
             JOIN records c ON e.target_record_id=c.record_id
             JOIN record_progression p ON p.record_id=c.record_id AND p.part=0
             WHERE e.kind='feat_access' AND json_extract(e.mechanism_json,'$.kind')='multiclass_pool'
               AND p.advancement_json IS NOT NULL AND {source} AND {class}"
        ))?;
        let mut rows = stmt.query([packs])?;
        let mut pairs = BTreeMap::<RecordKey, BTreeSet<RecordKey>>::new();
        while let Some(row) = rows.next()? {
            let dedication = indexed_key(row.get(0)?)?;
            if dedications.contains(&dedication) {
                pairs
                    .entry(dedication)
                    .or_default()
                    .insert(indexed_key(row.get(1)?)?);
            }
        }
        // Kineticist uses Through the Gate instead of a multiclass selector.
        // Both sides have their own checked kinetic gate declaration.
        for route in catalog.routes.iter().filter(|r| {
            r.decision.choice == Some(BuildChoice::Gate)
                && r.decision.mode == Terms::Reduced
                && dedications.contains(&r.provider)
        }) {
            for class in catalog.routes.iter().filter(|c| {
                c.provider.pack().as_str() == "classes"
                    && c.decision.choice == Some(BuildChoice::Gate)
                    && c.decision.mode == Terms::Standard
                    && c.decision.via.is_some()
            }) {
                pairs
                    .entry(route.provider.clone())
                    .or_default()
                    .insert(class.provider.clone());
            }
        }
        Ok(pairs
            .into_iter()
            .filter(|(_, classes)| classes.len() == 1)
            .filter_map(|(key, mut classes)| Some((key, classes.pop_first()?)))
            .collect())
    }
}

impl Builder<'_> {
    pub(super) fn classes(&mut self) -> Result<(), IndexError> {
        let policy = admitted_pack("r", "?1");
        self.reader.count_statement();
        let mut stmt=self.reader.native()?.prepare_cached(&format!(
            "SELECT r.key,json_extract(p.advancement_json,'$.slug') FROM record_progression p
             JOIN records r USING(record_id) WHERE p.part=0 AND p.advancement_json IS NOT NULL AND {policy} ORDER BY r.key"))?;
        let mut rows = stmt.query([self.packs])?;
        while let Some(row) = rows.next()? {
            let provider = indexed_key(row.get(0)?)?;
            self.classes.insert(row.get(1)?, provider.clone());
            let key = PoolKey::Class(provider.clone());
            if self.scope.wants(&key) {
                self.result
                    .pools
                    .entry(key)
                    .or_default()
                    .offers
                    .push(PoolOffer::new(provider, PoolSource::Native));
            }
        }
        let requested: Vec<_> = self
            .classes
            .values()
            .filter(|c| self.scope.wants(&PoolKey::Class((*c).clone())))
            .collect();
        if requested.is_empty() {
            return Ok(());
        }
        let requested = serde_json::to_string(&requested)?;
        let roots = serde_json::to_string(&self.scope.records)?;
        // Drive the inverse scan from the handful of requested roots. Use
        // the same verified class slugs and root feat predicate either way.
        let class_members = if self.scope.records.is_some() {
            let feat_pack = admitted_pack("f", "?1");
            let class_feat = class_feat_sql("f");
            format!(
                "SELECT cl.record_id AS class_id,f.record_id AS feat_id,f.key AS feat_key,f.level
                 FROM json_each(?3) k CROSS JOIN records f ON f.key=k.value
                 CROSS JOIN trait_members t ON t.record_key=f.key AND t.owners_json='[]'
                 JOIN record_progression h ON h.part=0 AND h.advancement_json IS NOT NULL
                    AND t.value=json_extract(h.advancement_json,'$.slug')
                 JOIN records cl ON cl.record_id=h.record_id
                 WHERE {feat_pack} AND {class_feat}"
            )
        } else {
            class_feat_membership_sql("?1")
        };
        let selector = multiclass_selector_sql("e.mechanism_json", "e.source_record_id");
        let sources = admitted_pack("s", "?1");
        // The LEFT join preserves checked selectors with an empty result.
        let sql=format!("WITH class_feats AS MATERIALIZED (
               {class_members} AND cl.key IN (SELECT value FROM json_each(?2))
             ), offers AS (
               SELECT e.source_record_id,e.target_record_id,e.field_path,e.mechanism_json
               FROM progression_edges e JOIN records s ON s.record_id=e.source_record_id
               WHERE e.kind='feat_access' AND json_extract(e.mechanism_json,'$.kind')='multiclass_pool'
                 AND {sources}
             )
             SELECT cl.key,f.feat_key,NULL,NULL,NULL FROM class_feats f JOIN records cl ON cl.record_id=f.class_id
             UNION ALL
             SELECT cl.key,f.feat_key,s.key,e.field_path,e.mechanism_json
             FROM offers e JOIN records s ON s.record_id=e.source_record_id JOIN records cl ON cl.record_id=e.target_record_id
             LEFT JOIN class_feats f ON f.class_id=e.target_record_id AND {selector}
             WHERE cl.key IN (SELECT value FROM json_each(?2))
               AND (SELECT count(*) FROM offers other WHERE other.source_record_id=e.source_record_id)=1
             ORDER BY 1,3,2");
        self.reader.count_statement();
        let mut stmt = self.reader.native()?.prepare_cached(&sql)?;
        let mut rows = stmt.query(params_from_iter(
            [self.packs, &requested]
                .into_iter()
                .chain(self.scope.records.map(|_| roots.as_str())),
        ))?;
        while let Some(row) = rows.next()? {
            let key = PoolKey::Class(indexed_key(row.get(0)?)?);
            let pool = self.result.pools.get_mut(&key).expect("verified class");
            let member = row
                .get::<_, Option<String>>(1)?
                .map(indexed_key)
                .transpose()?;
            let Some(provider) = row
                .get::<_, Option<String>>(2)?
                .map(indexed_key)
                .transpose()?
            else {
                if let Some(member) = member {
                    pool.members.insert(member);
                }
                continue;
            };
            if pool
                .offers
                .last()
                .is_none_or(|last| last.provider != provider)
            {
                let source = SourceContentLocator {
                    record: provider.clone(),
                    owners: vec![],
                    field: row.get(3)?,
                };
                let mechanism: AccessMechanism = serde_json::from_str(&row.get::<_, String>(4)?)?;
                let target = indexed_key(row.get(0)?)?;
                let locator = serde_json::to_string(&(&provider, &target, &source.field))?;
                let occurrence_id =
                    crate::feat_access::AccessIds::default().next(&locator, &mechanism)?;
                let mut offer = PoolOffer::new(
                    provider,
                    PoolSource::Selector {
                        source: source.clone(),
                        mechanism: Box::new(mechanism.clone()),
                    },
                );
                offer.selector = Some(IndexedFeatAccess {
                    occurrence_id,
                    fact: FeatAccess {
                        source,
                        target,
                        mechanism,
                    },
                });
                pool.offers.push(offer);
            }
            if let Some(member) = member {
                pool.offers
                    .last_mut()
                    .expect("verified selector")
                    .members
                    .insert(member);
            }
        }
        Ok(())
    }

    pub(super) fn ancestry(&mut self) -> Result<(), IndexError> {
        let native = native_ancestry_definitions("?1");
        let policy = admitted_pack("r", "?1");
        let sql=format!("WITH {native}
              SELECT a.ancestry_key,a.trait,a.heritage_key,r.rarity,r.size,
                 EXISTS(SELECT 1 FROM trait_members t WHERE t.record_key=r.key AND t.value='humanoid' AND t.owners_json='[]' AND t.lookup_member=1)
              FROM ancestry_traits a JOIN records r ON r.record_id=a.source ORDER BY a.ancestry_key");
        self.reader.count_statement();
        let mut stmt = self.reader.native()?.prepare_cached(&sql)?;
        let mut rows = stmt.query([self.packs])?;
        while let Some(row) = rows.next()? {
            let owner = indexed_key(row.get(0)?)?;
            let slug = row.get::<_, String>(1)?;
            self.ancestries.insert(slug.clone(), owner.clone());
            let key = PoolKey::Ancestry(slug);
            if !self.scope.wants(&key) {
                continue;
            }
            let mut offer = PoolOffer::new(owner.clone(), PoolSource::Native);
            let heritage = indexed_key(row.get(2)?)?;
            offer.ancestry = Some((row.get(1)?, heritage.clone()));
            let pool = self.result.pools.entry(key).or_default();
            pool.native_evidence = Some(heritage);
            pool.offers.push(offer);
            let rarity = row.get::<_, Option<String>>(3)?;
            let size = row.get::<_, Option<String>>(4)?;
            let humanoid = row.get(5)?;
            for route in &self.catalog.routes {
                if route.decision.choice == Some(BuildChoice::Ancestry)
                    && route.provider != owner
                    && (self.catalog.deferred.contains(&route.provider)
                        || route.candidates.contains(&owner))
                    && super::super::choices::allows_ancestry(
                        route.decision.mode,
                        rarity.as_deref(),
                        size.as_deref(),
                        humanoid,
                    )
                {
                    pool.offers.push(PoolOffer::new(
                        route.provider.clone(),
                        PoolSource::Decision(route.decision.clone()),
                    ));
                }
            }
        }
        // A named trait can be verified independently of whether this
        // particular heritage actually grants the matching feat list.
        self.reader.count_statement();
        let mut stmt=self.reader.native()?.prepare_cached(&format!(
            "SELECT r.key,p.ancestry_access_json,
                CASE WHEN h.versatile=1 AND json_extract(p.membership_json,'$.selector.kind')='heritage_trait'
                     THEN json_extract(p.membership_json,'$.selector.slug') END
             FROM heritage_projection h JOIN records r ON r.record_id=h.root_record_id
             JOIN record_progression p ON p.record_id=h.root_record_id AND p.part=0
             WHERE {policy} ORDER BY r.key"))?;
        let mut rows = stmt.query([self.packs])?;
        while let Some(row) = rows.next()? {
            if let Some(slug) = row.get::<_, Option<String>>(2)? {
                let key = PoolKey::Ancestry(slug);
                if self.scope.wants(&key) {
                    self.result.pools.entry(key).or_default();
                }
            }
            let Some(json) = row.get::<_, Option<String>>(1)? else {
                continue;
            };
            let owner = indexed_key(row.get(0)?)?;
            for access in serde_json::from_str::<Vec<AncestryFeatAccess>>(&json)? {
                let key = PoolKey::Ancestry(access.trait_key.clone());
                if self.scope.wants(&key) && access.locator.record == owner {
                    let mut offer =
                        PoolOffer::new(owner.clone(), PoolSource::Heritage(access.locator));
                    offer.ancestry = Some((access.trait_key, owner.clone()));
                    self.result.pools.entry(key).or_default().offers.push(offer);
                }
            }
        }
        let traits: Vec<_> = self
            .result
            .pools
            .keys()
            .filter_map(|k| match k {
                PoolKey::Ancestry(t) => Some(t),
                _ => None,
            })
            .collect();
        let ancestry_feat = ancestry_feat_sql("r");
        let from = if self.scope.records.is_some() {
            "json_each(?3) k CROSS JOIN records r ON r.key=k.value
             CROSS JOIN trait_members t ON t.record_key=r.key AND t.value IN (SELECT value FROM json_each(?2))"
        } else {
            "json_each(?2) k CROSS JOIN trait_members t ON t.value=k.value CROSS JOIN records r ON r.key=t.record_key"
        };
        let params = serde_json::to_string(&traits)?;
        let roots = serde_json::to_string(&self.scope.records)?;
        let sql = format!(
            "SELECT t.value,r.key FROM {from} WHERE t.owners_json='[]'
             AND t.lookup_member=1 AND {ancestry_feat} AND {policy}"
        );
        self.reader.count_statement();
        let mut stmt = self.reader.native()?.prepare_cached(&sql)?;
        let mut rows = stmt.query(params_from_iter(
            [self.packs, &params]
                .into_iter()
                .chain(self.scope.records.map(|_| roots.as_str())),
        ))?;
        while let Some(row) = rows.next()? {
            let key = PoolKey::Ancestry(row.get(0)?);
            self.result
                .pools
                .entry(key)
                .or_default()
                .members
                .insert(indexed_key(row.get(1)?)?);
        }
        if !self.scope.has(|k| matches!(k, PoolKey::Heritages(_))) {
            return Ok(());
        }
        self.reader.count_statement();
        let mut stmt=self.reader.native()?.prepare_cached(&format!(
            "WITH {native} SELECT r.key,c.heritage_key FROM heritage_choices c JOIN records r ON r.record_id=c.source ORDER BY r.key"))?;
        let mut rows = stmt.query([self.packs])?;
        while let Some(row) = rows.next()? {
            let provider = indexed_key(row.get(0)?)?;
            let key = PoolKey::Heritages(provider.clone());
            if !self.scope.wants(&key) {
                continue;
            }
            let pool = self.result.pools.entry(key).or_default();
            if pool.offers.is_empty() {
                let mut offer = PoolOffer::new(provider, PoolSource::Native);
                offer.heritage_choice = true;
                pool.offers.push(offer);
            }
            let member = indexed_key(row.get(1)?)?;
            if self.scope.includes(&member) {
                pool.members.insert(member);
            }
        }
        Ok(())
    }

    pub(super) fn archetypes(&mut self) -> Result<(), IndexError> {
        let authority = "json_extract(e.mechanism_json,'$.kind')='archetype_feat'";
        let policy = format!(
            "{authority} AND {} AND {}",
            admitted_pack("s", "?1"),
            admitted_pack("t", "?1")
        );
        let (limit, values) = if let Some(roots) = self.scope.records {
            (" AND (e.source_record_id IN (SELECT r.record_id FROM json_each(?2) k JOIN records r ON r.key=k.value)
                OR e.target_record_id IN (SELECT r.record_id FROM json_each(?2) k JOIN records r ON r.key=k.value))",serde_json::to_string(roots)?)
        } else if let Some(keys) = self.scope.pools {
            let ids: Vec<_> = keys
                .iter()
                .filter_map(|k| match k {
                    PoolKey::Archetype(owner) => Some(owner),
                    _ => None,
                })
                .collect();
            (
                " AND e.source_record_id IN (SELECT r.record_id FROM json_each(?2) k JOIN records r ON r.key=k.value)",
                serde_json::to_string(&ids)?,
            )
        } else {
            (" AND ?2 IS NOT NULL", String::new())
        };
        self.reader.count_statement();
        let offers = crate::feat_access::read(
            self.reader.native()?,
            &format!("{policy}{limit}"),
            &[&self.packs, &values],
        )?;
        for offer in offers {
            let provider = offer.fact.source.record.clone();
            let key = PoolKey::Archetype(provider.clone());
            let pool = self.result.pools.entry(key).or_default();
            if pool.offers.is_empty() {
                pool.offers
                    .push(PoolOffer::new(provider, PoolSource::Archetype))
            }
            let member = &offer.fact.target;
            if self.scope.includes(member) {
                pool.members.insert(member.clone());
                pool.offers[0]
                    .witnesses
                    .entry(member.clone())
                    .or_default()
                    .push(offer);
            }
        }
        Ok(())
    }
}
