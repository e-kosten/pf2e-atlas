//! Collection captions and evidence are projections of checked retrieval
//! terms. The same witnesses back direct and collection routes.
use super::super::{access, occurrence, outcomes};
use super::*;
use atlas_domain::{Advancement, Capability, SpellAdvancementEffect, SpellTradition};
use atlas_record::{
    progression::{
        self, AncestryFeatAccess,
        access::{AccessMechanism, FeatAccess},
        decisions::Terms,
    },
    source_content::SourceContentLocator,
};
use atlas_search::{AtlasRetrievalService, BuildRoute, IndexedFeatAccess, NativeAncestryFeat};
use std::collections::BTreeMap;

pub(super) fn spell_key(tradition: SpellTradition) -> AppServiceResult<String> {
    progression::capability_key(Capability::SpellList { tradition }).map_err(|_| invalid())
}
pub(super) fn spell_tradition(key: &str) -> Option<SpellTradition> {
    match progression::capability(key)? {
        Capability::SpellList { tradition } => Some(tradition),
        _ => None,
    }
}

fn uppercase(label: &str) -> String {
    let mut chars = label.chars();
    chars.next().map_or_else(String::new, |initial| {
        format!("{}{}", initial.to_uppercase(), chars.as_str())
    })
}

pub(super) fn titles<'a>(
    retrieval: &AtlasRetrievalService,
    keys: impl IntoIterator<Item = &'a PoolKey>,
) -> AppServiceResult<BTreeMap<PoolKey, String>> {
    let keys: Vec<_> = keys.into_iter().collect();
    let records = record_summaries(
        retrieval,
        keys.iter().filter_map(|k| match k {
            PoolKey::Heritages(r)
            | PoolKey::Class(r)
            | PoolKey::Archetype(r)
            | PoolKey::Spellshape(r) => Some(r),
            _ => None,
        }),
    )?;
    let name = |r: &RecordKey| records.get(r).map(record_title).ok_or_else(invalid);
    let trait_name = |t: &str| uppercase(retrieval.trait_label(t).unwrap_or(t));
    let mut result = BTreeMap::new();
    for key in keys {
        let title = match key {
            PoolKey::Ancestry(t) => format!("{} feats", trait_name(t)),
            PoolKey::Heritages(r) => format!("{} heritages", name(r)?),
            PoolKey::Class(r) => format!("{} class feats", name(r)?),
            PoolKey::Archetype(r) => format!(
                "{} archetype feats",
                name(r)?.trim_end_matches(" Dedication")
            ),
            PoolKey::Spellshape(r) => format!("{} spellshape feats", name(r)?),
            PoolKey::General => "General feats".into(),
            PoolKey::Skill => "Skill feats".into(),
            PoolKey::Dedication => "Dedication feats".into(),
            PoolKey::MulticlassDedication => "Multiclass dedications".into(),
            PoolKey::Impulse(t) => format!("{} impulses", trait_name(t)),
            PoolKey::Lineage(t) => format!("{} lineage feats", trait_name(t)),
            PoolKey::Evolution => "Evolution feats".into(),
            PoolKey::Armor => "Armor modifications".into(),
            PoolKey::Decision(choice) => match choice {
                BuildChoice::Tactics => "Tactics",
                BuildChoice::Deity => "Deities",
                BuildChoice::Ancestry => "Ancestries",
                BuildChoice::Lesson => "Witch lessons",
                BuildChoice::SpellcastingArchetype => "Spellcasting archetypes",
                _ => return Err(invalid()),
            }
            .into(),
            PoolKey::Spells(t) => format!("{} spells", uppercase(t.as_str())),
        };
        result.insert(key.clone(), title);
    }
    Ok(result)
}

pub(super) fn title(reader: &ChoiceProjection<'_>, key: &PoolKey) -> AppServiceResult<String> {
    if let Some(title) = reader.pool_titles.borrow().get(key) {
        return Ok(title.clone());
    }
    reader
        .pool_titles
        .borrow_mut()
        .extend(titles(reader, [key])?);
    reader
        .pool_titles
        .borrow()
        .get(key)
        .cloned()
        .ok_or_else(invalid)
}

pub(super) fn unrestricted(key: &PoolKey, offer: &PoolOffer) -> bool {
    match &offer.source {
        PoolSource::Native => true,
        PoolSource::Spell { .. } => {
            matches!(key, PoolKey::Spells(_))
                && offer.spell.as_ref().is_some_and(|s| !s.is_selection())
        }
        _ => false,
    }
}

pub(super) fn notes(offer: &PoolOffer) -> Vec<String> {
    match &offer.source {
        PoolSource::Decision(decision) => {
            if matches!(decision.mode, Terms::Tactical | Terms::TwoTactics) {
                return vec![format!("Choose {} basic tactics.", decision.picks)];
            }
            let mut labels = choices::labels(&BuildRoute {
                provider: offer.provider.clone(),
                decision: decision.clone(),
                candidates: Default::default(),
            });
            let rule = match decision.mode {
                Terms::General => "Choose a 1st-level general feat.",
                Terms::AdvancedGeneral => "Choose a general feat of 7th level or lower.",
                Terms::Wizard => "Choose a 1st-level wizard feat.",
                Terms::Spellshape => "Choose a 1st-level wizard spellshape feat.",
                Terms::Evolution => "Choose a 1st-level evolution feat.",
                Terms::Kashrishi => "Choose a 1st-level kashrishi feat.",
                _ => "",
            };
            if !rule.is_empty() {
                labels.push(rule.into())
            }
            labels
        }
        PoolSource::Selector { mechanism, .. } => {
            if let Some(selector) = offer
                .selector
                .as_ref()
                .and_then(occurrence::indexed_selector)
            {
                let mut facts = selector.facts;
                facts.extend(selector.authored_notes);
                facts
            } else {
                access::access_notes(mechanism)
            }
        }
        PoolSource::Spell { .. } => {
            let Some(spell) = &offer.spell else {
                return vec![];
            };
            let (_, mut notes) =
                outcomes::change_notes(&spell.advancement, spell.condition.as_ref(), false);
            if let Some(trigger) = &spell.trigger
                && let SpellAdvancementEffect::SpellSlot { rank, .. } = trigger.effect
            {
                let timing = trigger.level.map_or("on acquisition".to_owned(), |level| {
                    format!("at level {level}")
                });
                notes.push(format!("When you gain a rank-{rank} slot {timing}."));
            }
            notes
        }
        _ => vec![],
    }
}

pub(super) fn occurrences(
    offer: &PoolOffer,
    member: &RecordKey,
    level: Option<u8>,
) -> AppServiceResult<Vec<ProgressionAccessOccurrenceView>> {
    use ProgressionAccessMechanismView as Mechanism;
    use ProgressionRouteEvidenceKind as Evidence;
    if !offer.members.contains(member) {
        return Ok(vec![]);
    }
    let provider = &offer.provider;
    let printed = Some(ProgressionRouteLevelView::Printed {});
    let evidence = |record: &RecordKey, field: String| {
        occurrence::evidence_view(
            Evidence::Selection,
            &SourceContentLocator {
                record: record.clone(),
                owners: vec![],
                field,
            },
            None,
        )
    };
    let one = match &offer.source {
        PoolSource::Archetype => {
            return Ok(offer
                .witnesses
                .get(member)
                .into_iter()
                .flatten()
                .filter_map(|access| occurrence::explicit(access, member, level))
                .collect());
        }
        PoolSource::Native if offer.ancestry.is_some() => {
            let (slug, heritage) = offer.ancestry.as_ref().ok_or_else(invalid)?;
            occurrence::native_ancestry(
                &NativeAncestryFeat {
                    ancestry: provider.clone(),
                    target: member.clone(),
                    trait_key: slug.clone(),
                    level,
                },
                heritage,
                None,
            )
        }
        PoolSource::Native if offer.heritage_choice => occurrence::occurrence(
            provider,
            member,
            "heritage",
            level,
            Mechanism::BuildChoice {
                choice: None,
                picks: 1,
            },
            printed,
            [evidence(member, "/system/ancestry/uuid".into())],
        ),
        PoolSource::Native => occurrence::occurrence(
            provider,
            member,
            "class",
            level,
            Mechanism::ClassFeat {},
            printed,
            [],
        ),
        PoolSource::Heritage(locator) => {
            let Some((trait_key, _)) = &offer.ancestry else {
                return Ok(vec![]);
            };
            occurrence::heritage_feat(
                provider,
                member,
                &AncestryFeatAccess {
                    trait_key: trait_key.clone(),
                    locator: locator.clone(),
                },
                level,
            )
        }
        PoolSource::Decision(d) => {
            let fields = d.positions.iter().map(|p| {
                evidence(
                    d.via.as_ref().unwrap_or(provider),
                    format!("/system/rules/{p}"),
                )
            });
            let id = serde_json::to_string(d).map_err(|_| invalid())?;
            occurrence::occurrence(
                provider,
                member,
                &id,
                level,
                Mechanism::BuildChoice {
                    choice: d.choice.map(|c| c.id().into()),
                    picks: d.picks,
                },
                printed,
                fields,
            )
        }
        PoolSource::Selector { source, mechanism } => {
            if let Some(selector) = &offer.selector {
                return Ok(occurrence::explicit(selector, member, level)
                    .into_iter()
                    .collect());
            }
            let AccessMechanism::Selectable { pool, .. } = mechanism.as_ref() else {
                return Ok(vec![]);
            };
            let name = serde_json::to_value(pool).map_err(|_| invalid())?;
            let access = IndexedFeatAccess {
                occurrence_id: format!("choice:{}", name.as_str().ok_or_else(invalid)?),
                fact: FeatAccess {
                    source: source.clone(),
                    target: member.clone(),
                    mechanism: *mechanism.clone(),
                },
            };
            return Ok(occurrence::explicit(&access, member, level)
                .into_iter()
                .collect());
        }
        PoolSource::Spell { part, step, effect } => {
            let Some(spell) = &offer.spell else {
                return Ok(vec![]);
            };
            let Advancement::Spell(change) = &spell.advancement else {
                return Ok(vec![]);
            };
            let picks = match change.effect {
                SpellAdvancementEffect::SpellbookCantrips { count }
                | SpellAdvancementEffect::RepertoireCantrips { count }
                | SpellAdvancementEffect::RepertoireAdditions { count }
                | SpellAdvancementEffect::SpellbookAdditions { count }
                | SpellAdvancementEffect::InnateCantrip { count, .. } => count,
                _ => return Ok(vec![]),
            };
            let id = format!("spell:{part}:{step}:{effect}");
            let source = spell.via.as_ref().unwrap_or(provider);
            let fields = std::iter::once(evidence(source, change.field.clone())).chain(
                spell
                    .trigger
                    .iter()
                    .map(|trigger| evidence(provider, trigger.field.clone())),
            );
            occurrence::occurrence(
                provider,
                member,
                &id,
                level,
                Mechanism::BuildChoice {
                    choice: None,
                    picks,
                },
                None,
                fields,
            )
        }
    };
    Ok(vec![one])
}
