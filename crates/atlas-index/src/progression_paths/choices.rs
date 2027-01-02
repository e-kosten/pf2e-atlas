//! Decision membership is prepared once per reference reader. Only explicit
//! route declarations can introduce a shared choice. Ordinary progression
//! edges remain authoritative for direct offers and requirements.
use super::*;
use atlas_domain::BuildChoice;
use atlas_record::progression::decisions::{Decision, FaithKind, Member, Terms};
use std::{collections::BTreeMap, sync::Arc};

mod directions;
mod specialization;
pub use directions::DirectionProbe;
use specialization::Specializations;

type SpellSelectors = Arc<BTreeMap<RecordKey, atlas_record::progression::SpellSelector>>;
type OrderingData = BTreeMap<RecordKey, (Option<u8>, String)>;

/// Immutable for the lifetime of the admitted SQLite read. A visit can
/// prune candidates and add local ordering entries, never edit this base.
#[derive(Default)]
pub(crate) struct SelectorCatalog {
    pub(super) spells: SpellSelectors,
    packs: Option<String>,
    specializations: Specializations,
    decisions: Vec<(RecordKey, Decision)>,
    members: Arc<BTreeMap<RecordKey, Member>>,
    order: Arc<OrderingData>,
}

#[derive(Clone)]
pub struct BuildRoute {
    pub provider: RecordKey,
    pub decision: Decision,
    pub candidates: BTreeSet<RecordKey>,
}

fn wide(d: &Decision) -> bool {
    d.choice.is_none()
        && !matches!(
            d.mode,
            Terms::Armor
                | Terms::Individual
                | Terms::Languages
                | Terms::Specialization
                | Terms::Literal
                | Terms::Surki
                | Terms::GoblinHeritage
        )
}

/// The two kinds of expansion that change a focused decision domain.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct CatalogScope {
    ancestry: bool,
    expand: bool,
}

impl SelectorCatalog {
    fn scope(&self, ancestry: bool, requested: impl Fn(&RecordKey) -> bool) -> CatalogScope {
        let mut scope = CatalogScope {
            ancestry,
            expand: false,
        };
        for (key, decision) in &self.decisions {
            if requested(key) {
                scope.ancestry |= decision.choice == Some(BuildChoice::Ancestry);
                scope.expand |= wide(decision);
            }
        }
        scope
    }
}

#[derive(Clone, Default)]
pub struct BuildCatalog {
    pub spells: SpellSelectors,
    pub training: BTreeMap<RecordKey, Vec<atlas_record::progression::facts::training::Training>>,
    pub routes: Vec<Arc<BuildRoute>>,
    /// Skill and receipt from the very same checked grant step.
    pub paired: BTreeMap<RecordKey, BTreeMap<RecordKey, String>>,
    /// Providers whose wide domains were not requested by the anchor.
    /// Finish only those present in an actual displayed batch.
    pub deferred: BTreeSet<RecordKey>,
    pub members: Arc<BTreeMap<RecordKey, Member>>,
    pub native: Arc<BTreeMap<RecordKey, BTreeSet<RecordKey>>>,
    pub native_traits: BTreeMap<RecordKey, String>,
    pub first_level: BTreeMap<RecordKey, usize>,
    selector_order: Arc<OrderingData>,
    order: Arc<OrderingData>,
    reverse_order: BTreeSet<RecordKey>,
    pub(super) pool_probe: Option<PoolProbe>,
    direction: Option<DirectionProbe>,
}

impl BuildCatalog {
    pub fn spell_dependencies(
        &self,
        key: &RecordKey,
    ) -> impl Iterator<Item = &atlas_record::progression::SpellDependency> {
        self.spells
            .get(key)
            .into_iter()
            .flat_map(|s| &s.dependencies)
    }
    pub fn direction_probe(&self, owner: &RecordKey) -> Option<&DirectionProbe> {
        self.direction
            .as_ref()
            .filter(|probe| &probe.owner == owner)
    }

    fn for_direction(&self, key: &RecordKey, probe: &PoolCatalog, scope: CatalogScope) -> Self {
        // Only a reverse probe adds owner-specific ordering and candidates.
        // Expanded routes and their ordering are immutable for this scope.
        let order = if self.reverse_order.is_empty() {
            Arc::clone(&self.order)
        } else {
            Arc::new(
                self.order
                    .iter()
                    .filter(|(k, _)| *k == key || !self.reverse_order.contains(*k))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
            )
        };
        let mut catalog = Self {
            spells: Arc::clone(&self.spells),
            members: Arc::clone(&self.members),
            selector_order: Arc::clone(&self.selector_order),
            native: Arc::clone(&self.native),
            native_traits: self.native_traits.clone(),
            first_level: self.first_level.clone(),
            paired: self.paired.clone(),
            order,
            pool_probe: Some(probe.probe_for(key)),
            deferred: self.deferred.clone(),
            routes: self
                .routes
                .iter()
                .map(|route| {
                    if scope.expand || !wide(&route.decision) {
                        return Arc::clone(route);
                    }
                    Arc::new(BuildRoute {
                        provider: route.provider.clone(),
                        decision: route.decision.clone(),
                        candidates: route.candidates.get(key).cloned().into_iter().collect(),
                    })
                })
                .collect(),
            ..Default::default()
        };
        if !self.training.is_empty() {
            catalog.training = catalog
                .training_members(Some(&BTreeSet::from([key.clone()])))
                .into_iter()
                .filter_map(|member| {
                    self.training
                        .get(member)
                        .map(|facts| (member.clone(), facts.clone()))
                })
                .collect();
        }
        catalog
    }

    pub(crate) fn represented(
        &self,
        key: &RecordKey,
        direction: SourceRelationshipDirection,
    ) -> (BTreeSet<&RecordKey>, bool) {
        let mut keys = BTreeSet::new();
        let mut adopted = false;
        for r in &self.routes {
            let Some(family) = r.decision.choice else {
                continue;
            };
            match direction {
                SourceRelationshipDirection::Outgoing if r.provider == *key => {
                    adopted |= family == atlas_domain::BuildChoice::Ancestry;
                    keys.extend(&r.candidates);
                }
                SourceRelationshipDirection::Incoming if r.candidates.contains(key) => {
                    keys.insert(&r.provider);
                }
                _ => {}
            }
        }

        (keys, adopted)
    }
    pub fn level(&self, key: &RecordKey) -> Option<u8> {
        self.order
            .get(key)
            .or_else(|| self.selector_order.get(key))
            .and_then(|v| v.0)
    }
    pub fn ordered(&self, keys: &BTreeSet<RecordKey>) -> Vec<RecordKey> {
        let mut result: Vec<_> = keys.iter().cloned().collect();
        result.sort_by_key(|k| {
            self.order
                .get(k)
                .or_else(|| self.selector_order.get(k))
                .map(|(level, name)| (level.unwrap_or(u8::MAX), name))
        });
        result
    }
    pub fn from_provider<'a>(&'a self, key: &'a RecordKey) -> impl Iterator<Item = &'a BuildRoute> {
        self.routes
            .iter()
            .map(AsRef::as_ref)
            .filter(move |r| &r.provider == key)
    }
}

#[derive(Default)]
pub struct BuildOptions {
    /// Distinct non-empty selector offers that have their own destinations.
    pub separate_offers: usize,
    pub elective: BTreeSet<RecordKey>,
    /// First-level prerequisite targets, also when normally granted.
    pub starting: BTreeSet<RecordKey>,
    pub dependents: BTreeSet<RecordKey>,
}

impl SqliteIndexReader {
    fn read_selectors(&self) -> Result<SelectorCatalog, IndexError> {
        let Some(packs) = self.family_pack_policy()? else {
            return Ok(SelectorCatalog::default());
        };
        let mut spells = BTreeMap::new();
        let mut members = BTreeMap::new();
        let mut order = BTreeMap::new();
        let mut decisions = Vec::new();
        let admitted = admitted_pack("r", "?1");
        let sql=format!("SELECT r.key,p.selectors_json,r.level,r.name_lookup_key
          FROM record_progression p JOIN records r ON r.record_id=p.record_id
          WHERE p.part=0 AND p.selectors_json IS NOT NULL AND {admitted} ORDER BY r.name_lookup_key,r.key");
        #[cfg(any(test, feature = "read-metrics"))]
        self.record_progression_read(|m| m.selector_catalog_scans += 1);
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(&sql)?;
        let mut rows = stmt.query([packs.as_str()])?;
        while let Some(row) = rows.next()? {
            #[cfg(any(test, feature = "read-metrics"))]
            self.record_progression_read(|m| m.selector_catalog_rows += 1);
            let key = indexed_key(row.get(0)?)?;
            let terms: selectable::SelectorTerms = serde_json::from_str(&row.get::<_, String>(1)?)?;
            if terms.source.record != key {
                return Err(IndexError::Invalid("mismatched decision provider".into()));
            }
            if terms.member.is_some() || !terms.decisions.is_empty() {
                order.insert(key.clone(), (row.get(2)?, row.get(3)?));
            }
            if let Some(spell) = terms.spell {
                spells.insert(key.clone(), spell);
            }
            if let Some(member) = terms.member {
                members.insert(key.clone(), member);
            }
            for route in terms.decisions {
                decisions.push((key.clone(), route))
            }
        }
        let specializations = self.specializations(&packs, &decisions, &mut order)?;
        Ok(SelectorCatalog {
            spells: Arc::new(spells),
            specializations,
            packs: Some(packs),
            decisions,
            members: Arc::new(members),
            order: Arc::new(order),
        })
    }

    pub fn spell_selector(
        &self,
        key: &RecordKey,
    ) -> Result<Option<&atlas_record::progression::SpellSelector>, IndexError> {
        Ok(self.selector_catalog()?.spells.get(key))
    }
    pub(super) fn selector_catalog(&self) -> Result<&SelectorCatalog, IndexError> {
        if let Some(base) = self.selectors.get() {
            return Ok(base);
        }
        let base = self.read_selectors()?;
        Ok(self.selectors.get_or_init(|| base))
    }

    pub fn build_catalog(
        &self,
        providers: Option<&BTreeSet<RecordKey>>,
        reverse: Option<&RecordKey>,
        ancestry: bool,
    ) -> Result<BuildCatalog, IndexError> {
        let base = self.selector_catalog()?;
        self.prepare_catalog(
            base,
            providers,
            reverse.map(std::slice::from_ref).unwrap_or_default(),
            base.scope(ancestry, |key| {
                providers.is_none_or(|keys| keys.contains(key))
            }),
        )
    }

    /// Prepare compatible decision domains once. Each record gets the same
    /// candidates, training and pool keys as its individual focused read.
    pub fn direction_catalogs(
        &self,
        keys: &[RecordKey],
        ancestry: bool,
    ) -> Result<BTreeMap<RecordKey, BuildCatalog>, IndexError> {
        let selectors = self.selector_catalog()?;
        let mut presence = self.direction_probes(keys)?;
        let mut groups = BTreeMap::<_, BTreeSet<_>>::new();
        for key in keys {
            let scope = selectors.scope(ancestry, |provider| provider == key);
            groups.entry(scope).or_default().insert(key.clone());
        }
        let mut result = BTreeMap::new();
        for (scope, owners) in groups {
            let roots = owners.iter().cloned().collect::<Vec<_>>();
            let common = self.prepare_catalog(selectors, Some(&owners), &roots, scope)?;
            let probe = self.probe_pools(&common, selectors.packs.as_deref(), &owners)?;
            for key in roots {
                let mut catalog = common.for_direction(&key, &probe, scope);
                catalog.direction = presence.remove(&key);
                result.insert(key, catalog);
            }
        }
        Ok(result)
    }

    fn prepare_catalog(
        &self,
        base: &SelectorCatalog,
        providers: Option<&BTreeSet<RecordKey>>,
        reverse: &[RecordKey],
        CatalogScope { ancestry, expand }: CatalogScope,
    ) -> Result<BuildCatalog, IndexError> {
        let Some(packs) = &base.packs else {
            return Ok(BuildCatalog::default());
        };
        let mut catalog = BuildCatalog {
            spells: Arc::clone(&base.spells),
            members: Arc::clone(&base.members),
            selector_order: Arc::clone(&base.order),
            ..Default::default()
        };
        let decisions = &base.decisions;
        if decisions.is_empty() {
            return Ok(catalog);
        }
        let mut ancestries = BTreeMap::new();
        if ancestry {
            #[cfg(any(test, feature = "read-metrics"))]
            self.record_progression_read(|m| m.native_ancestry_scans += 1);
            let definitions = native_ancestry_definitions("?1");
            let sql=format!("WITH {definitions}
            SELECT n.ancestry_key,t.key,t.level,r.name_lookup_key,r.rarity,r.size,
               EXISTS(SELECT 1 FROM trait_members m WHERE m.record_key=r.key AND m.value='humanoid' AND m.owners_json='[]' AND m.lookup_member=1),n.trait
            FROM native_ancestry_feats n JOIN records t ON t.record_id=n.target JOIN records r ON r.record_id=n.source");
            self.count_statement();
            let mut stmt = self.native()?.prepare_cached(&sql)?;
            let mut rows = stmt.query([packs.as_str()])?;
            while let Some(row) = rows.next()? {
                let key = indexed_key(row.get(0)?)?;
                let target = indexed_key(row.get(1)?)?;
                catalog.native_traits.insert(key.clone(), row.get(7)?);
                Arc::make_mut(&mut catalog.order).insert(key.clone(), (None, row.get(3)?));
                ancestries.insert(
                    key.clone(),
                    (
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, Option<String>>(5)?,
                        row.get::<_, bool>(6)?,
                    ),
                );
                if Arc::make_mut(&mut catalog.native)
                    .entry(key.clone())
                    .or_default()
                    .insert(target)
                    && row.get::<_, Option<u8>>(2)? == Some(1)
                {
                    *catalog.first_level.entry(key).or_default() += 1;
                }
            }
        }
        // Only expand trait-defined feat lists for participating providers.
        // A reverse lookup probes the one candidate's traits. Other local
        // selections (literal references and heritage keys) use small joins.
        let local = self.local_candidates(packs, &mut catalog, decisions, expand, reverse)?;
        for (key, d) in decisions {
            if (!expand && wide(d)) || (!ancestry && d.choice == Some(BuildChoice::Ancestry)) {
                catalog.deferred.insert(key.clone());
            }
        }
        for (index, (provider, decision)) in decisions.iter().cloned().enumerate() {
            let mut candidates = match decision.choice {
                Some(BuildChoice::Ancestry) => ancestries
                    .iter()
                    .filter(|(_, (rarity, size, humanoid))| {
                        allows_ancestry(
                            decision.mode,
                            rarity.as_deref(),
                            size.as_deref(),
                            *humanoid,
                        )
                    })
                    .map(|(k, _)| k.clone())
                    .collect(),
                Some(family) => catalog
                    .members
                    .iter()
                    .filter(|(key, m)| {
                        m.families.contains(&family)
                            && if family == BuildChoice::Tactics {
                                m.tactic_tier
                                    .is_some_and(|tier| tier <= decision.level.unwrap_or(0))
                            } else {
                                decision.level.is_none_or(|limit| {
                                    catalog.level(key).is_some_and(|level| level <= limit)
                                })
                            }
                            && !(decision.mode == Terms::Patron
                                && m.faith
                                    .as_ref()
                                    .is_some_and(|f| f.kind == FaithKind::Covenant))
                    })
                    .map(|(k, _)| k.clone())
                    .collect(),
                None if decision.mode == Terms::Armor => catalog
                    .members
                    .iter()
                    .filter(|(k, m)| m.armor_modification && catalog.level(k) == Some(1))
                    .map(|(k, _)| k.clone())
                    .collect(),
                None if decision.mode == Terms::Specialization => {
                    base.specializations.candidates(decisions, index)
                }
                None if decision.mode == Terms::Literal => {
                    let key = decision.via.as_ref().unwrap_or(&provider);
                    local.get(&key.to_string()).cloned().unwrap_or_default()
                }
                None => local
                    .get(
                        serde_json::to_value(decision.mode)?
                            .as_str()
                            .unwrap_or_default(),
                    )
                    .cloned()
                    .unwrap_or_default(),
            };
            candidates.remove(&provider);
            catalog.routes.push(Arc::new(BuildRoute {
                provider,
                decision,
                candidates,
            }));
        }
        catalog.training = self.member_training(&catalog, providers)?;
        Ok(catalog)
    }

    fn local_candidates(
        &self,
        packs: &str,
        catalog: &mut BuildCatalog,
        decisions: &[(RecordKey, Decision)],
        expand: bool,
        reverse: &[RecordKey],
    ) -> Result<BTreeMap<String, BTreeSet<RecordKey>>, IndexError> {
        let mut result: BTreeMap<String, BTreeSet<_>> = BTreeMap::new();
        let policy = admitted_pack("r", "?1");
        let references: BTreeMap<_, _> = decisions
            .iter()
            .filter_map(|(k, _)| {
                atlas_record::progression::decisions::literal_candidates(k).map(|v| (k, v))
            })
            .collect();
        self.count_statement();
        let query=format!("SELECT d.key,r.key,r.level,r.name_lookup_key,(
            SELECT min(json_extract(f.value,'$.value.subject.name'))
            FROM progression_edges e
            JOIN record_progression g ON g.record_id=e.source_record_id AND g.part=e.grant_part
            CROSS JOIN json_each(g.grant_json,'$.steps['||e.step_index||'].effects') f
            WHERE e.kind='award' AND e.source_record_id=(SELECT record_id FROM records WHERE key=d.key)
              AND e.target_record_id=r.record_id AND json_extract(f.value,'$.kind')='proficiency'
              AND json_extract(f.value,'$.value.subject.kind')='skill'
              AND json_extract(f.value,'$.value.rank')='trained'
              AND json_extract(f.value,'$.value.selection')='named'
              AND json_extract(f.value,'$.value.change')='grant_minimum'
            HAVING count(DISTINCT json_extract(f.value,'$.value.subject.name'))=1
        ) FROM json_each(?2) d CROSS JOIN json_each(d.value) ref
            JOIN records r ON r.key=ref.key AND r.content_hash=ref.value WHERE {policy}");
        let mut stmt = self.native()?.prepare_cached(&query)?;
        let mut rows = stmt.query([packs, &serde_json::to_string(&references)?])?;
        while let Some(row) = rows.next()? {
            let key = indexed_key(row.get(1)?)?;
            Arc::make_mut(&mut catalog.order).insert(key.clone(), (row.get(2)?, row.get(3)?));
            if let Some(skill) = row.get::<_, Option<String>>(4)? {
                catalog
                    .paired
                    .entry(indexed_key(row.get(0)?)?)
                    .or_default()
                    .insert(key.clone(), skill);
            }
            result.entry(row.get(0)?).or_default().insert(key);
        }
        // Both Fury Instinct and Instinct Ability explicitly exclude
        // Draconic Arrogance. The pinned source audit binds its record key.
        let focus = if expand {
            ""
        } else if !reverse.is_empty() {
            "AND t.record_key IN (SELECT value FROM json_each(?2))"
        } else {
            "AND 0"
        };
        let sql = local_domains_sql(focus, false);
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(&sql)?;
        let target = (!expand && !reverse.is_empty())
            .then(|| serde_json::to_string(reverse))
            .transpose()?;
        let mut rows = stmt.query(params_from_iter(
            std::iter::once(packs).chain(target.as_deref()),
        ))?;
        while let Some(row) = rows.next()? {
            let key = indexed_key(row.get(0)?)?;
            let family: String = row.get(3)?;
            let previous =
                Arc::make_mut(&mut catalog.order).insert(key.clone(), (row.get(2)?, row.get(1)?));
            if reverse.len() > 1 && !expand {
                if matches!(family.as_str(), "surki" | "goblin_heritage") {
                    catalog.reverse_order.remove(&key);
                } else if previous.is_none() {
                    catalog.reverse_order.insert(key.clone());
                }
            }
            result.entry(family).or_default().insert(key);
        }
        Ok(result)
    }
}

// A scheduled general or skill pick only consumes role-based families.
// Keep their predicates shared with complete catalog reads, but avoid the
// unrelated trait aggregation and heritage definitions for that projection.
const ROLE_FAMILIES: &str = "
            iif(role='multiclass','multiclass',NULL),
            iif(role IN ('multiclass','dedication'),'dedication',NULL),
            iif(role IN ('general','skill') AND level=1,'general',NULL),
            iif(role IN ('general','skill') AND level BETWEEN 1 AND 7,'advanced_general',NULL),
            iif(role IN ('skill','archetype_skill'),'skill',NULL), iif(role IN ('general','skill'),'officer',NULL)";

pub(super) fn slot_roles_sql() -> String {
    let policy = admitted_pack("r", "?1");
    format!("WITH feats AS (
        SELECT r.key,r.name_lookup_key,r.level,json_extract(h.membership_json,'$.feat') role
        FROM records r JOIN record_progression h ON h.record_id=r.record_id AND h.part=0
        JOIN ability_projection a ON a.root_record_id=r.record_id
        WHERE r.source_type='feat' AND json_extract(h.membership_json,'$.feat') IS NOT NULL AND {policy}
    ) SELECT feats.key,feats.name_lookup_key,feats.level,mode.value
      FROM feats JOIN json_each(json_array({ROLE_FAMILIES})) mode WHERE mode.value IS NOT NULL")
}

// Only this relation defines local category membership. The unqualified
// facet is independent of the level cap or composite exclusion of a route.
pub(super) fn local_domains_sql(focus: &str, include_domains: bool) -> String {
    let root_focus = focus.replace("t.record_key", "r.key");
    let policy = admitted_pack("r", "?1");
    let spellshape = "c='class' AND t->>'wizard' AND t->>'spellshape'";
    let evolution = "c='class' AND t->>'evolution'";
    let mut domains = String::new();
    let mut impulses = String::new();
    if include_domains {
        domains = format!(
            "iif({spellshape},'all_spellshape',NULL),iif({evolution},'all_evolution',NULL),"
        );
    }
    for element in ["wood", "earth", "air", "water", "metal", "fire"] {
        let member = format!("c='class' AND t->>'impulse' AND t->>'{element}'");
        if include_domains {
            domains.push_str(&format!("iif({member},'impulse_{element}',NULL),"));
        }
        impulses.push_str(&format!(
            "iif(({member}) AND t->>'composite' IS NULL,'{element}_impulse',NULL),"
        ));
    }
    format!("WITH {native}, traits AS (
            SELECT t.record_key,json_group_object(t.value,1) tags FROM trait_members t
            WHERE t.owners_json='[]' AND t.lookup_member=1 {focus} AND t.value IN
             ('dedication','multiclass','general','skill','lineage','nephilim','kashrishi','wizard','spellshape','evolution','goblin','oread','impulse','kineticist','summoner','tandem','barbarian','monk','composite','wood','air','earth','water','fire','metal')
            GROUP BY t.record_key
        ), feats AS (
           SELECT r.record_id id,r.key,r.level,a.category c,t.tags t,json_extract(h.membership_json,'$.feat') role FROM records r LEFT JOIN traits t ON r.key=t.record_key LEFT JOIN record_progression h ON h.record_id=r.record_id AND h.part=0
           JOIN ability_projection a ON a.root_record_id=r.record_id WHERE r.source_type='feat' AND (t.record_key IS NOT NULL OR json_extract(h.membership_json,'$.feat') IS NOT NULL) {root_focus}
        ), candidates AS (
          SELECT feats.id,mode.value family FROM feats JOIN json_each(json_array({domains}
            {ROLE_FAMILIES},
            iif(t->>'lineage' AND t->>'nephilim','lineage',NULL),
            iif(c='ancestry' AND t->>'kashrishi' AND level=1,'kashrishi',NULL),
            iif(({spellshape}) AND level=1,'spellshape',NULL),
            iif(c='class' AND t->>'wizard' AND level=1,'wizard',NULL),
            iif(c='class' AND t->>'summoner' AND t->>'tandem' IS NULL AND level IN (1,2),'synergy',NULL),
            iif(({evolution}) AND level=1,'evolution',NULL),
            iif(c='class' AND t->>'barbarian' AND level=1 AND feats.key<>'feats-srd:EOmTf95t03y4IGdp','fury',NULL),
            iif(c='class' AND t->>'barbarian' AND level=1 AND feats.key<>'feats-srd:EOmTf95t03y4IGdp','instinct_ability',NULL),
            iif(c='class' AND t->>'monk' AND level=1,'monk',NULL),
            iif(c='class' AND t->>'kineticist' AND level<=2,'kinetic',NULL),
            {impulses}
            iif(c='ancestry' AND t->>'goblin','goblin',NULL),
            iif(c='ancestry' AND t->>'oread','oread',NULL)
          )) mode WHERE mode.value IS NOT NULL
          UNION ALL SELECT target,'surki' FROM heritage_choices WHERE slug='surki'
          UNION ALL SELECT target,'goblin_heritage' FROM heritage_choices WHERE slug='goblin'
        ) SELECT r.key,r.name_lookup_key,r.level,a.family FROM candidates a JOIN records r ON r.record_id=a.id WHERE {policy}",native=native_ancestry_definitions("?1"))
}

pub(super) fn allows_ancestry(
    mode: Terms,
    rarity: Option<&str>,
    size: Option<&str>,
    humanoid: bool,
) -> bool {
    match mode {
        Terms::Adaptive => humanoid && rarity == Some("common") && size == Some("med"),
        Terms::Remnants => humanoid && matches!(rarity, Some("common" | "uncommon")),
        _ => true,
    }
}

// Pair precedence applies only to prerequisites. A second, independent
// elective offer remains visible even when an award supplies the same item.
// A list addition is an offer for search, but has no choice to count here.
impl SqliteIndexReader {
    pub fn build_options(
        &self,
        keys: &BTreeSet<RecordKey>,
    ) -> Result<BTreeMap<RecordKey, BuildOptions>, IndexError> {
        if keys.is_empty() {
            return Ok(BTreeMap::new());
        }
        let mut args = vec![Value::Text(serde_json::to_string(keys)?)];
        let connections = connection_sql(Some(self), Traversal::Selections, None, &mut args)?;
        self.count_statement();
        let ancestry = self.native()?.prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM json_each(?1) k CROSS JOIN records r ON r.key=k.value WHERE r.source_type='ancestry')"
        )?.query_row([&args[0]],|row|row.get::<_,bool>(0))?;
        let native=self.family_pack_policy()?.filter(|_| ancestry).map(|packs|{
            let packs=parameter(&mut args,packs.into());
            let native=native_ancestry_definitions(&packs);
            format!("UNION ALL SELECT source,target,1 FROM (WITH {native} SELECT source,target FROM heritage_choices UNION ALL SELECT source,target FROM native_ancestry_feats)")
        }).unwrap_or_default();
        let sql=format!("WITH wanted AS MATERIALIZED (
            SELECT r.record_id id,r.key FROM json_each(?1) k JOIN records r ON r.key=k.value
          ), connections AS ({connections}),
          pairs AS (
            SELECT source,target,CASE kind WHEN 'prerequisite' THEN 0 WHEN 'class_archetype_dedication' THEN -2
             WHEN 'fixed_grant' THEN -1 WHEN 'scheduled_grant' THEN -1 ELSE 1 END role
            FROM connections WHERE kind <> 'slot'
            UNION ALL SELECT e.referenced_record_id,e.target_record_id,0 FROM wanted w
                JOIN progression_edges e ON e.referenced_record_id=w.id WHERE e.kind='prerequisite'
            UNION ALL SELECT e.source_record_id,e.target_record_id,iif(e.role='offers',1,-1)
                FROM wanted w JOIN progression_edges e ON e.source_record_id=w.id
                WHERE e.kind='award' AND (e.role IN ('grants','conditional_grants') OR
                  (e.role='offers' AND EXISTS (
                    SELECT 1 FROM record_progression g
                    WHERE g.record_id=e.owner_record_id AND g.part=e.grant_part
                      AND json_type(g.grant_json,'$.choice')='object'
                  )))
            UNION ALL SELECT w.id,t.record_id,1
             FROM record_progression p, json_each(p.companions_json) c,
                json_each(c.value,'$[1].paths') path,json_each(path.value) step
                JOIN wanted w ON w.key=json_extract(step.value,'$.source')
                JOIN records t ON t.key=json_extract(step.value,'$.target')
             WHERE p.part=0 AND p.companions_json IS NOT NULL
              AND json_extract(step.value,'$.kind') IN ('Choice','SpecialChoice')
            {native}
          )
          SELECT s.key,t.key,max(p.role)=1 OR min(p.role)=0,max(p.role=0),t.level=1 FROM wanted s JOIN pairs p ON p.source=s.id
            JOIN records t ON t.record_id=p.target WHERE p.source<>p.target GROUP BY s.id,t.record_id
            HAVING max(p.role)=1 OR (max(p.role)=0 AND min(p.role)>-2)
          UNION ALL SELECT s.key,NULL,count(DISTINCT c.witness),0,0
            FROM wanted s JOIN connections c ON c.source=s.id WHERE c.kind='slot' GROUP BY s.id");
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(&sql)?;
        let mut rows = stmt.query(params_from_iter(args))?;
        let mut map: BTreeMap<RecordKey, BuildOptions> = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let entry = map.entry(indexed_key(row.get(0)?)?).or_default();
            if matches!(row.get_ref(1)?, rusqlite::types::ValueRef::Null) {
                entry.separate_offers = row.get(2)?;
                continue;
            }
            let target = indexed_key(row.get(1)?)?;
            if row.get::<_, bool>(3)? {
                entry.dependents.insert(target.clone());
                if row.get::<_, Option<bool>>(4)? == Some(true) {
                    entry.starting.insert(target.clone());
                }
            }
            // A starting award suppresses an ordinary prerequisite, never an explicit offer.
            if row.get::<_, bool>(2)? {
                entry.elective.insert(target);
            }
        }
        Ok(map)
    }
}
