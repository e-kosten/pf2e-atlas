//! Access to a base spell list does not grant every spell on it. A
//! lasting pick has a checked benefit and its own qualified subset.
use super::*;
use crate::{
    prepared_progression::bodies,
    query::{compiler::compile_node, validate_query},
};
use atlas_domain::{Capability, Effect, SpellAdvancementEffect as Benefit};
use atlas_record::progression::spell_list_predicate;

use atlas_domain::{RepertoireGrant, SpellListFilter};
pub(super) fn extends_tradition(offer: &PoolOffer) -> bool {
    matches!(offer.spell.as_ref().map(|s| &s.advancement),Some(Advancement::Spell(s)) if s.effect.pick().is_some_and(|p|p.filter==SpellListFilter::FeyGift))
        || offer.spell.as_ref().is_some_and(|s| !s.gifts.is_empty())
}

use atlas_domain::{QueryExpression, QueryPredicate};

fn base(tradition: SpellTradition, limit: SpellListFilter) -> QueryPredicate {
    let mut predicate = spell_list_predicate(tradition, None);
    if let QueryExpression::AllOf { children } = &mut predicate.expression {
        atlas_record::progression::qualify_spell_pool(children, limit);
    }
    predicate
}

impl PoolSpell {
    /// Resolve the same checked branch for membership and for a Search action.
    /// Only a Graph rank can narrow a published opportunity here.
    pub fn candidates(
        &self,
        tradition: SpellTradition,
        graph_rank: Option<u8>,
    ) -> Option<QueryPredicate> {
        // The editable destination needs exact keys only for exceptions.
        // Including already eligible gifts would pin those spells even
        // after the reader changes the ordinary tradition filter.
        self.domain(
            tradition,
            graph_rank,
            self.gifts
                .iter()
                .filter(|(_, grants)| grants.iter().any(|g| g.off_list))
                .map(|(key, _)| key),
        )
    }

    fn domain<'a>(
        &self,
        tradition: SpellTradition,
        graph_rank: Option<u8>,
        exceptions: impl Iterator<Item = &'a RecordKey>,
    ) -> Option<QueryPredicate> {
        match &self.advancement {
            Advancement::Spell(spell) if spell.tradition == Some(tradition) => {
                let Some(rule) = spell.effect.pick() else {
                    return None;
                };
                atlas_record::progression::spell_choice_predicate(
                    tradition,
                    rule,
                    graph_rank,
                    exceptions,
                    &self.excluded_packs,
                )
            }
            Advancement::Capability(c)
                if c.target == (Capability::SpellList { tradition }) && graph_rank.is_none() =>
            {
                Some(spell_list_predicate(tradition, None))
            }
            _ => None,
        }
    }

    fn is_innate(&self) -> bool {
        let Advancement::Spell(spell) = &self.advancement else {
            return false;
        };
        matches!(spell.effect.pick(),Some(rule) if rule.change == atlas_domain::SpellChange::Innate)
    }

    pub fn is_selection(&self) -> bool {
        matches!(self.advancement, Advancement::Spell(_))
    }
    pub fn is_immediate(&self) -> bool {
        self.is_selection()
            && self.advancement.level().is_none()
            && self.trigger.as_ref().is_none_or(|s| s.level.is_none())
    }
}

impl PoolOffer {
    fn spell_witness(&self) -> Result<&PoolSpell, IndexError> {
        self.spell
            .as_ref()
            .ok_or_else(|| IndexError::Invalid("missing spell witness".into()))
    }

    fn spell_tradition(&self) -> Result<SpellTradition, IndexError> {
        match self.spell_witness()?.advancement.target() {
            Capability::SpellList { tradition } | Capability::Spellcasting { tradition } => {
                Ok(tradition)
            }
            _ => Err(IndexError::Invalid("missing spell tradition".into())),
        }
    }
}

pub(super) const TRADITIONS: [SpellTradition; 4] = [
    SpellTradition::Arcane,
    SpellTradition::Divine,
    SpellTradition::Occult,
    SpellTradition::Primal,
];

#[derive(Default)]
struct List {
    members: BTreeSet<RecordKey>,
    common: BTreeSet<RecordKey>,
}

// Batch equal predicates once. The displayed group and the decision
// allowance remain distinct even where their candidate sets are identical.
#[derive(Default)]
struct Lists(Vec<(QueryPredicate, List)>);

impl Lists {
    fn request(&mut self, predicate: QueryPredicate) -> usize {
        if let Some(index) = self.0.iter().position(|(p, _)| *p == predicate) {
            return index;
        }
        self.0.push((predicate, List::default()));
        self.0.len() - 1
    }

    /// Keep each offer paired with its compiled domain through the batch.
    fn apply<'a>(
        &mut self,
        reader: &SqliteIndexReader,
        packs: &str,
        offers: impl Iterator<Item = &'a mut PoolOffer>,
    ) -> Result<(), IndexError> {
        let mut pending = Vec::new();
        for offer in offers {
            let spell = offer.spell_witness()?;
            let tradition = offer.spell_tradition()?;
            let missing = || IndexError::Invalid("missing spell selection".into());
            let predicate = spell
                .domain(tradition, None, spell.gifts.keys())
                .ok_or_else(missing)?;
            let ordinary = if spell.gifts.is_empty() {
                None
            } else {
                Some(
                    self.request(
                        spell
                            .domain(tradition, None, std::iter::empty())
                            .ok_or_else(missing)?,
                    ),
                )
            };
            let mut slices = Vec::new();
            if let Advancement::Spell(source) = &spell.advancement
                && let Some(rule) = source.effect.pick()
                && let Some((rank, true)) = rule.graph_rank()
            {
                for r in 0..=rank {
                    if let Some(domain) = spell.domain(tradition, Some(r), spell.gifts.keys()) {
                        slices.push((r, self.request(domain)));
                    }
                }
            }
            pending.push((self.request(predicate), ordinary, slices, offer));
        }
        self.load(reader, None, packs)?;
        let mut shared = BTreeMap::new();
        for (index, ordinary, slices, offer) in pending {
            if let Some(spell) = offer.spell.as_mut() {
                for (rank, id) in slices {
                    let members = shared
                        .entry(id)
                        .or_insert_with(|| std::sync::Arc::new(self.0[id].1.members.clone()));
                    spell.rank_members.insert(rank, members.clone());
                }
            }
            self.0[index]
                .1
                .apply(offer, ordinary.map(|i| &self.0[i].1))?;
        }
        Ok(())
    }

    fn load(
        &mut self,
        reader: &SqliteIndexReader,
        keys: Option<&BTreeSet<RecordKey>>,
        packs: &str,
    ) -> Result<(), IndexError> {
        if self.0.is_empty() {
            return Ok(());
        }
        let mut params = vec![];
        let policy = admitted_pack("r", &parameter(&mut params, packs.to_owned().into()));
        let from = if let Some(keys) = keys {
            format!(
                "json_each({}) k CROSS JOIN records r ON r.key=k.value
                    CROSS JOIN spell_projection s ON s.root_record_id=r.record_id",
                parameter(&mut params, serde_json::to_string(keys)?.into())
            )
        } else {
            "spell_projection s CROSS JOIN records r ON r.record_id=s.root_record_id".to_owned()
        };
        // Each domain is a conjunction. Evaluate shared Search clauses once per
        // spell, keeping nested alternatives (such as Fey gifts) intact.
        let mut clauses = Vec::new();
        let mut domains = Vec::new();
        let mut predicates = Vec::new();
        for (predicate, _) in &self.0 {
            let query = validate_query(predicate).map_err(|e| IndexError::Invalid(e.message))?;
            let atlas_domain::QueryExpression::AllOf { children } = &query.predicate().expression
            else {
                return Err(IndexError::Invalid(
                    "Expected a spell list conjunction".into(),
                ));
            };
            let mut domain = Vec::with_capacity(children.len());
            for child in children {
                if let Some(index) = clauses.iter().position(|p| p == child) {
                    domain.push(index);
                } else {
                    let filter = compile_node(child, None, Some(reader), &mut params)?;
                    domain.push(clauses.len());
                    clauses.push(child.clone());
                    predicates.push(format!("({filter}) IS TRUE"));
                }
            }
            domains.push(domain);
        }
        let columns = predicates.join(",");
        let sql = format!(
            "SELECT r.key,coalesce(r.rarity_state='value' AND r.rarity='common',0),{columns}
             FROM {from} WHERE r.document_kind!='Macro' AND {policy}"
        );
        reader.count_statement();
        let mut stmt = reader.native()?.prepare_cached(&sql)?;
        let mut rows = stmt.query(params_from_iter(params))?;
        let mut matches = vec![false; clauses.len()];
        while let Some(row) = rows.next()? {
            for (i, matched) in matches.iter_mut().enumerate() {
                *matched = row.get(2 + i)?;
            }
            for (domain, (_, list)) in domains.iter().zip(&mut self.0) {
                if !domain.iter().all(|&i| matches[i]) {
                    continue;
                }
                let member = indexed_key(row.get(0)?)?;
                if keys.is_none() && row.get::<_, bool>(1)? {
                    list.common.insert(member.clone());
                }
                list.members.insert(member);
            }
        }
        Ok(())
    }
}

impl SqliteIndexReader {
    /// An open list choice can grant a temporary use (for example a spell
    /// stored in an item). Only lasting sources can supply access or slots.
    /// The ledger rule below still has to describe a searchable list pick.
    fn spell_rules(
        &self,
        providers: Option<&BTreeSet<RecordKey>>,
        packs: &str,
    ) -> Result<Vec<PoolOffer>, IndexError> {
        let excluded_packs =
            serde_json::from_str::<BTreeMap<String, serde::de::IgnoredAny>>(packs)?
                .into_keys()
                .collect::<Vec<_>>();
        let policy = admitted_pack("r", "?1");
        let filter = if providers.is_some() {
            "AND o.owner_record_id IN
                (SELECT r.record_id FROM json_each(?2) k JOIN records r ON r.key=k.value)"
        } else {
            ""
        };
        let sql=format!("SELECT r.key,o.grant_part,o.step_index,o.effect_index,o.operation
             FROM progression_outcomes o JOIN records r ON r.record_id=o.owner_record_id
             WHERE (o.duration='permanent' OR (o.operation='spell_rule' AND o.selection='open'))
             AND (o.operation IN ('spellbook_cantrips','repertoire_cantrips','innate_cantrip',
               'spellbook_additions','repertoire_additions','spell_slot','spell_rule')
               OR (o.operation='grant' AND json_extract(o.target_subject,'$.target.kind')='spell_list'))
             {filter} AND {policy} ORDER BY r.name_lookup_key,r.key,o.ordinal");
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(&sql)?;
        // A later tier may use an earlier learning rule. Read only its
        // declared supplier, then keep that supplier's own slots out of
        // this provider-specific projection.
        let selectors = &self.selector_catalog()?.spells;
        let learning = |k: &RecordKey| selectors.get(k).and_then(|s| s.learning.as_ref());
        let owners = providers.map(|keys| {
            let mut owners = keys.clone();
            owners.extend(
                keys.iter()
                    .filter_map(|key| learning(key).map(|l| &l.supplier))
                    .cloned(),
            );
            owners
        });
        let providers_json = serde_json::to_string(&owners)?;
        let mut rows = stmt.query(params_from_iter(
            std::iter::once(packs).chain(providers.map(|_| providers_json.as_str())),
        ))?;
        let mut addresses = vec![];
        let mut parts = BTreeSet::new();
        let mut any = false;
        while let Some(row) = rows.next()? {
            let key = (indexed_key(row.get(0)?)?, row.get::<_, usize>(1)?);
            parts.insert(key.clone());
            any |= providers.is_none_or(|p| p.contains(&key.0));
            addresses.push((key, row.get::<_, usize>(2)?, row.get::<_, usize>(3)?));
        }
        if !any {
            return Ok(vec![]);
        }
        self.count_statement();
        let grants = bodies(self.native()?, &parts)?;
        let mut rules = vec![];
        let mut additions = vec![];
        for ((provider, part), step, effect) in addresses {
            let Some(occurrence) = grants
                .get(&(provider.clone(), part))
                .and_then(|body| body.grant.steps.get(step))
            else {
                return Err(IndexError::Invalid("missing spell grant".into()));
            };
            let Some(Effect::Advancement(change)) = occurrence.effects.get(effect) else {
                return Err(IndexError::Invalid("missing spell outcome".into()));
            };
            match change.as_ref() {
                Advancement::Capability(c) if matches!(c.target, Capability::SpellList { .. }) => {}
                Advancement::Spell(s) => match s.effect {
                    Benefit::RankAdditions { .. } if s.archetype.is_some() => {
                        additions.push((provider, s, occurrence, (part, step, effect)));
                        continue;
                    }
                    _ if s.effect.pick().is_some() && s.tradition.is_some() => {}
                    Benefit::SpellSlot { .. } => {}
                    _ => continue,
                },
                _ => continue,
            }
            if providers.is_some_and(|p| !p.contains(&provider)) {
                continue;
            }
            let spell = PoolSpell {
                rank_members: BTreeMap::new(),
                excluded_packs: excluded_packs.clone(),
                scheduled_level: change.scheduled_level(occurrence.timing),
                condition: occurrence.condition.clone(),
                advancement: *change.clone(),
                via: None,
                supplier: None,
                trigger: None,
                gifts: BTreeMap::new(),
            };
            rules.push((
                occurrence,
                provider,
                PoolSource::Spell {
                    part,
                    step,
                    effect,
                    qualification: None,
                },
                spell,
            ));
        }
        // A slot by itself never creates a pick. Match only a unique ongoing
        // addition at the declared supplier with the same entry, guard, mode and tradition.
        let mut checked = Vec::with_capacity(rules.len());
        for (trigger, provider, address, mut spell) in rules {
            let Advancement::Spell(slot) = &spell.advancement else {
                checked.push((provider, address, spell));
                continue;
            };
            if !matches!(slot.effect, Benefit::SpellSlot { .. }) {
                checked.push((provider, address, spell));
                continue;
            }
            let Some(terms) = learning(&provider) else {
                continue;
            };
            let owner = &terms.supplier;
            let mut matched = additions.iter().filter(|(source, s, addition, _)| {
                source == owner && terms.matches_supplier(trigger, slot, addition, s)
            });
            let Some((source, addition, _, (part, step, effect))) = matched.next() else {
                return Err(IndexError::Invalid(format!(
                    "Invalid learning supplier {owner} for {provider}"
                )));
            };
            if matched.next().is_some() {
                return Err(IndexError::Invalid(format!(
                    "Invalid learning supplier {owner} for {provider}"
                )));
            }
            if source != &provider {
                spell.via = Some(source.clone())
            }
            spell.supplier = Some((source.clone(), *part, *step, *effect));
            spell.trigger = Some(slot.clone());
            let Some(learning) = terms.triggered_learning(slot, addition) else {
                return Err(IndexError::Invalid(format!(
                    "Invalid learning supplier {owner} for {provider}"
                )));
            };
            spell.advancement = Advancement::Spell(learning);
            checked.push((provider, address, spell));
        }
        let mut rules = checked;
        self.attach_gifts(rules.iter_mut().map(|(_, _, spell)| spell), packs)?;
        let mut offers = Vec::with_capacity(rules.len());
        for (provider, source, spell) in rules {
            if let Some((required, advancement, condition)) =
                learning(&provider).and_then(|terms| {
                    terms.fey_archetype_option(&spell.advancement, spell.condition.as_ref())
                })
                && let PoolSource::Spell {
                    part, step, effect, ..
                } = source
            {
                let mut alternate = PoolOffer::new(
                    provider.clone(),
                    PoolSource::Spell {
                        part,
                        step,
                        effect,
                        qualification: Some(required.clone()),
                    },
                );
                alternate.spell = Some(PoolSpell {
                    advancement,
                    condition: Some(condition),
                    ..spell.clone()
                });
                offers.push(alternate);
            }
            let mut offer = PoolOffer::new(provider, source);
            offer.spell = Some(spell);
            offers.push(offer);
        }
        Ok(offers)
    }

    /// The selected class option may extend the archetype list. Read only
    /// legal, published pairs, once for all matching tiers and traditions.
    fn attach_gifts<'a>(
        &self,
        spells: impl Iterator<Item = &'a mut PoolSpell>,
        packs: &str,
    ) -> Result<(), IndexError> {
        let mut eligible = spells
            .filter_map(|spell| {
                let Advancement::Spell(source) = &spell.advancement else {
                    return None;
                };
                let Some(rule) = source.effect.pick() else {
                    return None;
                };
                rule.filter.includes_repertoire_gifts().then_some((
                    rule.filter,
                    source.tradition?,
                    rule.learned_rank,
                    spell,
                ))
            })
            .collect::<Vec<_>>();
        if eligible.is_empty() {
            return Ok(());
        }
        let provider = admitted_pack("b", "?1");
        let spell = admitted_pack("s", "?1");
        let sql = format!("SELECT b.key,s.key,b.name,s.name,p.rank,o.grant_part,o.step_index,o.effect_index
             FROM progression_outcomes o JOIN records b ON b.record_id=o.owner_record_id
             JOIN records s ON s.key=o.target_subject JOIN spell_projection p ON p.root_record_id=s.record_id
             WHERE o.operation='spell_receipt' AND o.spell_benefit='repertoire'
             AND b.pack_id='classfeatures' AND {provider} AND {spell} ORDER BY b.name_lookup_key,b.key");
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(&sql)?;
        let mut rows = stmt.query([packs])?;
        let mut parts = BTreeSet::new();
        let mut addresses = Vec::new();
        while let Some(row) = rows.next()? {
            let part = (indexed_key(row.get(0)?)?, row.get::<_, usize>(5)?);
            parts.insert(part.clone());
            let gift = RepertoireGift {
                spell_name: row.get(3)?,
                printed_rank: row.get(4)?,
                provider: part.0.clone(),
                title: row.get(2)?,
                branch: None,
                off_list: false,
            };
            addresses.push((
                part,
                indexed_key(row.get(1)?)?,
                row.get(6)?,
                row.get(7)?,
                gift,
            ));
        }
        if parts.is_empty() {
            return Ok(());
        }
        self.count_statement();
        let grants = bodies(self.native()?, &parts)?;
        for (part, target, step, effect, mut gift) in addresses {
            let award = grants
                .get(&part)
                .and_then(|g| g.award(atlas_domain::EffectAddress(part.1, step, effect)))
                .filter(|a| a.receipt.target == target)
                .ok_or_else(|| IndexError::Invalid("Missing repertoire receipt".into()))?;
            use atlas_domain::{
                ActivationCondition as Guard, GuardTest, SpellBenefit, SpellOrigin, SpellRank,
            };
            let (limit, learned, fixed) = match award.receipt.spell {
                Some(SpellBenefit::Repertoire { rank }) => (
                    SpellListFilter::ConsciousMindGiftPool,
                    SpellRank::Exact { rank },
                    Some(SpellTradition::Occult),
                ),
                Some(SpellBenefit::RepertoireEntry {
                    origin,
                    learned_rank,
                    grant,
                    ..
                }) => {
                    let limit = match grant {
                        RepertoireGrant::Gift => SpellListFilter::BloodlineGiftPool,
                        RepertoireGrant::MysteryGift => SpellListFilter::MysteryGiftPool,
                        _ => continue,
                    };
                    let fixed = match origin {
                        SpellOrigin::Class { tradition } => Some(tradition),
                        SpellOrigin::SelectedTradition => None,
                        _ => continue,
                    };
                    (limit, learned_rank, fixed)
                }
                _ => continue,
            };
            let prior = |term: &Guard| {
                matches!(
                    term,
                    Guard::Test(GuardTest::PriorSelection { .. }) | Guard::Any(_)
                )
            };
            gift.branch = match award.condition {
                Some(Guard::All(guards)) => guards.into_iter().find(prior),
                condition => condition.filter(prior),
            };
            for (pool, tradition, rank, offer) in &mut eligible {
                if *pool != limit || *rank != learned || fixed.is_some_and(|t| *tradition != t) {
                    continue;
                }
                if fixed.is_none()
                    && let Some(Guard::Test(GuardTest::PriorSelection { value, .. })) = &gift.branch
                    && value != tradition.as_str()
                {
                    continue;
                }
                offer
                    .gifts
                    .entry(target.clone())
                    .or_default()
                    .push(gift.clone());
            }
        }
        Ok(())
    }

    pub(super) fn may_have_repertoire_gift(&self, target: &RecordKey) -> Result<bool, IndexError> {
        self.count_statement();
        Ok(self.native()?.prepare_cached("SELECT EXISTS(SELECT 1 FROM progression_outcomes WHERE operation='spell_receipt' AND spell_benefit='repertoire' AND target_subject=?)")?.query_row([target.to_string()],|r|r.get(0))?)
    }

    pub fn immediate_spell_offers(
        &self,
        providers: &BTreeSet<RecordKey>,
    ) -> Result<Vec<PoolOffer>, IndexError> {
        if providers.is_empty() {
            return Ok(vec![]);
        }
        let Some(packs) = self.family_pack_policy()? else {
            return Ok(vec![]);
        };
        self.filtered_spell_offers(providers, &packs, PoolSpell::is_immediate)
    }

    fn filtered_spell_offers(
        &self,
        providers: &BTreeSet<RecordKey>,
        packs: &str,
        accepts: impl Fn(&PoolSpell) -> bool,
    ) -> Result<Vec<PoolOffer>, IndexError> {
        let mut offers = self.spell_rules(Some(providers), packs)?;
        offers.retain(|o| o.spell.as_ref().is_some_and(&accepts));
        Lists::default().apply(self, packs, offers.iter_mut())?;
        offers.retain(|o| !o.members.is_empty());
        Ok(offers)
    }
}

impl List {
    fn apply(&self, offer: &mut PoolOffer, ordinary: Option<&List>) -> Result<(), IndexError> {
        let spell = offer.spell_witness()?;
        let Advancement::Spell(benefit) = &spell.advancement else {
            offer.members.clone_from(&self.members);
            return Ok(());
        };
        if let Some(rule) = benefit.effect.pick() {
            let members = self.members.clone();
            if rule.pool != atlas_domain::SpellPool::Common {
                let mut conditional: BTreeSet<_> =
                    members.difference(&self.common).cloned().collect();
                let spell = offer
                    .spell
                    .as_mut()
                    .ok_or_else(|| IndexError::Invalid("missing spell witness".into()))?;
                for (target, gifts) in &mut spell.gifts {
                    if ordinary.is_some_and(|l| !l.members.contains(target))
                        && members.contains(target)
                    {
                        conditional.insert(target.clone());
                        for gift in gifts {
                            gift.off_list = true;
                        }
                    }
                }
                if matches!(
                    rule.filter,
                    SpellListFilter::Damage {
                        deals_damage: false
                    }
                ) {
                    // The damage field cannot rule out other direct harm.
                    conditional.clone_from(&members);
                }
                offer.conditional_members = conditional;
            }
            offer.members = members;
            return Ok(());
        }
        Err(IndexError::Invalid("Not a spell selection".into()))
    }
}

impl Builder<'_> {
    pub(super) fn spells(&mut self) -> Result<(), IndexError> {
        let mut offers = BTreeMap::<_, Vec<_>>::new();
        // A provider read needs its complete lists but only its own offers.
        // A record probe, in contrast, also limits which members are loaded.
        let provider = self
            .scope
            .spell_provider
            .map(|key| BTreeSet::from([key.clone()]));
        let owners = provider.as_ref().or(self.scope.records);
        for offer in self.reader.spell_rules(owners, self.packs)? {
            let tradition = offer.spell_tradition()?;
            offers.entry(tradition).or_default().push(offer);
        }
        let mut lists = Lists::default();
        let wanted = TRADITIONS
            .into_iter()
            .filter(|&t| {
                // An off-list gift opens just the matching traditions. Use the
                // admitted offers themselves so the probe and award cannot drift.
                self.scope.wants(&PoolKey::Spells(t))
                    || self.scope.gift_target.is_some_and(|key| {
                        offers.get(&t).is_some_and(|paths| {
                            paths.iter().any(|o| {
                                o.spell.as_ref().is_some_and(|s| s.gifts.contains_key(key))
                            })
                        })
                    })
            })
            .collect::<Vec<_>>();
        offers.retain(|tradition, _| wanted.contains(tradition));
        let domains: Vec<_> = wanted
            .into_iter()
            .map(|t| (t, lists.request(spell_list_predicate(t, None))))
            .collect();
        let probe_fey = self
            .scope
            .records
            .is_some_and(|keys| keys.iter().any(|k| k.pack().as_str() == "spells-srd"));
        let fey = probe_fey
            .then(|| lists.request(base(SpellTradition::Primal, SpellListFilter::FeyGift)));
        if let Some(keys) = self.scope.records {
            lists.load(self.reader, Some(keys), self.packs)?;
        } else {
            lists.apply(self.reader, self.packs, offers.values_mut().flatten())?;
        }
        for (tradition, index) in domains {
            let paths = offers.remove(&tradition).unwrap_or_default();
            let pool = self
                .result
                .pools
                .entry(PoolKey::Spells(tradition))
                .or_default();
            pool.members.clone_from(&lists.0[index].1.members);
            if let Some(fey) = fey
                && tradition == SpellTradition::Primal
            {
                let fey = &lists.0[fey].1;
                pool.off_list
                    .extend(fey.members.difference(&pool.members).cloned());
            }
            pool.offers = paths;
        }
        Ok(())
    }
}

mod ancestry;
pub use ancestry::AncestryInnateSpells;

impl SqliteIndexReader {
    pub fn tradition_cantrips(
        &self,
        tradition: SpellTradition,
    ) -> Result<BTreeSet<RecordKey>, IndexError> {
        let Some(packs) = self.family_pack_policy()? else {
            return Ok(BTreeSet::new());
        };
        let mut lists = Lists::default();
        let index = lists.request(spell_list_predicate(tradition, Some(false)));
        lists.load(self, None, &packs)?;
        Ok(std::mem::take(&mut lists.0[index].1.members))
    }

    /// Fetch only filter columns, scoped to the immutable candidate set.
    pub fn spell_facets(
        &self,
        keys: &BTreeSet<RecordKey>,
    ) -> Result<BTreeMap<RecordKey, SpellFacets>, IndexError> {
        let mut result = BTreeMap::new();
        self.count_statement();
        let mut stmt=self.native()?.prepare_cached("SELECT r.key,r.name,s.rank,coalesce(r.rarity,''),t.value
            FROM json_each(?1) k CROSS JOIN records r ON r.key=k.value
            CROSS JOIN spell_projection s ON s.root_record_id=r.record_id
            LEFT JOIN trait_members t ON t.record_key=r.key AND t.owners_json='[]' AND t.lookup_member=1")?;
        let mut rows = stmt.query([serde_json::to_string(keys)?])?;
        while let Some(row) = rows.next()? {
            let entry = result.entry(indexed_key(row.get(0)?)?).or_insert((
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                BTreeSet::new(),
            ));
            if let Some(t) = row.get::<_, Option<String>>(4)? {
                entry.3.insert(t);
            }
        }
        Ok(result)
    }
}
