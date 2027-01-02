//! A collection denotes a category, never the terms of a particular offer.
//! Query scopes narrow which *collections* are built. A record visit still
//! returns their complete domains, including the other routes to a member.
use super::*;
use atlas_domain::{
    ActivationCondition, Advancement, BuildChoice, SpellAdvancement, SpellTradition,
};
use atlas_record::progression::{
    access::selectable::Pool as Selection,
    decisions::{Decision, Terms},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
mod decisions;
mod families;
mod selectors;
mod spells;
pub use spells::AncestryInnateSpells;
#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq, Eq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PoolKey {
    Ancestry(String),
    Heritages(RecordKey),
    Class(RecordKey),
    Archetype(RecordKey),
    General,
    Skill,
    Dedication,
    MulticlassDedication,
    Impulse(String),
    Lineage(String),
    Spellshape(RecordKey),
    Evolution,
    Armor,
    Decision(BuildChoice),
    Spells(SpellTradition),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PoolSource {
    Native,
    Heritage(SourceContentLocator),
    Decision(Decision),
    Selector {
        source: SourceContentLocator,
        mechanism: Box<AccessMechanism>,
    },
    Archetype,
    Spell {
        part: usize,
        step: usize,
        effect: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        qualification: Option<RecordKey>,
    },
}

impl PoolSource {
    /// Stable within the provider and canonical pool. Keep the exact
    /// declaration or slot, never notes or expanded membership.
    pub fn identity(&self) -> impl Serialize + '_ {
        #[derive(Serialize)]
        #[serde(rename_all = "snake_case")]
        enum Identity<'a> {
            Native,
            Heritage(&'a str),
            Decision(&'a Decision),
            Selector(&'a str, Option<Selection>),
            Archetype,
            Spell(usize, usize, usize),
            QualifiedSpell(usize, usize, usize, &'a RecordKey),
        }
        match self {
            Self::Native => Identity::Native,
            Self::Heritage(source) => Identity::Heritage(&source.field),
            Self::Decision(d) => Identity::Decision(d),
            Self::Selector { source, mechanism } => {
                // A multiclass selector is unique per provider. Reviewed
                // selectable slots may share a source field, as with the
                // two daily picks of Improved Flexibility.
                let slot = match mechanism.as_ref() {
                    AccessMechanism::Selectable { pool, .. } => Some(*pool),
                    _ => None,
                };
                Identity::Selector(&source.field, slot)
            }
            Self::Archetype => Identity::Archetype,
            Self::Spell {
                part,
                step,
                effect,
                qualification,
            } => match qualification {
                Some(source) => Identity::QualifiedSpell(*part, *step, *effect, source),
                None => Identity::Spell(*part, *step, *effect),
            },
        }
    }
}

#[derive(Clone, Copy)]
pub enum PoolQuery<'a> {
    Pool(&'a PoolKey),
    /// All collections offered by a record, independent of its memberships.
    Provider(&'a RecordKey),
    /// Include memberships, with base spell lists in place of reverse spell offers.
    Overview(&'a RecordKey),
    Record(&'a RecordKey),
    All,
}

#[derive(Debug, Default)]
pub struct PoolCatalog {
    pub pools: BTreeMap<PoolKey, PoolMembers>,
}

#[derive(Clone)]
pub(super) struct PoolProbe {
    owner: RecordKey,
    offered: BTreeSet<PoolKey>,
    memberships: BTreeSet<PoolKey>,
}

#[derive(Debug, Default)]
pub struct PoolMembers {
    pub members: BTreeSet<RecordKey>,
    pub offers: Vec<PoolOffer>,
    /// Probe-only candidates for individual offers that extend a list.
    /// Excluded from category membership, ordering and totals.
    off_list: BTreeSet<RecordKey>,
    /// Verified heritage supplying a native ancestry slug.
    pub native_evidence: Option<RecordKey>,
    order: BTreeMap<RecordKey, (Option<u8>, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolOffer {
    /// Independent selections from a single declaration open separate visits.
    pub separate_slot: bool,
    pub provider: RecordKey,
    pub source: PoolSource,
    pub selector: Option<IndexedFeatAccess>,
    pub ancestry: Option<(String, RecordKey)>,
    pub heritage_choice: bool,
    pub members: BTreeSet<RecordKey>,
    /// Journal routes are per member (including repeated offered levels).
    pub witnesses: BTreeMap<RecordKey, Vec<IndexedFeatAccess>>,
    pub spell: Option<PoolSpell>,
    /// Members requiring separate access, learning or a specific earlier choice.
    pub conditional_members: BTreeSet<RecordKey>,
}

/// Display name, base rank, rarity and traits for a spell option.
pub type SpellFacets = (String, u8, String, BTreeSet<String>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepertoireGift {
    pub spell_name: String,
    pub printed_rank: u8,
    pub provider: RecordKey,
    pub title: String,
    pub branch: Option<ActivationCondition>,
    pub off_list: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolSpell {
    /// Only printed-rank slices narrower than the whole offer. Compiled
    /// in the same batch as the ordinary list and shared across levels.
    pub rank_members: BTreeMap<u8, std::sync::Arc<BTreeSet<RecordKey>>>,
    pub supplier: Option<(RecordKey, usize, usize, usize)>,
    pub excluded_packs: Vec<String>,
    /// Provider-qualified milestone of the pick or of its triggering slot.
    pub scheduled_level: Option<u8>,
    pub condition: Option<ActivationCondition>,
    pub advancement: Advancement,
    /// Original lasting addition rule when an advanced feat supplies the slot.
    pub via: Option<RecordKey>,
    /// A specific, checked award of a new spell rank.
    pub trigger: Option<SpellAdvancement>,
    /// Possible off-list or noncommon spells, keyed by the exact member and
    /// granting class option. Additional branches stay attached to their witness.
    pub gifts: BTreeMap<RecordKey, Vec<RepertoireGift>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionDomain {
    pub source: SourceContentLocator,
    pub mechanism: AccessMechanism,
    pub members: BTreeSet<RecordKey>,
    pub pools: BTreeMap<PoolKey, BTreeSet<RecordKey>>,
    /// One heritage can independently establish multiple named traits.
    pub providers: BTreeMap<RecordKey, BTreeSet<PoolKey>>,
    pub universal: BTreeSet<RecordKey>,
}

impl PoolOffer {
    pub fn permission(route: &super::BuildRoute) -> Self {
        Self::new(
            route.provider.clone(),
            PoolSource::Decision(route.decision.clone()),
        )
    }
    pub fn grant_catalog(&mut self, members: &BTreeSet<RecordKey>) {
        self.members.clone_from(members);
        self.members.remove(&self.provider);
    }
    fn new(provider: RecordKey, source: PoolSource) -> Self {
        Self {
            provider,
            source,
            separate_slot: false,
            selector: None,
            ancestry: None,
            heritage_choice: false,
            members: BTreeSet::new(),
            witnesses: BTreeMap::new(),
            spell: None,
            conditional_members: BTreeSet::new(),
        }
    }
}

impl PoolMembers {
    // An offer can admit spells from outside its base list. Order those
    // candidates for a scoped visit without changing list membership.
    fn order_keys(&self) -> impl Iterator<Item = &RecordKey> {
        self.members.iter().chain(
            self.offers
                .iter()
                .filter(|o| spells::extends_tradition(o))
                .flat_map(|o| o.members.difference(&self.members)),
        )
    }
    pub fn ordered(&self, keys: &BTreeSet<RecordKey>) -> Vec<RecordKey> {
        let mut ordered: Vec<_> = keys
            .iter()
            .filter(|k| self.order.contains_key(*k))
            .collect();
        ordered.sort_by_key(|k| {
            let (level, name) = &self.order[*k];
            (level.is_none(), *level, name, *k)
        });
        ordered.into_iter().cloned().collect()
    }
    pub fn level(&self, key: &RecordKey) -> Option<u8> {
        self.order.get(key).and_then(|(level, _)| *level)
    }
}

impl PoolCatalog {
    pub(super) fn probe_for(&self, owner: &RecordKey) -> PoolProbe {
        PoolProbe {
            owner: owner.clone(),
            offered: self
                .from_provider(owner)
                .map(|(key, _)| key.clone())
                .collect(),
            memberships: self
                .pools
                .iter()
                .filter(|(_, pool)| pool.members.contains(owner) || pool.off_list.contains(owner))
                .map(|(key, _)| key.clone())
                .collect(),
        }
    }

    pub fn from_provider<'a>(
        &'a self,
        provider: &'a RecordKey,
    ) -> impl Iterator<Item = (&'a PoolKey, &'a PoolOffer)> {
        self.pools.iter().flat_map(move |(key, pool)| {
            pool.offers
                .iter()
                .filter(move |o| &o.provider == provider)
                .map(move |o| (key, o))
        })
    }
    pub fn memberships<'a>(&'a self, record: &'a RecordKey) -> impl Iterator<Item = &'a PoolKey> {
        self.pools
            .iter()
            .filter(move |(_, p)| p.members.contains(record))
            .map(|(k, _)| k)
    }
}

// The first pass over record anchors only probes candidate keys. It does
// not open other members, decode other grants or infer access by overlap.
struct Scope<'a> {
    pools: Option<&'a BTreeSet<PoolKey>>,
    records: Option<&'a BTreeSet<RecordKey>>,
    gift_target: Option<&'a RecordKey>,
    spell_provider: Option<&'a RecordKey>,
}
impl Scope<'_> {
    fn wants(&self, key: &PoolKey) -> bool {
        self.pools.is_none_or(|keys| keys.contains(key))
    }
    fn has(&self, f: impl Fn(&PoolKey) -> bool) -> bool {
        self.pools.is_none_or(|keys| keys.iter().any(f))
    }
    fn includes(&self, key: &RecordKey) -> bool {
        self.records.is_none_or(|keys| keys.contains(key))
    }
}

struct Builder<'a> {
    reader: &'a SqliteIndexReader,
    catalog: &'a BuildCatalog,
    packs: &'a str,
    scope: Scope<'a>,
    result: PoolCatalog,
    classes: BTreeMap<String, RecordKey>,
    ancestries: BTreeMap<String, RecordKey>,
    local: BTreeMap<String, BTreeSet<RecordKey>>,
}

impl<'a> Builder<'a> {
    fn new(
        reader: &'a SqliteIndexReader,
        catalog: &'a BuildCatalog,
        packs: &'a str,
        scope: Scope<'a>,
    ) -> Self {
        Self {
            reader,
            catalog,
            packs,
            scope,
            result: PoolCatalog::default(),
            classes: BTreeMap::new(),
            ancestries: BTreeMap::new(),
            local: BTreeMap::new(),
        }
    }
    fn read(
        reader: &'a SqliteIndexReader,
        catalog: &'a BuildCatalog,
        packs: &'a str,
        scope: Scope<'a>,
    ) -> Result<PoolCatalog, IndexError> {
        #[cfg(any(test, feature = "read-metrics"))]
        reader.record_progression_read(|m| {
            if scope.records.is_some() {
                m.provider_pool_probes += 1;
            } else {
                m.provider_pool_loads += 1;
            }
        });
        let mut b = Self::new(reader, catalog, packs, scope);
        if b.scope
            .has(|k| matches!(k, PoolKey::Class(_) | PoolKey::Spellshape(_)))
        {
            b.classes()?;
        }
        if b.scope
            .has(|k| matches!(k, PoolKey::Ancestry(_) | PoolKey::Heritages(_)))
        {
            b.ancestry()?;
        }
        if b.scope.has(|k| matches!(k, PoolKey::Archetype(_))) {
            b.archetypes()?;
        }
        b.facets(false)?;
        b.decisions()?;
        b.selectors()?;
        if b.scope.gift_target.is_some() || b.scope.has(|k| matches!(k, PoolKey::Spells(_))) {
            b.spells()?;
        }
        if b.scope.records.is_none() {
            b.order()?;
        }
        Ok(b.result)
    }

    fn order(&mut self) -> Result<(), IndexError> {
        let keys: BTreeSet<_> = self
            .result
            .pools
            .values()
            .flat_map(PoolMembers::order_keys)
            .collect();
        if keys.is_empty() {
            return Ok(());
        }
        self.reader.count_statement();
        let mut stmt=self.reader.native()?.prepare_cached(
            "SELECT r.key,CASE WHEN r.source_type='spell' THEN s.rank ELSE r.level END,r.name_lookup_key
             FROM json_each(?1) k JOIN records r ON r.key=k.value LEFT JOIN spell_projection s ON s.root_record_id=r.record_id")?;
        let mut rows = stmt.query([serde_json::to_string(&keys)?])?;
        let mut order = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let level = match row.get_ref(1)? {
                ValueRef::Integer(n) => u8::try_from(n).ok(),
                _ => None,
            };
            order.insert(
                indexed_key(row.get(0)?)?,
                (level, row.get::<_, Option<String>>(2)?.unwrap_or_default()),
            );
        }
        if order.len() != keys.len() {
            return Err(IndexError::Invalid("unavailable collection member".into()));
        }
        for pool in self.result.pools.values_mut() {
            pool.order = pool
                .order_keys()
                .map(|key| (key.clone(), order[key].clone()))
                .collect();
        }
        Ok(())
    }
}

impl SqliteIndexReader {
    /// Only build the base pools and journal offers needed by this selection.
    /// The provider and witnesses remain authoritative at each offered level.
    pub fn feat_slot_pools(
        &self,
        catalog: &BuildCatalog,
        base: &PoolKey,
    ) -> Result<PoolCatalog, IndexError> {
        let Some(packs) = self.family_pack_policy()? else {
            return Ok(PoolCatalog::default());
        };
        #[cfg(any(test, feature = "read-metrics"))]
        self.record_progression_read(|m| m.feat_slot_pool_loads += 1);
        let keys = BTreeSet::from([base.clone(), PoolKey::Dedication]);
        let mut b = Builder::new(
            self,
            catalog,
            &packs,
            Scope {
                pools: Some(&keys),
                gift_target: None,
                spell_provider: None,
                records: None,
            },
        );
        if matches!(base, PoolKey::Class(_)) {
            b.classes()?;
        }
        b.facets(matches!(base, PoolKey::General | PoolKey::Skill))?;
        if !matches!(base, PoolKey::General) {
            b.scope.pools = None;
            b.archetypes()?;
        }
        b.bind_catalog_members();
        b.order()?;
        Ok(b.result)
    }

    pub fn feat_role_keys(
        &self,
        role: atlas_record::progression::feat_slots::Role,
    ) -> Result<BTreeSet<RecordKey>, IndexError> {
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(
            "SELECT r.key FROM record_progression p JOIN records r USING(record_id)
          WHERE p.part=0 AND json_extract(p.membership_json,'$.feat')=json_extract(?1,'$')",
        )?;
        stmt.query_map([serde_json::to_string(&role)?], |row| {
            row.get::<_, String>(0)
        })?
        .map(|row| indexed_key(row?))
        .collect()
    }

    pub fn skill_associations(
        &self,
        keys: &BTreeSet<RecordKey>,
    ) -> Result<BTreeMap<RecordKey, BTreeSet<String>>, IndexError> {
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(
            "SELECT r.key, p.requirements_json, json_extract(p.membership_json,'$.associations')
            FROM json_each(?1) k JOIN records r ON r.key=k.value
            JOIN record_progression p ON p.record_id=r.record_id AND p.part=0
            WHERE json_extract(p.membership_json,'$.feat') IN ('skill','archetype_skill')",
        )?;
        let mut rows = stmt.query([serde_json::to_string(keys)?])?;
        let mut result = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let clauses: Vec<atlas_record::progression::PrerequisiteClause> = row
                .get::<_, Option<String>>(1)?
                .map(|s| serde_json::from_str(&s))
                .transpose()?
                .unwrap_or_default();
            let exceptions = row
                .get::<_, Option<String>>(2)?
                .map(|s| serde_json::from_str(&s))
                .transpose()?
                .unwrap_or_default();
            result.insert(
                indexed_key(row.get(0)?)?,
                atlas_record::progression::feat_slots::associations(&clauses, exceptions),
            );
        }
        Ok(result)
    }
    // Discover offered and joined collections together. Their full member
    // lists and offers still use the individual record's catalog.
    pub(super) fn probe_pools(
        &self,
        catalog: &BuildCatalog,
        packs: Option<&str>,
        records: &BTreeSet<RecordKey>,
    ) -> Result<PoolCatalog, IndexError> {
        let Some(packs) = packs else {
            return Ok(PoolCatalog::default());
        };
        Builder::read(
            self,
            catalog,
            packs,
            Scope {
                pools: None,
                records: Some(records),
                gift_target: None,
                spell_provider: None,
            },
        )
    }

    pub fn progression_pools(
        &self,
        catalog: &BuildCatalog,
        query: PoolQuery<'_>,
    ) -> Result<PoolCatalog, IndexError> {
        let Some(packs) = self.family_pack_policy()? else {
            return Ok(PoolCatalog::default());
        };
        let gift_target = match query {
            PoolQuery::Record(key) if key.pack().as_str() == "spells-srd" => Some(key),
            _ => None,
        };
        let wanted = match query {
            PoolQuery::All => None,
            PoolQuery::Pool(key) => Some(BTreeSet::from([key.clone()])),
            PoolQuery::Record(record)
            | PoolQuery::Provider(record)
            | PoolQuery::Overview(record) => {
                let probe = match catalog.pool_probe.as_ref() {
                    Some(probe) if &probe.owner == record => probe.clone(),
                    _ => self
                        .probe_pools(catalog, Some(&packs), &BTreeSet::from([record.clone()]))?
                        .probe_for(record),
                };
                let mut wanted = probe.offered;
                if !matches!(query, PoolQuery::Provider(_)) {
                    wanted.extend(probe.memberships);
                }
                // Focus spells and rituals normally have no list membership.
                // Avoid reading the full catalog unless a gift could add one.
                if wanted.is_empty()
                    && (gift_target.is_none() || !self.may_have_repertoire_gift(record)?)
                {
                    return Ok(PoolCatalog::default());
                }
                Some(wanted)
            }
        };
        Builder::read(
            self,
            catalog,
            &packs,
            Scope {
                pools: wanted.as_ref(),
                gift_target,
                spell_provider: match query {
                    PoolQuery::Provider(key) | PoolQuery::Overview(key) => Some(key),
                    _ => None,
                },
                records: None,
            },
        )
    }

    pub fn progression_pool_memberships(
        &self,
        catalog: &BuildCatalog,
        keys: &BTreeSet<RecordKey>,
    ) -> Result<BTreeMap<RecordKey, BTreeSet<PoolKey>>, IndexError> {
        if keys.is_empty() {
            return Ok(BTreeMap::new());
        }
        let probe = self.probe_pools(catalog, self.family_pack_policy()?.as_deref(), keys)?;
        let mut result = BTreeMap::<_, BTreeSet<_>>::new();
        for (key, pool) in probe.pools {
            for member in pool.members {
                result.entry(member).or_default().insert(key.clone());
            }
        }
        Ok(result)
    }
}
