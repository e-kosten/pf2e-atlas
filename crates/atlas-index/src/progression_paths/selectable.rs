//! Compile reviewed selectors against root facts at read time. Reuse this
//! relation for bidirectional navigation, Search, availability and List paging.
use super::*;
use crate::progression_grants::SelectionPools;
use atlas_record::progression::access::selectable::{self, Pool};

impl SqliteIndexReader {
    fn checked_pools(&self) -> Result<&SelectionPools, IndexError> {
        let cache = &self.progression_grants.selections;
        if let Some(rows) = cache.get() {
            return Ok(rows);
        }
        let keys = selectable::providers()
            .map(|s| indexed_key(s.to_owned()))
            .collect::<Result<Vec<_>, _>>()?;
        let mut pools = Vec::new();
        for record in self.read_source_records(&keys)? {
            if self.progression_pack_applies(record.key())
                && let Some((pool, level)) = selectable::checked(&record)
            {
                pools.push((record.key().clone(), pool, level));
            }
        }
        // The second pick modifies Combat Flexibility and depends on its
        // daily duration and first-pick rules. Never infer those in isolation.
        if pools
            .iter()
            .any(|(_, pool, _)| *pool == Pool::CombatFlexibility)
        {
            if let Some((key, _, level)) = pools
                .iter()
                .find(|(_, pool, _)| *pool == Pool::ImprovedFlexibilityFirst)
            {
                pools.push((key.clone(), Pool::ImprovedFlexibilitySecond, *level));
            }
        } else {
            pools.retain(|(_, pool, _)| *pool != Pool::ImprovedFlexibilityFirst);
        }
        Ok(cache.get_or_init(|| pools))
    }

    // Limit snapshot reads to candidates with no positive indexed trait.
    // The universal tag lives on the feat, outside the root trait index.
    fn paragon_members(&self) -> Result<&str, IndexError> {
        let cache = &self.progression_grants.paragon_members;
        if let Some(value) = cache.get() {
            return Ok(value);
        }
        let Some(context) = &self.context().reference_preparation else {
            return Ok("[]");
        };
        let systems = serde_json::to_string(&context.pack_systems)?;
        let heritage_sql = format!(
            "SELECT r.key FROM heritage_projection h JOIN records r ON r.record_id=h.root_record_id
             WHERE h.versatile=1 AND r.source_type='heritage' AND {}",
            admitted_pack("r", "?1")
        );
        self.count_statement();
        let heritage_keys = self
            .native()?
            .prepare_cached(&heritage_sql)?
            .query_map([&systems], |row| row.get::<_, String>(0))?
            .map(|key| indexed_key(key?))
            .collect::<Result<Vec<_>, _>>()?;
        let mut traits = Vec::new();
        for chunk in heritage_keys.chunks(256) {
            traits.extend(
                self.read_source_records(chunk)?
                    .iter()
                    .filter_map(selectable::heritage_trait),
            );
        }
        let sql=format!("WITH {}, applicable AS (
          SELECT trait FROM ancestry_traits UNION SELECT 'ancestry' UNION
          SELECT value FROM json_each(?2)
        )
        SELECT f.key, EXISTS(SELECT 1 FROM trait_members t WHERE t.record_key=f.key AND t.owners_json='[]'
           AND t.lookup_member=1 AND t.value IN (SELECT trait FROM applicable))
        FROM records f WHERE f.document_kind='Item' AND {} AND f.level=1 AND {}",
         native_ancestry_definitions("?1"),ancestry_feat_sql("f"),admitted_pack("f","?1"));
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(&sql)?;
        let mut rows = stmt.query([systems, serde_json::to_string(&traits)?])?;
        let mut matched = Vec::<String>::new();
        let mut unchecked = Vec::new();
        while let Some(row) = rows.next()? {
            if row.get::<_, bool>(1)? {
                matched.push(row.get(0)?)
            } else {
                unchecked.push(indexed_key(row.get(0)?)?)
            }
        }
        for chunk in unchecked.chunks(256) {
            for source in self.read_source_records(chunk)? {
                if selectable::universal(&source) {
                    matched.push(source.key().to_string())
                }
            }
        }
        let json = serde_json::to_string(&matched)?;
        Ok(cache.get_or_init(|| json))
    }

    // Slugs live in the checked snapshots. Limit admission to class pool
    // candidates before reading them, and to one target on reverse lookups.
    fn ambition_members(&self, target: Option<&RecordKey>) -> Result<String, IndexError> {
        let cache = &self.progression_grants.ambition_members;
        if let Some(value) = cache.get() {
            return Ok(value.clone());
        }
        let Some(context) = &self.context().reference_preparation else {
            return Ok("[]".into());
        };
        let mut params = vec![Value::Text(serde_json::to_string(&context.pack_systems)?)];
        let classes = class_feat_membership_sql("?1", &mut params)?;
        let scope = target.map_or(String::new(), |key| {
            format!(
                "AND feat_key={}",
                parameter(&mut params, key.to_string().into())
            )
        });
        let sql = format!("SELECT DISTINCT feat_key FROM ({classes}) WHERE level=1 {scope}");
        self.count_statement();
        let keys = self
            .native()?
            .prepare_cached(&sql)?
            .query_map(params_from_iter(params), |row| row.get::<_, String>(0))?
            .map(|key| indexed_key(key?))
            .collect::<Result<Vec<_>, _>>()?;
        let mut matched = Vec::new();
        for batch in keys.chunks(256) {
            for source in self.read_source_records(batch)? {
                if selectable::allowed_by_ambition_slug(&source) {
                    matched.push(source.key().to_string());
                }
            }
        }
        let json = serde_json::to_string(&matched)?;
        if target.is_none() {
            cache.get_or_init(|| json.clone());
        }
        Ok(json)
    }

    pub(crate) fn selection_sql(
        &self,
        packs: &str,
        endpoint: Option<(&RecordKey, SourceRelationshipDirection)>,
        parameters: &mut Vec<Value>,
    ) -> Result<Option<String>, IndexError> {
        let outgoing =
            endpoint.filter(|(_, direction)| *direction == SourceRelationshipDirection::Outgoing);
        if let Some((key, _)) = outgoing
            && !selectable::providers().any(|s| s == key.to_string())
        {
            return Ok(None);
        }
        let mut branches = Vec::new();
        for (key, pool, level) in self.checked_pools()? {
            if outgoing.is_some_and(|(owner, _)| owner != key) {
                continue;
            }
            let source = parameter(parameters, key.to_string().into());
            let evidence = SourceContentLocator {
                record: key.clone(),
                owners: Vec::new(),
                field: pool.field().into(),
            };
            let locator = parameter(parameters, serde_json::to_string(&evidence)?.into());
            let fact = AccessMechanism::Selectable {
                level: *level,
                pool: *pool,
            };
            let mechanism = parameter(parameters, serde_json::to_string(&fact)?.into());
            let target = endpoint.and_then(|(key, direction)| {
                (direction == SourceRelationshipDirection::Incoming).then_some(key)
            });
            let predicate = predicate(self, *pool, packs, target, parameters)?;
            let admitted = admitted_pack("f", packs);
            let kind = if *pool == Pool::ElfAtavism {
                "heritage"
            } else {
                "feat"
            };
            let limit = pool.maximum_level().map_or(String::new(), |maximum| {
                format!(
                    "AND f.level_state='value' AND typeof(f.level)='integer' AND f.level BETWEEN 1 AND {maximum}"
                )
            });
            // Adopted Ancestry unlocks a pool. Its own level is not an offer
            // to take every member at that level.
            let offer = if *pool == Pool::AdoptedAncestry {
                "NULL".to_owned()
            } else {
                level.to_string()
            };
            branches.push(format!(
              "SELECT p.record_id AS source,f.record_id AS target,'selectable' AS kind,
                  'choice:'||json_extract({mechanism},'$.pool') AS witness,{offer} AS level,f.level AS feat_level,
                  NULL AS selector_level,{locator} AS evidence,NULL AS occurrence_path,
                  {mechanism} AS mechanism,NULL AS ancestry_trait,f.record_id AS authored_target
               FROM records p JOIN records f ON f.record_id<>p.record_id
               WHERE p.key={source} AND f.document_kind='Item' AND f.source_type='{kind}'
                 AND {admitted} {limit} AND ({predicate})"
            ));
        }
        Ok((!branches.is_empty()).then(|| branches.join(" UNION ALL ")))
    }

    pub fn selection_pool_page(
        &self,
        key: &RecordKey,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<Vec<IndexedFeatAccess>>, IndexError> {
        let requested = query_limit(limit)?;
        let empty = || page(Vec::new(), limit);
        if !self.progression_pack_applies(key)
            || !selectable::providers().any(|s| s == key.to_string())
        {
            return Ok(empty());
        }
        let Some(context) = &self.context().reference_preparation else {
            return Ok(empty());
        };
        let mut parameters = Vec::new();
        let packs = parameter(
            &mut parameters,
            serde_json::to_string(&context.pack_systems)?.into(),
        );
        let Some(edges) = self.selection_sql(
            &packs,
            Some((key, SourceRelationshipDirection::Outgoing)),
            &mut parameters,
        )?
        else {
            return Ok(empty());
        };
        let requested = parameter(&mut parameters, (requested as i64).into());
        let offset = parameter(
            &mut parameters,
            i64::try_from(offset)
                .map_err(|_| IndexError::Invalid("invalid selection offset".into()))?
                .into(),
        );
        let sql = format!(
            "WITH edges AS MATERIALIZED ({edges}),
             targets AS (SELECT DISTINCT f.record_id,f.key,f.level,f.name_lookup_key FROM edges e JOIN records f ON f.record_id=e.target
                ORDER BY f.level IS NULL,f.level,f.name_lookup_key,f.key LIMIT {requested} OFFSET {offset})
             SELECT t.key,e.witness,e.evidence,e.mechanism FROM targets t JOIN edges e ON e.target=t.record_id
             ORDER BY t.level IS NULL,t.level,t.name_lookup_key,t.key,e.witness");
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(&sql)?;
        let mut rows = statement.query(params_from_iter(parameters))?;
        let mut entries: Vec<Vec<IndexedFeatAccess>> = Vec::new();
        while let Some(row) = rows.next()? {
            let target = indexed_key(row.get(0)?)?;
            let route = IndexedFeatAccess {
                occurrence_id: row.get(1)?,
                fact: FeatAccess {
                    target,
                    source: serde_json::from_str(&row.get::<_, String>(2)?)?,
                    mechanism: serde_json::from_str(&row.get::<_, String>(3)?)?,
                },
            };
            if let Some(group) = entries
                .last_mut()
                .filter(|group| group[0].fact.target == route.fact.target)
            {
                group.push(route);
            } else {
                entries.push(vec![route]);
            }
        }
        Ok(page(entries, limit))
    }
}

fn predicate(
    reader: &SqliteIndexReader,
    pool: Pool,
    packs: &str,
    target: Option<&RecordKey>,
    parameters: &mut Vec<Value>,
) -> Result<String, IndexError> {
    use Pool::*;
    let has = |name: &str| {
        format!(
            "EXISTS(SELECT 1 FROM trait_members t WHERE t.record_key=f.key AND t.owners_json='[]' AND t.lookup_member=1 AND t.value='{name}')"
        )
    };
    Ok(match pool {
        GeneralTraining => has("general"),
        Multitalented => format!(
            "f.level=2 AND EXISTS(SELECT 1 FROM ability_projection a WHERE a.root_record_id=f.record_id AND a.category='class') AND {} AND {}",
            has("multiclass"),
            has("dedication")
        ),
        NaturalAmbition => format!(
            "f.key IN (SELECT value FROM json_each({}))",
            parameter(parameters, reader.ambition_members(target)?.into()),
        ),
        AncestralParagon => format!(
            "f.key IN (SELECT value FROM json_each({})) AND f.traits_state='value' AND NOT {}",
            parameter(parameters, reader.paragon_members()?.to_owned().into()),
            has("lineage")
        ),
        AdoptedAncestry => format!(
            "f.record_id IN (WITH {} SELECT target FROM native_ancestry_feats)",
            native_ancestry_definitions(packs)
        ),
        ElfAtavism => format!(
            "f.record_id IN (WITH {} SELECT target FROM heritage_choices WHERE slug='elf')",
            native_ancestry_definitions(packs)
        ),
        CombatFlexibility | ImprovedFlexibilityFirst | ImprovedFlexibilitySecond => {
            format!("{} AND {}", class_feat_sql("f"), has("fighter"))
        }
    })
}
