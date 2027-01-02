//! A checked selector retains its own domain before being intersected
//! with a class, ancestry or other independently addressable collection.
use super::super::selectable::{SelectorTerms, UNIVERSAL};
use super::*;

impl SqliteIndexReader {
    pub fn selection_domains(
        &self,
        provider: &RecordKey,
    ) -> Result<Vec<SelectionDomain>, IndexError> {
        if !self.progression_pack_applies(provider) {
            return Ok(Vec::new());
        }
        let Some(packs) = self.family_pack_policy()? else {
            return Ok(Vec::new());
        };
        let terms = self.selector_terms(Some(provider))?;
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let catalog = BuildCatalog::default();
        let mut builder = Builder::new(
            self,
            &catalog,
            &packs,
            Scope {
                pools: None,
                records: None,
                gift_target: None,
                spell_provider: None,
            },
        );
        let mut classes = false;
        let mut ancestry = false;
        let mut other = false;
        for term in &terms {
            for slot in &term.slots {
                match selection(slot)? {
                    Selection::NaturalAmbition
                    | Selection::CombatFlexibility
                    | Selection::ImprovedFlexibilityFirst
                    | Selection::ImprovedFlexibilitySecond => classes = true,
                    Selection::AdoptedAncestry
                    | Selection::AncestralParagon
                    | Selection::ElfAtavism => ancestry = true,
                    Selection::GeneralTraining | Selection::Multitalented => other = true,
                }
            }
        }
        if classes {
            builder.classes()?;
        }
        if ancestry {
            builder.ancestry()?;
        }
        if other {
            builder.facets(false)?;
        }
        builder.domains(terms)
    }
}

fn selection(mechanism: &AccessMechanism) -> Result<Selection, IndexError> {
    match mechanism {
        AccessMechanism::Selectable { pool, .. } => Ok(*pool),
        _ => Err(IndexError::Invalid("unexpected selector mechanism".into())),
    }
}

impl Builder<'_> {
    fn applies(&self, pool: Selection, key: &PoolKey) -> bool {
        match pool {
            Selection::NaturalAmbition => matches!(key, PoolKey::Class(_)),
            Selection::AncestralParagon => matches!(key, PoolKey::Ancestry(_)),
            Selection::ElfAtavism => {
                matches!(key,PoolKey::Heritages(k) if self.ancestries.get("elf")==Some(k))
            }
            Selection::GeneralTraining => *key == PoolKey::General,
            Selection::Multitalented => *key == PoolKey::MulticlassDedication,
            Selection::CombatFlexibility
            | Selection::ImprovedFlexibilityFirst
            | Selection::ImprovedFlexibilitySecond => {
                matches!(key,PoolKey::Class(k) if self.classes.get("fighter")==Some(k))
            }
            // The immediate answer is an ancestry. Its decision is separately
            // bound to each native pool, never to the heritage choices.
            Selection::AdoptedAncestry => false,
        }
    }

    fn domains(&self, terms: Vec<SelectorTerms>) -> Result<Vec<SelectionDomain>, IndexError> {
        let mut domains = BTreeMap::new();
        for t in &terms {
            for slot in &t.slots {
                let pool = selection(slot)?;
                let mut providers = BTreeMap::<_, BTreeSet<_>>::new();
                let mut pools = BTreeMap::new();
                for (key, collection) in &self.result.pools {
                    if !self.applies(pool, key) {
                        continue;
                    }
                    for offer in &collection.offers {
                        if matches!(offer.source, PoolSource::Native | PoolSource::Heritage(_)) {
                            providers
                                .entry(offer.provider.clone())
                                .or_default()
                                .insert(key.clone());
                        }
                    }
                    pools.insert(key.clone(), BTreeSet::new());
                }
                domains.insert(
                    (t.source.record.clone(), pool),
                    SelectionDomain {
                        source: t.source.clone(),
                        mechanism: slot.clone(),
                        members: BTreeSet::new(),
                        pools,
                        providers,
                        universal: BTreeSet::new(),
                    },
                );
            }
        }
        if self.scope.records.is_none() && !domains.is_empty() {
            let mut parameters = Vec::new();
            let packs = parameter(&mut parameters, self.packs.to_owned().into());
            if let Some(edges) =
                self.reader
                    .selection_terms_sql(&packs, terms, &mut parameters, false, true)?
            {
                let sql=format!("SELECT s.key,json_extract(e.mechanism,'$.pool'),f.key,
                    CASE WHEN json_extract(e.mechanism,'$.pool')='ancestral_paragon' THEN ({UNIVERSAL}) ELSE 0 END
                    FROM ({edges}) e JOIN records s ON s.record_id=e.source JOIN records f ON f.record_id=e.target");
                self.reader.count_statement();
                let mut stmt = self.reader.native()?.prepare_cached(&sql)?;
                let mut rows = stmt.query(params_from_iter(parameters))?;
                while let Some(row) = rows.next()? {
                    let pool: Selection =
                        serde_json::from_value(serde_json::Value::String(row.get(1)?))?;
                    let owner = indexed_key(row.get(0)?)?;
                    let member = indexed_key(row.get(2)?)?;
                    let domain = domains
                        .get_mut(&(owner, pool))
                        .ok_or_else(|| IndexError::Invalid("unbound selector result".into()))?;
                    if row.get::<_, bool>(3)? {
                        domain.universal.insert(member.clone());
                    }
                    domain.members.insert(member);
                }
            }
            for domain in domains.values_mut() {
                for (key, members) in &mut domain.pools {
                    *members = domain
                        .members
                        .intersection(&self.result.pools[key].members)
                        .cloned()
                        .collect();
                }
            }
        }
        Ok(domains.into_values().collect())
    }

    pub(super) fn selectors(&mut self) -> Result<(), IndexError> {
        if !self.scope.has(|k| {
            matches!(
                k,
                PoolKey::Ancestry(_)
                    | PoolKey::Heritages(_)
                    | PoolKey::Class(_)
                    | PoolKey::General
                    | PoolKey::MulticlassDedication
            )
        }) {
            return Ok(());
        }
        let mut terms = self.reader.selector_terms(None)?;
        let separate = terms
            .iter()
            .filter(|term| term.separate_offers())
            .map(|term| term.source.record.clone())
            .collect::<BTreeSet<_>>();
        terms.retain_mut(|term| {
            term.slots.retain(|slot| {
                selection(slot)
                    .is_ok_and(|pool| self.result.pools.keys().any(|key| self.applies(pool, key)))
            });
            !term.slots.is_empty()
                && self.scope.includes(&term.source.record)
                && self.reader.progression_pack_applies(&term.source.record)
        });
        for domain in self.domains(terms)? {
            for (key, members) in domain.pools {
                let source = PoolSource::Selector {
                    source: domain.source.clone(),
                    mechanism: Box::new(domain.mechanism.clone()),
                };
                let mut offer = PoolOffer::new(domain.source.record.clone(), source);
                offer.separate_slot = separate.contains(&offer.provider);
                offer.members = members;
                self.result
                    .pools
                    .get_mut(&key)
                    .ok_or_else(|| IndexError::Invalid("missing selectable feat pool".into()))?
                    .offers
                    .push(offer);
            }
        }
        Ok(())
    }
}
