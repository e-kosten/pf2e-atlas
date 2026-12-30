//! Resolve the same checked offer for Search and for the small set of
//! connections shown in Progression. No client-provided membership lists.
use super::*;
use atlas_domain::{
    Advancement, CastingRequirement, NamedSpellAccess, SpellAdvancementEffect as Benefit,
    SpellChange,
};
use std::collections::BTreeMap;

pub(crate) struct Resolved {
    key: PoolKey,
    route: Route,
    source: Box<ProgressionChoiceSourceView>,
    keys: BTreeSet<RecordKey>,
    conditional: BTreeSet<RecordKey>,
    reason: &'static str,
}

fn active<'a>(visit: &Visit<'a>) -> AppServiceResult<&'a PoolOffer> {
    visit
        .active
        .filter(|o| {
            matches!(visit.key, PoolKey::Spells(_))
                && o.spell.as_ref().is_some_and(|s| s.is_selection())
        })
        .ok_or_else(invalid)
}

pub(crate) fn resolve(
    retrieval: &atlas_search::AtlasRetrievalService,
    scope: Option<&SpellSearchScope>,
) -> AppServiceResult<Option<Resolved>> {
    let Some(scope) = scope else { return Ok(None) };
    if scope.artifact_generation != retrieval.artifact_generation()? || scope.key.len() > MAX_BYTES
    {
        return Err(AppServiceError::invalid_request(
            "This spell choice is unavailable. Return to Progression and reopen the source.",
        ));
    }
    let key = PoolKey::Spells(catalog::spell_tradition(&scope.key).ok_or_else(invalid)?);
    if subject(&key)?
        != (ProgressionSubject::Requirement {
            key: scope.key.clone(),
        })
    {
        return Err(invalid());
    }
    let reader = ChoiceProjection::focused(retrieval, None, false)?;
    let route = Route::parse(&key, Some(&scope.visit_scope))?;
    let (provider, _) = route.source.as_ref().ok_or_else(invalid)?;
    if route.member.is_some() || route.group.is_some() || route.choice.is_some() {
        return Err(invalid());
    }
    let pools = reader.progression_pools(&reader.catalog, PoolQuery::Provider(provider))?;
    let visit = Visit::bind(&reader, &key, &pools, Some(&scope.visit_scope))?;
    let offer = active(&visit)?;
    let source = visit.chosen_source(&reader)?.ok_or_else(invalid)?;
    Ok(Some(Resolved {
        key: key.clone(),
        route,
        source,
        keys: visit.members().clone(),
        reason: spells::restriction(offer),
        conditional: offer.conditional_members.clone(),
    }))
}
impl Resolved {
    pub(crate) fn keys(&self) -> Vec<RecordKey> {
        self.keys.iter().cloned().collect()
    }
    pub(crate) fn contains(&self, key: &RecordKey) -> bool {
        self.keys.contains(key)
    }
    pub(crate) fn view(self, rows: &[SearchResultRow]) -> AppServiceResult<SpellSearchView> {
        let members = rows
            .iter()
            .map(|row| {
                let record_key = row.record.record_key.clone();
                let key = RecordKey::parse(&record_key).map_err(|_| invalid())?;
                if !self.contains(&key) {
                    return Err(invalid());
                }
                Ok(SpellSearchMember {
                    visit_scope: encode(offers::MEMBER, &(&self.key, &self.route, &record_key))?,
                    record_key,
                    qualifications: if self.conditional.contains(&key) {
                        vec![self.reason.to_string()]
                    } else {
                        vec![]
                    },
                })
            })
            .collect::<AppServiceResult<_>>()?;
        Ok(SpellSearchView {
            source: self.source,
            candidates: self.keys.len(),
            members,
        })
    }
}

fn compatible(access: &Option<NamedSpellAccess>, change: SpellChange) -> bool {
    match access {
        Some(NamedSpellAccess::InRepertoire) => change == SpellChange::Repertoire,
        Some(NamedSpellAccess::FromSpellSlot) => {
            matches!(change, SpellChange::Book | SpellChange::Repertoire)
        }
        Some(NamedSpellAccess::Granted { .. }) => false,
        None => true,
    }
}

// Match a named prerequisite, not every spell on the same list. Retain the
// whole tree to explain unfulfilled co-requisites and alternative clauses.
#[derive(Clone, Copy)]
enum Scope {
    Tradition,
    Offer(SpellChange),
}

fn relevant(node: &ProgressionRequirementView, key: &RecordKey, scope: Scope) -> bool {
    match &node.body {
        ProgressionRequirementBody::Casting {
            requirement:
                CastingRequirement::NamedSpell {
                    record_key, access, ..
                },
        } if record_key == key => match scope {
            Scope::Tradition => true,
            Scope::Offer(change) => compatible(access, change),
        },
        ProgressionRequirementBody::Record { record_key, .. } => *record_key == key.to_string(),
        _ => node.children().iter().any(|c| relevant(c, key, scope)),
    }
}
pub(in crate::progression) fn tradition(
    retrieval: &atlas_search::AtlasRetrievalService,
    request: &ProgressionSubjectRequest,
    offset: usize,
) -> AppServiceResult<ProgressionSubjectResult> {
    if request.visit_scope.is_some()
        || !choices::valid_offset(offset)
        || request.key.len() > MAX_BYTES
    {
        return Err(invalid());
    }
    let tradition = catalog::spell_tradition(&request.key).ok_or_else(invalid)?;
    if catalog::spell_key(tradition)? != request.key
        || !retrieval.has_progression_subject(&request.key)?
    {
        return Err(invalid());
    }
    let key = PoolKey::Spells(tradition);
    let reader = ChoiceProjection::focused(retrieval, None, false)?;
    let pools = reader.progression_pools(&reader.catalog, PoolQuery::Pool(&key))?;
    let visit = Visit::bind(&reader, &key, &pools, None)?;
    matches_page(&reader, visit, offset, Scope::Tradition, true)
}

pub(super) fn paths(
    reader: &ChoiceProjection<'_>,
    visit: Visit<'_>,
    offset: usize,
    include_ranks: bool,
) -> AppServiceResult<ProgressionSubjectResult> {
    let offer = active(&visit)?;
    let Advancement::Spell(s) = &offer.spell.as_ref().ok_or_else(invalid)?.advancement else {
        return Err(invalid());
    };
    let change = match s.effect {
        Benefit::Rule { rule } => rule.change,
        Benefit::SpellbookAdditions { .. } | Benefit::SpellbookCantrips { .. } => SpellChange::Book,
        Benefit::RepertoireAdditions { .. } | Benefit::RepertoireCantrips { .. } => {
            SpellChange::Repertoire
        }
        Benefit::InnateCantrip { .. } => SpellChange::Innate,
        _ => return Err(invalid()),
    };
    matches_page(reader, visit, offset, Scope::Offer(change), include_ranks)
}

fn matches_page(
    reader: &ChoiceProjection<'_>,
    mut visit: Visit<'_>,
    offset: usize,
    scope: Scope,
    include_ranks: bool,
) -> AppServiceResult<ProgressionSubjectResult> {
    let options = reader.build_options(visit.members())?;
    let neighbors = options
        .values()
        .flat_map(|o| o.dependents.iter().cloned())
        .collect::<BTreeSet<_>>();
    let mut selected = page::SelectedPage::load(
        reader,
        page::Selection {
            neighbors: neighbors.into_iter().collect(),
            ..Default::default()
        },
        &BTreeSet::new(),
    )?;
    let mut matches = BTreeMap::new();
    for (key, o) in options {
        for target in o.dependents {
            if target != key
                && selected
                    .requirements(&target)
                    .iter()
                    .any(|r| relevant(r, &key, scope))
            {
                matches
                    .entry(key.clone())
                    .or_insert_with(Vec::new)
                    .push(target);
            }
        }
    }
    if matches!(scope, Scope::Tradition) && offset > 0 && offset >= matches.len() {
        return Err(invalid());
    }
    visit.filtered = Some(matches.keys().cloned().collect());
    let mut page = visit.options(reader, offset, false)?;
    page.member_counts_complete = true;
    let mut targets = BTreeMap::new();
    for row in &mut page.entries {
        row.member_offer = page.step.as_ref().map(|s| s.offer.clone());
        let key = RecordKey::parse(&row.navigation.record_key).map_err(|_| invalid())?;
        let mut links = vec![];
        for target in &matches[&key] {
            links.push(SpellDependentView {
                title: record_title(selected.summaries.get(target).ok_or_else(invalid)?),
                navigation: navigation(target, reader),
                requirements: selected.requirements(target).to_vec(),
            });
        }
        links.sort_by(|a, b| a.title.cmp(&b.title));
        row.option_count = Some(links.len());
        for action in &mut row.actions {
            action.option_count = row.option_count;
        }
        targets.insert(key.to_string(), links);
    }
    let mut ranks = BTreeMap::new();
    if include_ranks && !page.entries.is_empty() {
        let keys = page
            .entries
            .iter()
            .map(|e| RecordKey::parse(&e.navigation.record_key).map_err(|_| invalid()))
            .collect::<AppServiceResult<BTreeSet<_>>>()?;
        for (key, (_, rank, _, traits)) in reader.spell_facets(&keys)? {
            let printed = if traits.contains("cantrip") {
                SpellPathRank::Cantrip
            } else {
                SpellPathRank::Ranked { rank }
            };
            ranks.insert(key.to_string(), printed);
        }
        if ranks.len() != keys.len() {
            return Err(invalid());
        }
    }
    Ok(ProgressionSubjectResult::SpellPaths {
        ranks,
        options: page,
        targets,
        total: matches.len(),
    })
}

#[test]
fn onward_paths_keep_knowledge_and_origin_constraints() {
    use NamedSpellAccess::{FromSpellSlot, Granted, InRepertoire};
    use SpellChange::{Book, Innate, Repertoire};
    assert!(compatible(&None, Innate));
    assert!(!compatible(&Some(InRepertoire), Book));
    assert!(compatible(&Some(InRepertoire), Repertoire));
    assert!(compatible(&Some(FromSpellSlot), Book));
    assert!(!compatible(&Some(FromSpellSlot), Innate));
    assert!(!compatible(
        &Some(Granted {
            grant: atlas_domain::SpellGrant::Curriculum
        }),
        Book
    ));
}
