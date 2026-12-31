//! Named alternatives to the normal list at a new repertoire rank.
//! This map can narrow reverse probes. The index must also find an admitted
//! receipt on the precise provider before offering an alternative.
use super::*;
use crate::progression::outcomes::{self, admission::Psychic};

struct Gift {
    provider: &'static RecordKey,
    pool: Limit,
    rank: Rank,
    tradition: SpellTradition,
    branch: Option<ActivationCondition>,
}

static GIFTS: LazyLock<BTreeMap<RecordKey, Vec<Gift>>> = LazyLock::new(|| {
    use SpellTradition::*;
    let mut gifts = BTreeMap::<RecordKey, Vec<Gift>>::new();
    if let Ok(rows) = CATALOG.as_ref() {
        for (owner, row) in rows {
            let (pool, role) = match row.kind {
                Kind::Roster if row.class_name.as_deref() == Some("Sorcerer") => {
                    (Limit::BloodlineGiftPool, Limit::Gift)
                }
                Kind::Mystery => (Limit::MysteryGiftPool, Limit::MysteryGift),
                _ => continue,
            };
            for target in &row.spells {
                let Some((terms, _)) = row.member(target) else {
                    continue;
                };
                if terms.limit != role {
                    continue;
                }
                let branch = row.branch_condition(owner, target);
                for tradition in [Arcane, Divine, Occult, Primal] {
                    if row.tradition.is_some_and(|t| t != tradition) {
                        continue;
                    }
                    if row.tradition.is_none()
                        && let Some(ActivationCondition::Test(GuardTest::PriorSelection {
                            value,
                            ..
                        })) = &branch
                        && value != tradition.as_str()
                    {
                        continue;
                    }
                    gifts.entry(target.clone()).or_default().push(Gift {
                        provider: owner,
                        pool,
                        rank: terms.learned_rank,
                        tradition,
                        branch: branch.clone(),
                    });
                }
            }
        }
    }
    if let Ok(rows) = outcomes::CATALOG.as_ref() {
        for (owner, row) in rows {
            let Some(Psychic::Mind { roster, .. }) = &row.psychic else {
                continue;
            };
            for (position, spell) in roster.repertoire.iter().enumerate() {
                gifts.entry(spell.target.clone()).or_default().push(Gift {
                    provider: owner,
                    pool: Limit::ConsciousMindGiftPool,
                    rank: Rank::Exact {
                        rank: position as u8 + 1,
                    },
                    tradition: Occult,
                    branch: None,
                });
            }
        }
    }
    gifts
});

impl SpellAdvancementPreparation {
    pub fn repertoire_gifts(
        target: &RecordKey,
        pool: Limit,
        tradition: SpellTradition,
        learned_rank: Rank,
    ) -> impl Iterator<Item = (&'static RecordKey, Option<&'static ActivationCondition>)> {
        GIFTS
            .get(target)
            .into_iter()
            .flatten()
            .filter(move |g| g.pool == pool && g.tradition == tradition && g.rank == learned_rank)
            .map(|g| (g.provider, g.branch.as_ref()))
    }

    pub fn gift_traditions(target: &RecordKey) -> impl Iterator<Item = SpellTradition> {
        GIFTS.get(target).into_iter().flatten().map(|g| g.tradition)
    }
}
