//! Conditions shared by spell-list selections and their incoming links.
use super::*;
pub(in crate::progression) fn restriction(offer: &PoolOffer, member: &RecordKey) -> String {
    if let Some(spell) = &offer.spell
        && let Some(gifts) = spell.gifts.get(member)
        && let Advancement::Spell(source) = &spell.advancement
        && let Benefit::Rule { rule } = source.effect
        && let Some(family) = super::super::steps::gift_source(rule.limit)
    {
        let mut names = vec![];
        for gift in gifts {
            let mut branches = vec![];
            if let Some(condition) = &gift.branch {
                condition.visit(&mut String::new(), 0, false, &mut |term, _, _, _| {
                    if let atlas_domain::ActivationCondition::Test(
                        atlas_domain::GuardTest::PriorSelection { value, .. },
                    ) = term
                    {
                        branches.push(super::super::qualification::option_label(value));
                    }
                });
            }
            let title = gift
                .title
                .strip_prefix("Bloodline: ")
                .unwrap_or(&gift.title);
            names.push(if branches.is_empty() {
                title.to_owned()
            } else {
                format!("{title} ({})", branches.join(" or "))
            });
        }
        let alternative = if gifts.iter().any(|g| g.off_list) {
            ""
        } else {
            " or separate learning or discovery"
        };
        let names = names.join(" or ");
        return if rule.limit == atlas_domain::SpellLimit::BloodlineGiftPool {
            format!("Requires the {names} bloodline{alternative}.")
        } else {
            format!("Requires {names} as your {family}{alternative}.")
        };
    }
    if let Some(spell) = &offer.spell
        && let Advancement::Spell(source) = &spell.advancement
        && let Benefit::Rule { rule } = source.effect
    {
        if matches!(
            rule.limit,
            atlas_domain::SpellLimit::AtWillDamage {
                deals_damage: false
            }
        ) {
            return "Check that this cantrip causes no other direct harm. Non-common spells also require access.".into();
        }
        match rule.pool {
            SpellPool::CommonOrAccess => return "Requires access to this spell.".into(),
            SpellPool::CommonOrAccessAndLearned => {
                return "Requires both access to this spell and successful use of Learn a Spell."
                    .into();
            }
            SpellPool::CommonOrLearnedOrAccess => {
                return "Requires learning, discovery, or access to this spell.".into();
            }
            _ => {}
        }
    }
    "Requires learning or discovery.".into()
}

pub(super) fn filter_note(count: usize, total: usize) -> String {
    format!("Filtered to {count} of {total} candidates by the original link.")
}

pub(in crate::progression) fn source_notes(
    offer: &PoolOffer,
    member: Option<&RecordKey>,
) -> Vec<String> {
    let mut notes = catalog::notes(offer);
    if let Some(key) = member.filter(|m| offer.conditional_members.contains(*m)) {
        notes.push(restriction(offer, key));
    }
    notes
}

use atlas_domain::{
    Advancement, QueryCompare, QueryExpression, QueryLiteral, QueryPredicate, QuerySetMatch,
    SpellAdvancementEffect as Benefit, SpellPool, SpellRank,
};
use std::collections::BTreeMap;

pub(super) type Filters = BTreeMap<String, String>;
const NAME: &str = "spell_name";
const RANK: &str = "spell_rank";
const TRAIT: &str = "spell_trait";
const RARITY: &str = "spell_rarity";

/// A CLI narrowing applies to a freshly issued visit. Preserve prior answers
/// and use the ordinary visit read to check all facet values in one pass.
pub(in crate::progression) fn narrow(
    request: &mut ProgressionSubjectRequest,
    filters: Filters,
) -> AppServiceResult<()> {
    let Some(key @ PoolKey::Spells(_)) = super::key(&request.key)? else {
        return Err(invalid());
    };
    let mut route = Route::parse(&key, request.visit_scope.as_deref())?;
    if !matches!(
        request.read,
        ProgressionSubjectRead::ChoiceOverview { paths_only: false }
            | ProgressionSubjectRead::ChoiceOptions { .. }
    ) || !route.spells.is_empty()
        || route.source.is_none() && route.group.is_none()
    {
        return Err(invalid());
    }
    route.member = None;
    route.spells = filters;
    request.visit_scope = route.scope(&key)?;
    Ok(())
}

impl Visit<'_> {
    pub(super) fn edit_spell(
        &self,
        edit: &ProgressionInputEdit,
    ) -> AppServiceResult<Option<String>> {
        let mut route = self.address();
        route.member = None;
        match (edit.operation, edit.value.as_ref()) {
            (ProgressionInputOperation::Set, Some(text)) => {
                route.spells.insert(edit.input.clone(), text.clone());
            }
            (ProgressionInputOperation::Clear, None)
                if [NAME, RANK, TRAIT, RARITY].contains(&edit.input.as_str()) =>
            {
                route.spells.remove(&edit.input);
            }
            _ => return Err(invalid()),
        }
        route.scope(self.key)
    }
    pub(super) fn spell_filters(
        &mut self,
        reader: &ChoiceProjection<'_>,
        ctx: Option<&mut ProgressionPathContextView>,
    ) -> AppServiceResult<()> {
        let filters = &self.route.spells;
        if ctx.is_none() && filters.is_empty() {
            return Ok(());
        }
        if !matches!(self.key, PoolKey::Spells(_)) || self.active.or(self.group).is_none() {
            return if filters.is_empty() {
                Ok(())
            } else {
                Err(invalid())
            };
        }
        let facets = reader.spell_facets(self.domain())?;
        let mut ranks = BTreeSet::new();
        let mut rarities = BTreeSet::new();
        let mut traits = BTreeSet::new();
        let mut matched = BTreeSet::new();
        let text = filters.get(NAME).map(|s| s.to_lowercase());
        if filters.iter().any(|(k, v)| {
            !matches!(k.as_str(), NAME | RANK | TRAIT | RARITY)
                || v.trim() != v
                || v.is_empty()
                || v.len() > 128
                || v.chars().any(char::is_control)
        }) {
            return Err(invalid());
        }
        for (key, (name, rank, rarity, tags)) in facets {
            let rank = rank.to_string();
            if text
                .as_ref()
                .is_none_or(|q| name.to_lowercase().contains(q))
                && filters.get(RANK).is_none_or(|r| *r == rank)
                && filters.get(RARITY).is_none_or(|r| *r == rarity)
                && filters.get(TRAIT).is_none_or(|t| tags.contains(t))
            {
                matched.insert(key);
            }
            ranks.insert(rank);
            if !rarity.is_empty() {
                rarities.insert(rarity);
            }
            traits.extend(tags);
        }
        let mut ctx = ctx;
        for (key, label, values) in [
            (NAME, "Spell name", BTreeSet::new()),
            (RANK, "Printed rank", ranks),
            (TRAIT, "Trait", traits),
            (RARITY, "Rarity", rarities),
        ] {
            let selected = filters.get(key);
            if key != NAME && selected.is_some_and(|s| !values.contains(s)) {
                return Err(invalid());
            }
            if let Some(c) = ctx.as_deref_mut()
                && (key == NAME || values.len() > 1 || selected.is_some())
            {
                let value = |v: &String| ProgressionInputOptionView {
                    key: v.clone(),
                    title: if key == NAME {
                        v.clone()
                    } else {
                        v.replace('-', " ")
                    },
                };
                c.controls.push(ProgressionInputView {
                    toggle: false,
                    groups: false,
                    key: key.into(),
                    label: label.into(),
                    placeholder: if key == NAME {
                        "Filter by name".into()
                    } else {
                        "All".into()
                    },
                    multiple: false,
                    max_selections: None,
                    total: values.len(),
                    options: values.iter().map(value).collect(),
                    selected: selected.into_iter().map(value).collect(),
                    origin: None,
                    next_offset: None,
                });
            }
        }
        if !filters.is_empty() {
            self.filtered = Some(matched);
        }
        Ok(())
    }
    pub(super) fn spell_summary(&self) -> String {
        let omitted = if self.route.spells.contains_key(NAME) {
            "all local spell filters, pick count and source conditions"
        } else {
            "the pick count and source conditions"
        };
        format!(
            "Showing {} of {} candidates. Using the filter alone omits {omitted}.",
            self.members().len(),
            self.domain().len()
        )
    }
    pub(super) fn search(&self) -> Option<ReferenceFilterActionView> {
        self.route.search(self.key, self.active.or(self.group)?)
    }
}

impl Route {
    pub(in crate::progression) fn search_all(&self) -> Option<bool> {
        self.spells.contains_key(NAME).then_some(true)
    }
    pub(in crate::progression) fn search(
        &self,
        key: &PoolKey,
        offer: &PoolOffer,
    ) -> Option<ReferenceFilterActionView> {
        scoped_search(key, offer, &self.spells, self.graph_rank)
    }
}

pub(in crate::progression) fn scoped_search(
    key: &PoolKey,
    offer: &PoolOffer,
    filters: &Filters,
    graph_rank: Option<u8>,
) -> Option<ReferenceFilterActionView> {
    let PoolKey::Spells(tradition) = key else {
        return None;
    };
    let spell = offer.spell.as_ref()?;
    let Advancement::Spell(source) = &spell.advancement else {
        return None;
    };
    let (cantrip, common, rank) = match source.effect {
        Benefit::Rule { rule } => {
            let rank = match (rule.candidate_rank(), graph_rank) {
                (SpellRank::CantripOrFirst, Some(0)) => SpellRank::Cantrip,
                (SpellRank::CantripOrFirst, Some(1)) => SpellRank::Exact { rank: 1 },
                (SpellRank::Through { maximum }, Some(rank))
                    if rule.adds_each_level() && rank == maximum =>
                {
                    SpellRank::Exact { rank }
                }
                (rank, _) => rank,
            };
            (
                rank == SpellRank::Cantrip,
                rule.pool == SpellPool::Common,
                rank,
            )
        }
        _ => return None,
    };
    let mut children = atlas_record::progression::spell_choice_filters(*tradition, cantrip, common);
    if let Benefit::Rule { rule } = source.effect {
        atlas_record::progression::qualify_spell_pool(&mut children, rule.limit);
    }
    let cmp = |field: &str, op, value| {
        QueryPredicate::new(QueryExpression::Compare {
            field: field.into(),
            op,
            value,
        })
    };
    if rank == SpellRank::CantripOrFirst {
        children.push(cmp(
            "spell.rank",
            QueryCompare::Eq,
            QueryLiteral::Number(1.into()),
        ));
        let alternatives = [
            atlas_record::progression::spell_choice_filters(*tradition, true, common),
            children,
        ];
        children = vec![QueryPredicate::new(QueryExpression::AnyOf {
            children: alternatives
                .into_iter()
                .map(|children| QueryPredicate::new(QueryExpression::AllOf { children }))
                .collect(),
        })];
    } else if !cantrip {
        let (op, n) = match rank {
            SpellRank::Exact { rank } => (QueryCompare::Eq, rank),
            SpellRank::Through { maximum } => (QueryCompare::Lte, maximum),
            _ => return None,
        };
        children.push(cmp("spell.rank", op, QueryLiteral::Number(n.into())));
    }
    // Listed rank can differ from printed rank. The exact exceptions
    // form their own branch, before refinements that apply to both.
    let gifts: Vec<_> = spell
        .gifts
        .iter()
        .filter(|(_, g)| g.iter().any(|gift| gift.off_list))
        .map(|(key, _)| QueryLiteral::String(key.to_string()))
        .collect();
    if !gifts.is_empty() {
        // The offer still selects non-focus spells (or cantrips). Keep Kind
        // in the outer conjunction so normal Search tools see that scope.
        let (mut shared, ordinary): (Vec<_>, Vec<_>) =
            children
                .into_iter()
                .partition(|term| match &term.expression {
                    QueryExpression::In { field, .. } => field == "kind",
                    QueryExpression::Compare { field, .. } => field == "spell.focus",
                    _ => false,
                });
        shared.push(QueryPredicate::new(QueryExpression::AnyOf {
            children: vec![
                QueryPredicate::new(QueryExpression::AllOf { children: ordinary }),
                QueryPredicate::new(QueryExpression::In {
                    field: atlas_domain::query::RECORD_KEY.into(),
                    values: gifts,
                }),
            ],
        }));
        children = shared;
    }
    if !spell.excluded_packs.is_empty() {
        children.push(QueryPredicate::new(QueryExpression::Not {
            predicate: Box::new(QueryPredicate::new(QueryExpression::In {
                field: "source.pack.id".into(),
                values: spell
                    .excluded_packs
                    .iter()
                    .cloned()
                    .map(QueryLiteral::String)
                    .collect(),
            })),
        }));
    }
    for (key, value) in filters.iter().filter(|_| !filters.contains_key(NAME)) {
        match key.as_str() {
            RANK => children.push(cmp(
                "spell.rank",
                QueryCompare::Eq,
                QueryLiteral::Number(value.parse::<u8>().ok()?.into()),
            )),
            TRAIT => children.push(QueryPredicate::new(QueryExpression::SetMatch {
                field: "traits".into(),
                op: QuerySetMatch::IncludesAny,
                values: vec![value.clone()],
            })),
            RARITY => children.push(cmp(
                "rarity",
                QueryCompare::Eq,
                QueryLiteral::String(value.clone()),
            )),
            _ => {}
        }
    }
    let predicate = QueryPredicate::new(QueryExpression::AllOf { children });
    atlas_search::validate_query(&predicate).ok()?;
    Some(ReferenceFilterActionView {
        label: if filters.contains_key(NAME) {
            "Search all candidates".into()
        } else {
            "Open in Search".into()
        },
        predicate,
    })
}
