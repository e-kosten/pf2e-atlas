//! A single reviewed roster supplies the class schedule and three distinct
//! choice domains. Only the two archetype feats read the mind's earlier prompt.
use super::Award;
use crate::{
    progression::{
        RuleInputs, access,
        awards::{spell_award, spells::SpellTarget},
        outcomes::{
            CATALOG,
            admission::{PsiRoster, Psychic, SpellReference},
        },
    },
    source_content::ContentReferenceTarget,
    source_record::{ItemSourceView, SourceNodeView, SourceReferenceIndex, foundry_slug},
};
use atlas_domain::{ContributionMember, PsiCantripRole, RecordKey, SpellBenefit};
use atlas_foundry_model::SourcePresence;
use std::collections::BTreeMap;

mod choices;
mod proof;
use choices::Decision;
pub(in crate::progression) use choices::valid_member;

const POOL: &str = "flags.system.psychic.dedication.psiCantrips";
const FLAG: &str = "dedicationCantrip";

#[derive(Default)]
pub(super) struct Preparation {
    // Even a rejected duplicate makes that owner's evidence ambiguous.
    inputs: BTreeMap<RecordKey, Option<Input>>,
}

enum Input {
    ConsciousMind {
        description: String,
    },
    Dedication,
    Development {
        dedication: &'static RecordKey,
        selector: usize,
    },
    ParallelBreakthrough {
        selector: usize,
    },
    Mind {
        name: String,
        roster: &'static PsiRoster,
        dedication: Option<Pool>,
    },
}

struct Pool {
    prompt: usize,
    entries: Vec<Member>,
}

struct Member {
    source: &'static SpellReference,
    field: String,
    kind: ContributionMember,
}

fn declaration(key: &RecordKey) -> Option<&'static Psychic> {
    CATALOG.as_ref().ok()?.get(key)?.psychic.as_ref()
}

impl Preparation {
    pub(super) fn observe(&mut self, rules: &RuleInputs<'_>) {
        let record = rules.record();
        let key = record.key();
        let Some(review) = declaration(key) else {
            return;
        };
        self.inputs
            .entry(key.clone())
            .and_modify(|input| *input = None)
            .or_insert_with(|| proof::checked_input(rules, review));
    }

    pub(super) fn finish(
        &self,
        result: &mut BTreeMap<RecordKey, Vec<Award>>,
        slots: &BTreeMap<RecordKey, Option<u8>>,
        resolver: &SourceReferenceIndex,
        spells: &BTreeMap<RecordKey, SpellTarget>,
    ) {
        for (mind, input) in &self.inputs {
            let Some(Input::Mind {
                name,
                roster,
                dedication,
            }) = input
            else {
                continue;
            };
            for (provider, trigger) in &self.inputs {
                let decision = match trigger {
                    Some(Input::ConsciousMind { description }) => {
                        let uuid = format!("Compendium.pf2e.classfeatures.Item.{name}");
                        if slots.get(provider) == Some(&Some(1))
                            && description.contains(&format!("@UUID[{uuid}]"))
                            && resolves(resolver, &uuid, mind)
                        {
                            Self::class_awards(result, mind, roster, resolver, spells);
                        }
                        continue;
                    }
                    Some(Input::Dedication) => Decision::First,
                    Some(Input::Development {
                        selector,
                        dedication,
                    }) if matches!(self.inputs.get(*dedication), Some(Some(Input::Dedication))) => {
                        Decision::Second(*selector)
                    }
                    Some(Input::ParallelBreakthrough { selector }) => Decision::Parallel(*selector),
                    _ => continue,
                };
                for entry in decision.entries(roster, dedication.as_ref()) {
                    if Self::checked(resolver, spells, entry.source, choices::benefit(entry.kind)) {
                        result
                            .entry(provider.clone())
                            .or_default()
                            .push(decision.offer(mind, entry));
                    }
                }
            }
        }
    }

    fn checked(
        resolver: &SourceReferenceIndex,
        spells: &BTreeMap<RecordKey, SpellTarget>,
        source: &SpellReference,
        benefit: SpellBenefit,
    ) -> bool {
        let Some(spell) = spells.get(&source.target) else {
            return false;
        };
        spell.permits(benefit)
            && match benefit {
                SpellBenefit::Repertoire { rank } => spell.rank == source.base_rank.unwrap_or(rank),
                SpellBenefit::PsiCantrip { .. } => true,
                _ => false,
            }
            && spell.slug == foundry_slug(&source.name)
            && resolves(resolver, &source.uuid(), &source.target)
    }

    /// The verified Conscious Mind rule unlocks the next printed rank at
    /// every odd level, independently of the spell's underlying base rank.
    fn class_awards(
        result: &mut BTreeMap<RecordKey, Vec<Award>>,
        mind: &RecordKey,
        roster: &PsiRoster,
        resolver: &SourceReferenceIndex,
        spells: &BTreeMap<RecordKey, SpellTarget>,
    ) {
        use PsiCantripRole::*;
        let mut grant = |source: &SpellReference, benefit, level| {
            if Self::checked(resolver, spells, source, benefit) {
                result.entry(mind.clone()).or_default().push(spell_award(
                    mind,
                    &source.target,
                    benefit,
                    level,
                ));
            }
        };
        for (source, role, level) in [
            (&roster.standard[0], Standard, 1),
            (&roster.standard[1], Standard, 1),
            (&roster.surface, Surface, 1),
            (&roster.deeper, Deeper, 6),
            (&roster.deepest, Deepest, 10),
        ] {
            grant(source, SpellBenefit::PsiCantrip { role }, level);
        }
        for (rank, source) in (1u8..).zip(&roster.repertoire) {
            grant(source, SpellBenefit::Repertoire { rank }, rank * 2 - 1);
        }
    }
}

fn resolves(index: &SourceReferenceIndex, uuid: &str, expected: &RecordKey) -> bool {
    index.resolve_global_reference(uuid).is_some_and(
        |link| matches!(link.target, ContentReferenceTarget::Record { key } if key == *expected),
    )
}

impl SpellReference {
    fn uuid(&self) -> String {
        format!("Compendium.pf2e.spells-srd.Item.{}", self.name)
    }
}

#[cfg(test)]
mod tests;
