//! Earlier innate spells can be granted directly, offered through a checked
//! literal decision, or chosen from a list. Each list has its own conditions.
use super::*;
use atlas_domain::SpellPool;

pub type InnateReceipt = (Box<atlas_domain::Receipt>, Option<ActivationCondition>);

#[derive(Default)]
pub struct AncestryInnateSpells {
    pub receipts: BTreeMap<RecordKey, BTreeMap<atlas_domain::EffectAddress, InnateReceipt>>,
    pub literal: Option<(BuildRoute, SpellAdvancement)>,
    pub offers: Vec<PoolOffer>,
}

impl SqliteIndexReader {
    pub fn ancestry_innate_spells(
        &self,
    ) -> Result<BTreeMap<RecordKey, AncestryInnateSpells>, IndexError> {
        let mut by_source = BTreeMap::<_, AncestryInnateSpells>::new();
        let Some(packs) = self.family_pack_policy()? else {
            return Ok(by_source);
        };
        let query = format!(
            "SELECT r.key, t.key, o.grant_part, o.step_index, o.effect_index, o.selection
             FROM progression_outcomes o
             JOIN records r ON r.record_id=o.owner_record_id
             LEFT JOIN records t ON o.operation='spell_receipt' AND t.key=o.target_subject
             WHERE o.spell_benefit='innate'
             AND (r.source_type='heritage' OR (r.source_type='feat' AND EXISTS (
                 SELECT 1 FROM ability_projection a WHERE a.root_record_id=r.record_id AND a.category='ancestry'
             ))) AND {} AND ((t.key IS NOT NULL AND {})
                 OR o.operation IN ('spell_rule','innate_cantrip'))",
            admitted_pack("r", "?1"),
            admitted_pack("t", "?1")
        );
        self.count_statement();
        let mut broad = BTreeSet::new();
        let mut parts = BTreeSet::new();
        let mut addresses = vec![];
        {
            let mut stmt = self.native()?.prepare_cached(&query)?;
            let mut rows = stmt.query([&packs])?;
            while let Some(row) = rows.next()? {
                let provider = indexed_key(row.get(0)?)?;
                let target = row
                    .get::<_, Option<String>>(1)?
                    .map(indexed_key)
                    .transpose()?;
                if target.is_none() && row.get::<_, String>(5)? == "open" {
                    broad.insert(provider);
                    continue;
                }
                let key = (provider, row.get::<_, usize>(2)?);
                parts.insert(key.clone());
                addresses.push((
                    key,
                    row.get::<_, usize>(3)?,
                    row.get::<_, usize>(4)?,
                    target,
                ));
            }
        }
        self.count_statement();
        let grants = bodies(self.native()?, &parts)?;
        let mut named = BTreeMap::new();
        for (key, step, effect, target) in addresses {
            let Some(occurrence) = grants.get(&key).and_then(|g| g.grant.steps.get(step)) else {
                return Err(IndexError::Invalid("missing ancestry spell grant".into()));
            };
            match (occurrence.effects.get(effect), target) {
                (Some(Effect::Receive(receipt)), Some(spell)) if receipt.target == spell => {
                    let receipts = &mut by_source.entry(key.0).or_default().receipts;
                    if receipts
                        .entry(spell)
                        .or_default()
                        .insert(
                            atlas_domain::EffectAddress(key.1, step, effect),
                            (receipt.clone(), occurrence.condition.clone()),
                        )
                        .is_some()
                    {
                        return Err(IndexError::Invalid(
                            "repeated ancestry spell address".into(),
                        ));
                    }
                }
                (Some(Effect::Advancement(stage)), None) => {
                    if let Advancement::Spell(source) = stage.as_ref()
                        && let Benefit::Contribution { rule } = source.effect
                        && matches!(
                            rule.operation,
                            atlas_domain::SpellOperation::GrantInnate {
                                pool: SpellPool::Named,
                                ..
                            } | atlas_domain::SpellOperation::AllowInnate {
                                pool: SpellPool::Named,
                                ..
                            } | atlas_domain::SpellOperation::ChooseInnate {
                                pool: SpellPool::Named,
                                ..
                            }
                        )
                    {
                        if named.insert(key.0, source.clone()).is_some() {
                            return Err(IndexError::Invalid(
                                "ambiguous literal spell decision".into(),
                            ));
                        }
                    }
                }
                _ => return Err(IndexError::Invalid("missing ancestry spell effect".into())),
            }
        }
        // Literal grants use a separate decision. The rule by itself is
        // neither a spell receipt nor permission to choose from a whole list.
        if !named.is_empty() {
            let owners = named.keys().cloned().collect();
            let catalog = self.build_catalog(Some(&owners), None, false)?;
            for (provider, spell) in named {
                let mut routes = catalog.from_provider(&provider).filter(|route| {
                    route.decision.mode == Terms::Literal
                        && route.decision.choice.is_none()
                        && !route.candidates.is_empty()
                        && route
                            .candidates
                            .iter()
                            .all(|k| k.pack().as_str() == "spells-srd")
                });
                if let (Some(route), None) = (routes.next(), routes.next()) {
                    by_source.entry(provider.clone()).or_default().literal =
                        Some((route.clone(), spell));
                }
            }
        }
        if !broad.is_empty() {
            for offer in self.filtered_spell_offers(&broad, &packs, PoolSpell::is_innate)? {
                by_source
                    .entry(offer.provider.clone())
                    .or_default()
                    .offers
                    .push(offer);
            }
        }
        Ok(by_source)
    }
}
