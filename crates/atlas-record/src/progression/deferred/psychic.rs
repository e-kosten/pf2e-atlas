//! A single prepared roster supplies the class schedule and three distinct
//! choice domains. Only the two archetype feats read the mind's earlier prompt.
use super::Award;
use crate::{
    progression::{
        RuleInputs, access,
        awards::{spell_award, spells::SpellTarget},
        outcomes::{
            CATALOG,
            admission::{PsiIdentities, Psychic},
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
        roster: Box<PsiRoster>,
        identities: &'static PsiIdentities,
        dedication: Option<Pool>,
    },
}

struct PsiRoster {
    standard: [String; 2],
    surface: String,
    deeper: String,
    deepest: String,
    repertoire: [String; 9],
}

struct Pool {
    prompt: usize,
    entries: Vec<Member>,
}

struct Member {
    source: String,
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

    pub(super) fn validate_rosters(&self) -> Result<(), String> {
        for (key, input) in &self.inputs {
            if matches!(declaration(key), Some(Psychic::Mind { .. }))
                && !matches!(input, Some(Input::Mind { .. }))
            {
                return Err(format!("Missing or changed conscious mind roster on {key}"));
            }
        }
        Ok(())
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
                identities,
                dedication,
            }) = input
            else {
                continue;
            };
            let checked = roster.resolve(mind, identities, resolver, spells);
            for (provider, trigger) in &self.inputs {
                let decision = match trigger {
                    Some(Input::ConsciousMind { description }) => {
                        let uuid = format!("Compendium.pf2e.classfeatures.Item.{name}");
                        if slots.get(provider) == Some(&Some(1))
                            && description.contains(&format!("@UUID[{uuid}]"))
                            && resolves(resolver, &uuid, mind)
                        {
                            for (_, target, benefit, level) in &checked {
                                result.entry(mind.clone()).or_default().push(spell_award(
                                    mind,
                                    target,
                                    benefit.clone(),
                                    Some(*level),
                                ));
                            }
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
                    if let Some((_, target, _, _)) =
                        checked.iter().find(|(title, _, benefit, _)| {
                            *title == entry.source && *benefit == choices::benefit(entry.kind)
                        })
                    {
                        result
                            .entry(provider.clone())
                            .or_default()
                            .push(decision.offer(mind, target, entry));
                    }
                }
            }
        }
    }
}

impl PsiRoster {
    /// Name UUIDs alone cannot detect replacement by a different record with
    /// the same name. Check each resolved section against its identity digest.
    /// A missing receiver never supplies a member, including for the earlier
    /// archetype prompt. Its absence must not remove unrelated valid spells.
    fn resolve<'a>(
        &'a self,
        owner: &RecordKey,
        identities: &PsiIdentities,
        resolver: &SourceReferenceIndex,
        spells: &BTreeMap<RecordKey, SpellTarget>,
    ) -> Vec<(&'a str, RecordKey, SpellBenefit, u8)> {
        use PsiCantripRole::*;
        let mut result = Vec::new();
        let resolve = |title: &str| {
            let uuid = format!("Compendium.pf2e.spells-srd.Item.{title}");
            let ContentReferenceTarget::Record { key } =
                resolver.resolve_global_reference(&uuid)?.target
            else {
                return None;
            };
            let spell = spells.get(&key)?;
            (spell.slug == foundry_slug(title)).then_some((key, spell))
        };
        for (title, role, level, slot, identity) in [
            (
                &self.standard[0],
                Standard,
                1,
                "standard/0",
                &identities.standard[0],
            ),
            (
                &self.standard[1],
                Standard,
                1,
                "standard/1",
                &identities.standard[1],
            ),
            (&self.surface, Surface, 1, "surface", &identities.surface),
            (&self.deeper, Deeper, 6, "deeper", &identities.deeper),
            (&self.deepest, Deepest, 10, "deepest", &identities.deepest),
        ] {
            let benefit = SpellBenefit::PsiCantrip { role };
            if let Some((key, spell)) = resolve(title)
                && spell.permits(benefit.clone())
                && proof::digest(&format!("{owner}\n{slot}\n{key}")) == *identity
            {
                result.push((title.as_str(), key, benefit, level));
            }
        }

        // The class grants the listed rank at each odd level. Verify the
        // underlying base ranks as well, including heightened entries.
        let mut identities_text = format!("{owner}\ngranted");
        let mut granted = Vec::new();
        for (rank, title) in (1u8..).zip(&self.repertoire) {
            let Some((key, spell)) = resolve(title) else {
                return result;
            };
            identities_text.push_str(&format!("\n{key}:{}", spell.rank));
            let benefit = SpellBenefit::Repertoire { rank };
            if spell.permits(benefit.clone()) && spell.rank <= rank {
                granted.push((title.as_str(), key, benefit, rank * 2 - 1));
            }
        }
        if proof::digest(&identities_text) == identities.granted {
            result.extend(granted);
        }
        result
    }
}

fn resolves(index: &SourceReferenceIndex, uuid: &str, expected: &RecordKey) -> bool {
    index.resolve_global_reference(uuid).is_some_and(
        |link| matches!(link.target, ContentReferenceTarget::Record { key } if key == *expected),
    )
}

#[cfg(test)]
mod tests;
