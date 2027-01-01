//! Prepare the small set of reviewed selectors once. Evaluate their bounded
//! domains against indexed candidates in either direction, including paging.
use super::*;
use atlas_record::progression::decisions::{self, Decision, Decisions, Member};
use atlas_record::{
    progression::RuleInputs,
    progression::access::selectable::{self, Pool},
};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct SelectorTerms {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) spell: Option<atlas_record::progression::SpellSelector>,
    pub(super) source: SourceContentLocator,
    pub(super) slots: Vec<AccessMechanism>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) decisions: Vec<Decision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) member: Option<Member>,
}

#[derive(Default)]
pub(crate) struct SelectorPreparation {
    pub(crate) decisions: Decisions,
    checked: BTreeMap<RecordKey, (Pool, u8)>,
}

impl SelectorTerms {
    // One declaration may provide distinct slots. Multiple picks or
    // multiple classes within one slot do not split a decision.
    pub(super) fn separate_offers(&self) -> bool {
        self.slots.len() > 1
    }
}

impl SelectorPreparation {
    pub(crate) fn observe(&mut self, rules: &RuleInputs<'_>, hash: &str) {
        self.decisions.observe(rules, hash);
        if let Some(checked) = selectable::checked(rules) {
            self.checked.insert(rules.record().key().clone(), checked);
        }
    }

    pub(crate) fn selectors(
        &self,
        rules: &RuleInputs<'_>,
        spell: Option<atlas_record::progression::SpellSelector>,
    ) -> Option<SelectorTerms> {
        let key = rules.record().key();
        let decisions = self.decisions.routes(key);
        let member = decisions::member(rules);
        let checked = self.checked_slots(key);
        if checked.is_none() && decisions.is_empty() && member.is_none() && spell.is_none() {
            return None;
        }
        let (field, slots) = checked.unwrap_or(("system.rules", vec![]));
        Some(SelectorTerms {
            spell,
            source: SourceContentLocator {
                record: key.clone(),
                owners: Vec::new(),
                field: field.into(),
            },
            slots,
            decisions,
            member,
        })
    }
    fn checked_slots(&self, key: &RecordKey) -> Option<(&'static str, Vec<AccessMechanism>)> {
        let &(pool, level) = self.checked.get(key)?;
        let mut slots = vec![pool.mechanism(level)];
        if pool == Pool::ImprovedFlexibilityFirst {
            // Both picks modify the original daily selection. Never admit
            // the upgrade without the verified earlier provider.
            if !self
                .checked
                .values()
                .any(|(p, _)| *p == Pool::CombatFlexibility)
            {
                return None;
            }
            slots.push(Pool::ImprovedFlexibilitySecond.mechanism(level));
        }
        Some((pool.field(), slots))
    }
}

impl SqliteIndexReader {
    pub(super) fn selector_terms(
        &self,
        provider: Option<&RecordKey>,
    ) -> Result<Vec<SelectorTerms>, IndexError> {
        let mut sql = "SELECT p.selectors_json, r.key FROM record_progression p
            JOIN records r ON r.record_id=p.record_id
            WHERE p.part=0 AND p.selectors_json IS NOT NULL AND json_array_length(p.selectors_json,'$.slots')<>0"
            .to_string();
        if provider.is_some() {
            sql.push_str(" AND r.key=?1");
        }
        sql.push_str(" ORDER BY r.key");
        #[cfg(any(test, feature = "read-metrics"))]
        self.record_progression_read(|m| m.selector_slot_queries += 1);
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(&sql)?;
        let mut rows = statement.query(params_from_iter(provider.map(ToString::to_string)))?;
        let mut result = Vec::new();
        while let Some(row) = rows.next()? {
            #[cfg(any(test, feature = "read-metrics"))]
            self.record_progression_read(|m| m.selector_slot_rows += 1);
            let terms: SelectorTerms = serde_json::from_str(&row.get::<_, String>(0)?)?;
            if terms.source.record != indexed_key(row.get(1)?)? || terms.slots.is_empty() {
                return Err(IndexError::Invalid("invalid progression selector".into()));
            }
            result.push(terms);
        }
        Ok(result)
    }

    // Read the small shared ancestry domain once, before composing any
    // selector branches. Repeating its CTE inside each slot exhausts
    // SQLite's cursor budget for combined traversal and availability filters.
    fn selector_ancestries(&self) -> Result<String, IndexError> {
        let policy = self
            .family_pack_policy()?
            .ok_or_else(|| IndexError::Invalid("missing selector pack policy".into()))?;
        let ancestry = native_ancestry_definitions("?1");
        let sql = format!(
            "WITH {ancestry} SELECT json_object(
              'traits',json((SELECT json_group_array(trait) FROM ancestry_traits)),
              'elf',json((SELECT json_group_array(target) FROM heritage_choices WHERE slug='elf')))"
        );
        self.count_statement();
        Ok(self
            .native()?
            .prepare_cached(&sql)?
            .query_row([policy], |row| row.get(0))?)
    }

    pub(crate) fn selection_sql(
        &self,
        packs: &str,
        endpoint: Option<(&RecordKey, SourceRelationshipDirection)>,
        parameters: &mut Vec<Value>,
        batch: bool,
        browse_selections: bool,
    ) -> Result<Option<String>, IndexError> {
        let outgoing = endpoint.and_then(|(key, direction)| {
            (direction == SourceRelationshipDirection::Outgoing).then_some(key)
        });
        let mut terms = self.selector_terms(outgoing)?;
        if browse_selections && !batch {
            // Each independently declared slot has its own pool link.
            // Reverse access and the pool evaluator still need every member.
            terms.retain(|t| !t.separate_offers());
        }
        self.selection_terms_sql(packs, terms, parameters, batch, browse_selections)
    }
    pub(super) fn selection_terms_sql(
        &self,
        packs: &str,
        terms: Vec<SelectorTerms>,
        parameters: &mut Vec<Value>,
        batch: bool,
        browse_selections: bool,
    ) -> Result<Option<String>, IndexError> {
        let mut branches = Vec::new();
        let mut ancestry = String::new();
        let requested = if batch {
            "AND p.record_id IN (SELECT id FROM wanted)"
        } else {
            ""
        };
        for terms in terms {
            let relation = if batch && terms.separate_offers() {
                "slot"
            } else {
                "selectable"
            };
            let source = parameter(parameters, terms.source.record.to_string().into());
            let locator = parameter(parameters, serde_json::to_string(&terms.source)?.into());
            for fact in terms.slots {
                let AccessMechanism::Selectable {
                    pool, selection, ..
                } = fact
                else {
                    return Err(IndexError::Invalid(
                        "invalid progression selector slot".into(),
                    ));
                };
                let mechanism = parameter(parameters, serde_json::to_string(&fact)?.into());
                if browse_selections && pool == Pool::AdoptedAncestry {
                    // The choice is an ancestry, not an award of each matching feat.
                    // Its normal level browser uses the same checked memberships.
                    // Search and reverse feat discovery keep the expanded relation.
                    let bindings = native_ancestry_definitions(packs);
                    branches.push(format!(
                        "SELECT p.record_id AS source,a.source AS target,'{relation}' AS kind,
                         'choice:'||json_extract({mechanism},'$.pool') AS witness,
                         {locator} AS evidence,NULL AS occurrence_path,
                         {mechanism} AS mechanism,NULL AS ancestry_trait,a.source AS authored_target
                         FROM records p CROSS JOIN (WITH {bindings}
                            SELECT DISTINCT source FROM native_ancestry_feats
                            JOIN records f ON f.record_id=target
                            WHERE f.document_kind='Item') a
                         WHERE p.key={source} {requested}"
                    ));
                    continue;
                }
                if ancestry.is_empty()
                    && matches!(
                        pool,
                        Pool::AncestralParagon | Pool::AdoptedAncestry | Pool::ElfAtavism
                    )
                {
                    ancestry = parameter(parameters, self.selector_ancestries()?.into());
                }
                let condition = predicate(pool, packs, &ancestry);
                let admitted = admitted_pack("f", packs);
                let kind = if pool == Pool::ElfAtavism {
                    "heritage"
                } else {
                    "feat"
                };
                // Probe trait keys before filtering levels. The integer guard
                // excludes non-integral values even when a cast would truncate.
                let limit = selection.maximum_level().map_or(String::new(), |maximum| {
                    format!(
                        "AND f.level_state='value' AND typeof(f.level)='integer'
                         AND CAST(f.level AS INTEGER) BETWEEN 1 AND {maximum}"
                    )
                });
                branches.push(format!(
                    "SELECT p.record_id AS source,f.record_id AS target,'{relation}' AS kind,
                  'choice:'||json_extract({mechanism},'$.pool') AS witness,
                  {locator} AS evidence,NULL AS occurrence_path,
                  {mechanism} AS mechanism,NULL AS ancestry_trait,f.record_id AS authored_target
               FROM records p JOIN records f ON f.record_id<>p.record_id
               WHERE p.key={source} {requested} AND f.document_kind='Item' AND f.source_type='{kind}'
                 AND {admitted} {limit} AND ({condition})"
                ));
            }
        }
        Ok((!branches.is_empty()).then(|| branches.join(" UNION ALL ")))
    }

    pub fn selection_pool_page(
        &self,
        key: &RecordKey,
        offset: usize,
        limit: usize,
        browse_selections: bool,
        allowed: Option<&BTreeSet<RecordKey>>,
    ) -> Result<ProgressionPage<Vec<IndexedFeatAccess>>, IndexError> {
        let requested = query_limit(limit)?;
        let empty = || page(Vec::new(), limit);
        if !self.progression_pack_applies(key) {
            return Ok(empty());
        }
        let Some(policy) = self.family_pack_policy()? else {
            return Ok(empty());
        };
        let mut parameters = Vec::new();
        let packs = parameter(&mut parameters, policy.into());
        let Some(edges) = self.selection_sql(
            &packs,
            Some((key, SourceRelationshipDirection::Outgoing)),
            &mut parameters,
            false,
            browse_selections,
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
        let scope = if let Some(keys) = allowed {
            let keys = parameter(&mut parameters, serde_json::to_string(keys)?.into());
            format!("WHERE f.key IN (SELECT value FROM json_each({keys}))")
        } else {
            String::new()
        };
        let sql = format!(
            "WITH edges AS MATERIALIZED ({edges}),
             targets AS (SELECT DISTINCT f.record_id,f.key,f.level,f.name_lookup_key FROM edges e JOIN records f ON f.record_id=e.target
                {scope}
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

fn predicate(pool: Pool, packs: &str, ancestry: &str) -> String {
    use Pool::*;
    let has = |name: &str| {
        format!(
            "f.key IN (SELECT t.record_key FROM trait_members t WHERE t.value='{name}' AND t.owners_json='[]' AND t.lookup_member=1)"
        )
    };
    match pool {
        GeneralTraining => "EXISTS(SELECT 1 FROM record_progression c WHERE c.record_id=f.record_id
            AND c.part=0 AND json_extract(c.membership_json,'$.feat') IN ('general','skill'))".into(),
        Multitalented => format!(
            "f.level=2 AND EXISTS(SELECT 1 FROM ability_projection a WHERE a.root_record_id=f.record_id AND a.category='class') AND {} AND {}",
            has("multiclass"),
            has("dedication")
        ),
        NaturalAmbition => format!(
            "f.record_id IN (SELECT feat_id FROM ({}))
             AND EXISTS(SELECT 1 FROM record_progression c WHERE c.record_id=f.record_id
                        AND c.part=0 AND json_extract(c.membership_json,'$.selector.kind')='allowed_ambition_slug')",
            class_feat_membership_sql(packs)
        ),
        AncestralParagon => format!(
            "{} AND f.traits_state='value' AND NOT {} AND (
                ({universal})
                OR f.key IN (SELECT t.record_key FROM trait_members t
                    WHERE t.owners_json='[]' AND t.lookup_member=1
                      AND t.value IN (SELECT value FROM json_each({ancestry},'$.traits')
                        UNION ALL SELECT json_extract(c.membership_json,'$.selector.slug')
                        FROM heritage_projection h JOIN record_progression c
                            ON c.record_id=h.root_record_id AND c.part=0
                        WHERE h.versatile=1 AND json_extract(c.membership_json,'$.selector.kind')='heritage_trait'))
            )",
            ancestry_feat_sql("f"), has("lineage"),universal=UNIVERSAL
        ),
        AdoptedAncestry => format!(
            "{} AND f.key IN (SELECT t.record_key FROM trait_members t
              WHERE t.value IN (SELECT value FROM json_each({ancestry},'$.traits'))
                AND t.owners_json='[]' AND t.lookup_member=1)",
            ancestry_feat_sql("f")
        ),
        ElfAtavism => format!(
            "f.record_id IN (SELECT value FROM json_each({ancestry},'$.elf'))"
        ),
        CombatFlexibility | ImprovedFlexibilityFirst | ImprovedFlexibilitySecond => {
            format!("{} AND {}", class_feat_sql("f"), has("fighter"))
        }
    }
}

pub(super) const UNIVERSAL: &str =
    "EXISTS(SELECT 1 FROM record_progression c WHERE c.record_id=f.record_id
    AND c.part=0 AND json_extract(c.membership_json,'$.selector.kind')='universal_ancestry')
    OR EXISTS(SELECT 1 FROM trait_members t WHERE t.record_key=f.key AND t.value='ancestry'
        AND t.owners_json='[]' AND t.lookup_member=1)";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires ATLAS_PROGRESSION_CORPUS"]
    fn adopted_ancestry_browse_preserves_all_native_memberships_and_reverse_discovery() {
        let path = std::env::var_os("ATLAS_PROGRESSION_CORPUS").unwrap();
        let reader = crate::test_support::open_reader(&path).unwrap();
        let adoption = RecordKey::parse("feats-srd:ihN8gkHSdPG9Trte").unwrap();
        let lore = RecordKey::parse("feats-srd:zki5qdM5IQcAiscM").unwrap();
        use SourceRelationshipDirection::{Incoming, Outgoing};
        let mut targets = BTreeSet::new();
        let mut memberships = BTreeMap::<RecordKey, BTreeSet<String>>::new();
        let mut ancestries = BTreeSet::new();
        reader.reset_read_metrics();
        for offset in (0..).step_by(72) {
            let exact = reader
                .selection_pool_page(&adoption, offset, 72, false, None)
                .unwrap();
            for route in exact.entries.into_iter().flatten() {
                assert!(targets.insert(route.fact.target));
            }
            if !exact.has_more {
                break;
            }
        }
        for offset in (0..).step_by(12) {
            let direct = reader
                .selection_pool_page(&adoption, offset, 12, true, None)
                .unwrap();
            let graph = reader
                .read_progression_paths(&adoption, Outgoing, (offset, 12), true, None)
                .unwrap();
            assert_eq!(direct.has_more, graph.has_more);
            assert!(
                graph
                    .entries
                    .iter()
                    .map(|e| &e.record_key)
                    .eq(direct.entries.iter().map(|group| &group[0].fact.target))
            );
            for route in direct.entries.into_iter().flatten() {
                let ancestry = route.fact.target;
                assert!(ancestries.insert(ancestry.clone()));
                for start in (0..).step_by(72) {
                    let page = reader
                        .native_ancestry_feat_page(&ancestry, FeatLevelSelection::Any, start, 72)
                        .unwrap();
                    assert!(!page.entries.is_empty());
                    for item in page.entries {
                        let feat = item.feat.unwrap();
                        assert_eq!(feat.ancestry, ancestry);
                        assert!(
                            memberships
                                .entry(feat.target)
                                .or_default()
                                .insert(feat.trait_key)
                        );
                    }
                    if !page.has_more {
                        break;
                    }
                }
            }
            if !direct.has_more {
                break;
            }
        }
        assert!(ancestries.len() > 12);
        assert_eq!(
            memberships.keys().collect::<BTreeSet<_>>(),
            targets.iter().collect()
        );
        assert!(memberships.values().any(|m| m.len() > 1));
        assert!(memberships[&lore].contains("elf"));
        for chunk in targets.iter().collect::<Vec<_>>().chunks(72) {
            let reverse = reader.ancestry_feat_memberships(chunk).unwrap();
            for key in chunk {
                assert!(memberships[key].iter().eq(reverse[key].iter()));
            }
        }
        let reverse = reader
            .read_progression_paths(&lore, Incoming, (0, 72), true, None)
            .unwrap();
        assert!(reverse.entries.iter().any(|e| e.record_key == adoption));
        eprintln!(
            "{} distinct feats via {} ancestries",
            targets.len(),
            ancestries.len()
        );
        assert_eq!(reader.read_metrics().source_body_decodes, 0);
    }
}
