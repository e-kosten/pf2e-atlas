//! A single reviewed roster supplies the class schedule and three distinct
//! choice domains. Only the two archetype feats read the mind's earlier prompt.
use super::Award;
use crate::{
    progression::{
        RuleInputs, access,
        awards::spell_award,
        outcomes::{
            CATALOG,
            admission::{PsiRoster, Psychic, SpellReference},
        },
    },
    source_content::ContentReferenceTarget,
    source_record::{
        ItemSourceView, SourceBackedRecord, SourceFieldView, SourceNodeView, SourceReferenceIndex,
        foundry_slug,
    },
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
    facts: BTreeMap<RecordKey, Spell>,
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

struct Spell {
    rank: u8,
    cantrip: bool,
    psychic: bool,
    slug: String,
}

fn declaration(key: &RecordKey) -> Option<&'static Psychic> {
    CATALOG.as_ref().ok()?.get(key)?.psychic.as_ref()
}

impl Preparation {
    pub(super) fn observe(&mut self, rules: &RuleInputs<'_>) {
        let record = rules.record();
        let key = record.key();
        if key.pack().as_str() == "spells-srd" {
            if let Some(spell) = spell(record) {
                self.facts.insert(key.clone(), spell);
            }
            return;
        }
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
                            self.class_awards(result, mind, roster, resolver);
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
                    if self.checked(resolver, entry.source, choices::benefit(entry.kind)) {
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
        &self,
        resolver: &SourceReferenceIndex,
        source: &SpellReference,
        benefit: SpellBenefit,
    ) -> bool {
        use PsiCantripRole::*;
        let Some(spell) = self.facts.get(&source.target) else {
            return false;
        };
        let compatible = match benefit {
            SpellBenefit::PsiCantrip { role } => {
                let rank = match role {
                    Standard | Surface => 1,
                    Deeper => 3,
                    Deepest => 5,
                };
                spell.cantrip && spell.psychic == (role != Standard) && spell.rank == rank
            }
            SpellBenefit::Repertoire { rank } => {
                !spell.cantrip && spell.rank == source.base_rank.unwrap_or(rank)
            }
            _ => false,
        };
        compatible
            && spell.slug == foundry_slug(&source.name)
            && resolves(resolver, &source.uuid(), &source.target)
    }

    /// The verified Conscious Mind rule unlocks the next printed rank at
    /// every odd level, independently of the spell's underlying base rank.
    fn class_awards(
        &self,
        result: &mut BTreeMap<RecordKey, Vec<Award>>,
        mind: &RecordKey,
        roster: &PsiRoster,
        resolver: &SourceReferenceIndex,
    ) {
        use PsiCantripRole::*;
        let mut grant = |source: &SpellReference, benefit, level| {
            if self.checked(resolver, source, benefit) {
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

fn spell(record: &SourceBackedRecord) -> Option<Spell> {
    let SourceNodeView::Item(item @ ItemSourceView::SpellSource(spell)) =
        SourceNodeView::from(record.source())
    else {
        return None;
    };
    if !matches!(
        item.spell_ritual(),
        SourceFieldView::Missing | SourceFieldView::Value(false)
    ) {
        return None;
    }
    let system = spell.system.as_value()?;
    let traits = system.traits.as_value()?.value.as_value()?;
    Some(Spell {
        rank: system
            .level
            .as_value()?
            .value
            .as_value()?
            .as_u64()?
            .try_into()
            .ok()?,
        cantrip: traits.iter().any(|t| t == "cantrip"),
        psychic: traits.iter().any(|t| t == "psychic"),
        slug: match &system.slug {
            SourcePresence::Value(slug) => slug.clone(),
            SourcePresence::Missing | SourcePresence::Null => foundry_slug(spell.name.as_value()?),
            SourcePresence::Invalid(_) => return None,
        },
    })
}

#[cfg(test)]
mod tests;
