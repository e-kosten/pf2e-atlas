//! Named prerequisite paths for spell lists and checked choices.
use super::*;
use atlas_domain::{
    Advancement, CastingRequirement, NamedSpellAccess, SpellAdvancementEffect as Benefit,
    SpellChange, SpellRecipient, SpellRule,
};
use std::collections::BTreeMap;

fn active<'a>(visit: &Visit<'a>) -> AppServiceResult<&'a PoolOffer> {
    visit
        .active
        .filter(|o| {
            matches!(visit.key, PoolKey::Spells(_))
                && o.spell.as_ref().is_some_and(|s| s.is_selection())
        })
        .ok_or_else(invalid)
}

fn compatible(access: &Option<NamedSpellAccess>, change: SpellChange) -> bool {
    match access {
        Some(NamedSpellAccess::InRepertoire) => change == SpellChange::Repertoire,
        Some(NamedSpellAccess::FromSpellSlot) => {
            matches!(
                change,
                SpellChange::Book
                    | SpellChange::Repertoire
                    | SpellChange::Familiar
                    | SpellChange::Dirge
            )
        }
        Some(NamedSpellAccess::Granted { .. }) => false,
        None => true,
    }
}

// Match a named prerequisite, not every spell on the same list. Retain the
// whole tree to explain unfulfilled co-requisites and alternative clauses.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    Tradition,
    Offer(SpellChange),
    OtherRecipient,
}

impl Scope {
    pub(super) fn for_rule(rule: SpellRule) -> Self {
        // A witch prepares from the familiar. An eidolon casting its
        // own spell does not satisfy the character’s prerequisites.
        match (rule.recipient, rule.change) {
            (SpellRecipient::Caster, _) | (SpellRecipient::Familiar, SpellChange::Familiar) => {
                Self::Offer(rule.change)
            }
            _ => Self::OtherRecipient,
        }
    }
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
            Scope::OtherRecipient => false,
        },
        ProgressionRequirementBody::Record { record_key, .. } => {
            scope != Scope::OtherRecipient && *record_key == key.to_string()
        }
        _ => node.children().iter().any(|c| relevant(c, key, scope)),
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Display {
    List,
    Graph,
    Count,
}

// Only lift an unambiguous, unqualified casting condition. Keep alternatives,
// slot/repertoire constraints and repeated references in the original tree.
fn casting_path(tree: &[ProgressionRequirementView], key: &RecordKey) -> Option<String> {
    let mut matches = super::super::flat_requirements(tree)?
        .iter()
        // Count even incompatible references. Only a plain leaf is
        // liftable below, and it is compatible with every offer.
        .filter(|leaf| relevant(leaf, key, Scope::Tradition));
    let leaf = matches.next()?;
    if matches.next().is_some() || leaf.destination.is_some() || leaf.subject_key.is_none() {
        return None;
    }
    matches!(
        &leaf.body,
        ProgressionRequirementBody::Casting {
            requirement: CastingRequirement::NamedSpell {
                qualification: None,
                access: None,
                ..
            }
        }
    )
    .then(|| leaf.path.clone())
}

pub(super) fn printed_ranks(
    reader: &ChoiceProjection<'_>,
    keys: &BTreeSet<RecordKey>,
) -> AppServiceResult<BTreeMap<RecordKey, SpellPathRank>> {
    if keys.is_empty() {
        return Ok(BTreeMap::new());
    }
    let facets = reader.spell_facets(keys)?;
    if facets.len() != keys.len() {
        return Err(invalid());
    }
    Ok(facets
        .into_iter()
        .map(|(key, (_, rank, _, traits))| {
            let printed = if traits.contains("cantrip") {
                SpellPathRank::Cantrip
            } else {
                SpellPathRank::Ranked { rank }
            };
            (key, printed)
        })
        .collect())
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
    matches_page(&reader, visit, offset, Scope::Tradition, Display::List)
}

pub(super) fn paths(
    reader: &ChoiceProjection<'_>,
    visit: Visit<'_>,
    offset: usize,
    display: Display,
) -> AppServiceResult<ProgressionSubjectResult> {
    let offer = active(&visit)?;
    let Advancement::Spell(s) = &offer.spell.as_ref().ok_or_else(invalid)?.advancement else {
        return Err(invalid());
    };
    let scope = match s.effect {
        Benefit::Rule { rule } => Scope::for_rule(rule),
        _ => return Err(invalid()),
    };
    matches_page(reader, visit, offset, scope, display)
}

// Read prerequisites once for the union of the requested ranks. A spell may
// be relevant to a repertoire and not to a spellbook, even in the same list.
fn dependents<'a>(
    reader: &'a ChoiceProjection<'_>,
    keys: &BTreeSet<RecordKey>,
    mut apply: impl FnMut(&RecordKey, &RecordKey, &[ProgressionRequirementView]),
) -> AppServiceResult<page::SelectedPage<'a>> {
    // Only direct dependents can prove a named prerequisite. Expanding
    // elective spell offers cannot add an eligible dependent.
    let options = reader.build_options(keys)?;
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
    for (key, o) in options {
        for target in o.dependents {
            if target != key {
                apply(&key, &target, selected.requirements(&target));
            }
        }
    }
    Ok(selected)
}

pub(super) fn onward(
    reader: &ChoiceProjection<'_>,
    keys: &BTreeSet<RecordKey>,
    scopes: &[Scope],
) -> AppServiceResult<Vec<BTreeSet<RecordKey>>> {
    let mut sets = vec![BTreeSet::new(); scopes.len()];
    dependents(reader, keys, |key, _, requirements| {
        for (scope, matches) in scopes.iter().zip(&mut sets) {
            if requirements.iter().any(|r| relevant(r, key, *scope)) {
                matches.insert(key.clone());
            }
        }
    })?;
    Ok(sets)
}

fn matches_page(
    reader: &ChoiceProjection<'_>,
    mut visit: Visit<'_>,
    offset: usize,
    scope: Scope,
    display: Display,
) -> AppServiceResult<ProgressionSubjectResult> {
    let mut matches = BTreeMap::new();
    let mut selected = dependents(reader, visit.members(), |key, target, requirements| {
        if requirements.iter().any(|r| relevant(r, key, scope)) {
            matches
                .entry(key.clone())
                .or_insert_with(Vec::new)
                .push(target.clone());
        }
    })?;
    if matches!(scope, Scope::Tradition) && offset > 0 && offset >= matches.len() {
        return Err(invalid());
    }
    visit.filtered = Some(matches.keys().cloned().collect());
    let mut ordered = visit.ordered();
    // The pool already orders each rank by normalized name and stable key.
    // Partition before slicing, since cantrips share printed rank 1.
    let printed = match display {
        Display::List => {
            let printed = printed_ranks(reader, visit.members())?;
            ordered.sort_by_key(|key| match printed[key] {
                SpellPathRank::Cantrip => None,
                SpellPathRank::Ranked { rank } => Some(rank),
            });
            printed
        }
        Display::Graph => printed_ranks(
            reader,
            &ordered
                .iter()
                .skip(offset)
                .take(LIST_PAGE_SIZE)
                .cloned()
                .collect(),
        )?,
        Display::Count => BTreeMap::new(),
    };
    let mut page = visit.ordered_options(reader, ordered, offset, false)?;
    let mut ranks = BTreeMap::new();
    page.member_counts_complete = true;
    let mut targets = BTreeMap::new();
    for row in &mut page.entries {
        row.member_offer = page.step.as_ref().map(|s| s.offer.clone());
        let key = RecordKey::parse(&row.navigation.record_key).map_err(|_| invalid())?;
        row.option_count = Some(matches[&key].len());
        for action in &mut row.actions {
            action.option_count = row.option_count;
        }
        // Graph's overview needs selectable members and counts, never the
        // dependent destinations or their requirement trees.
        if display == Display::Count {
            continue;
        }
        ranks.insert(key.to_string(), printed[&key]);
        let mut links = vec![];
        for target in &matches[&key] {
            let requirements = selected.requirements(target).to_vec();
            links.push(SpellDependentView {
                casting_path: if display == Display::List {
                    casting_path(&requirements, &key)
                } else {
                    None
                },
                title: record_title(selected.summaries.get(target).ok_or_else(invalid)?),
                navigation: navigation(target, reader),
                requirements,
            });
        }
        links.sort_by(|a, b| a.title.cmp(&b.title));
        targets.insert(key.to_string(), links);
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

#[test]
fn repeated_casting_stays_explicit_even_if_one_branch_is_incompatible() {
    let key: RecordKey = "spells:1234567890123456".parse().unwrap();
    let leaf = |path: &str, access| ProgressionRequirementView {
        option_count: None,
        destination: None,
        identity: None,
        label_is_summary: false,
        body: ProgressionRequirementBody::Casting {
            requirement: CastingRequirement::NamedSpell {
                record_key: key.clone(),
                qualification: None,
                access,
            },
        },
        label: "Can cast a spell".into(),
        link_suffix: None,
        subject_key: Some("casting".into()),
        path: path.into(),
        navigation: None,
        has_prerequisites: false,
        shareable: false,
        source_location: None,
    };
    let plain = leaf("0.0", None);
    let restricted = leaf("0.1", Some(NamedSpellAccess::InRepertoire));
    assert_eq!(
        casting_path(std::slice::from_ref(&plain), &key).as_deref(),
        Some("0.0")
    );
    assert!(!relevant(
        &restricted,
        &key,
        Scope::Offer(SpellChange::Book)
    ));
    let both = ProgressionRequirementView {
        body: ProgressionRequirementBody::AllOf {
            children: vec![plain, restricted],
        },
        ..leaf("0", None)
    };
    assert_eq!(casting_path(&[both], &key), None);
}
