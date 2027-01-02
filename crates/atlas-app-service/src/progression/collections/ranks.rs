//! Graph browses one rank at a time. Keep the real, earliest acquisition as
//! the address, and combine only equivalent opportunities at that rank.
//! Old unranked URLs (including List and CLI) retain their original ranges.
use super::*;
use crate::progression::steps;
use atlas_domain::{
    Advancement, SpellAdvancementEffect as Benefit, SpellChange as Change, SpellLimit, SpellPool,
    SpellRank, SpellRule, SpellTrigger,
};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
struct Terms {
    rank: u8,
    change: Change,
    scope: spell_paths::Scope,
    printed: bool,
    mixed: bool,
    count: u8,
    common: bool,
    level: Option<u8>,
}

impl Terms {
    fn read(offer: &PoolOffer) -> AppServiceResult<Self> {
        let spell = offer.spell.as_ref().ok_or_else(invalid)?;
        let Advancement::Spell(s) = &spell.advancement else {
            return Err(invalid());
        };
        let mut printed = false;
        let mut mixed = false;
        let (rank, rule, count, common) = match s.effect {
            Benefit::Rule { rule } => {
                let rank = match rule.learned_rank {
                    SpellRank::Cantrip => 0,
                    SpellRank::CantripOrFirst => {
                        mixed = true;
                        printed = true;
                        1
                    }
                    SpellRank::Exact { rank } => rank,
                    SpellRank::Through { maximum } => {
                        // Only a recurring book schedule has parallel offers
                        // for earlier printed ranks. A one-time innate or tier
                        // pick must keep its entire eligible range.
                        printed = rule.adds_each_level();
                        maximum
                    }
                    _ => return Err(invalid()),
                };
                (
                    rank,
                    rule,
                    rule.picks().ok_or_else(invalid)?,
                    rule.pool == SpellPool::Common,
                )
            }
            _ => return Err(invalid()),
        };
        Ok(Self {
            rank,
            change: rule.change,
            scope: spell_paths::Scope::for_rule(rule),
            printed,
            mixed,
            count,
            common,
            level: spell.scheduled_level,
        })
    }
    fn slice(mut self, rank: u8) -> Option<Self> {
        if self.rank != rank && !(self.mixed && rank == 0) {
            return None;
        }
        self.rank = rank;
        Some(self)
    }
    fn includes(self, printed: &BTreeMap<RecordKey, SpellPathRank>, key: &RecordKey) -> bool {
        !self.printed
            || printed.get(key)
                == Some(&if self.rank == 0 {
                    SpellPathRank::Cantrip
                } else {
                    SpellPathRank::Ranked { rank: self.rank }
                })
    }
}

struct Occasion<'a> {
    offer: &'a PoolOffer,
    terms: Terms,
    route: Route,
    key: &'a PoolKey,
    link: ProgressionLinkView,
    // Only the selected source carries the visit's checked display filters.
    filtered: Option<&'a BTreeSet<RecordKey>>,
}

impl Occasion<'_> {
    fn spell(&self) -> AppServiceResult<&SpellOfferView> {
        self.link
            .step
            .as_ref()
            .and_then(|s| s.spell.as_deref())
            .ok_or_else(invalid)
    }

    fn series(&self) -> AppServiceResult<String> {
        let spell = self.spell()?;
        let source = &spell.source;
        // A class's initial rank-one picks and the subsequent level-two
        // additions share the same candidates, but have separate quantities.
        // Keep both as explicit occurrences in the inspector.
        if spell.schedule_track.is_some()
            && let Benefit::Rule { mut rule } = source.effect
        {
            rule.amount = atlas_domain::SpellAmount::Permission;
            rule.learned_rank = SpellRank::Unspecified;
            rule.trigger = SpellTrigger::Acquisition;
            return steps::key((
                &self.offer.provider,
                self.key,
                &self.route.inputs,
                &spell.via,
                &source.field,
                &source.archetype,
                source.mode,
                &source.journal,
                rule,
                &spell.condition,
                &spell.trigger,
                &self.offer.members,
                &self.offer.conditional_members,
            ));
        }
        Ok(spell.series.clone())
    }

    fn detail(&self, spell: &SpellOfferView, later: bool) -> String {
        let terms = self.terms;
        let n = terms.count;
        let rank = terms.rank;
        let noun = if n == 1 { "spell" } else { "spells" };
        let common = if terms.common { "common " } else { "" };
        if rank == 0 {
            let cantrip = if n == 1 { "cantrip" } else { "cantrips" };
            format!("Choose {n} {common}{cantrip}.")
        } else if let Some(trigger) = &spell.trigger
            && let Benefit::SpellSlot { rank: slot, .. } = trigger.effect
            && matches!(spell.source.effect, Benefit::Rule { rule } if matches!(rule.learned_rank,SpellRank::Through{..}))
        {
            format!(
                "When you gain the rank-{slot} slot, add {n} {common}{noun} of rank {rank} or lower."
            )
        } else if terms.change == Change::Innate {
            // The reviewed terms include frequency, cast rank and any enhancement.
            spell.source.written.clone()
        } else if terms.printed {
            let range = if rank > 1 {
                format!("ranks 1–{rank}")
            } else {
                "rank 1".into()
            };
            let when = if later && let Some(level) = terms.level {
                format!("From level {level}, add")
            } else {
                "Add".into()
            };
            format!(
                "{when} {n} {noun} each level, shared across {range} and higher ranks as you gain slots."
            )
        } else if spell.trigger.is_some() {
            format!("When you gain the rank-{rank} slot, add {n} {common}{noun} of that rank.")
        } else if later && let Some(level) = terms.level {
            format!("At level {level}, add {n} more.")
        } else {
            format!("Add {n} rank-{rank} {noun}.")
        }
    }
}

/// Hold the checked routes while grouping Graph ranks. No link decoding or pool lookup.
#[derive(Default)]
pub(super) struct Ranks<'a>(Vec<Occasion<'a>>);

impl<'a> Ranks<'a> {
    pub(super) fn add(
        &mut self,
        key: &'a PoolKey,
        offer: &'a PoolOffer,
        route: Route,
        link: ProgressionLinkView,
    ) -> AppServiceResult<()> {
        let terms = Terms::read(offer)?;
        if terms.mixed {
            self.0.push(Occasion {
                terms: Terms { rank: 0, ..terms },
                offer,
                route: route.clone(),
                key,
                link: link.clone(),
                filtered: None,
            });
        }
        self.0.push(Occasion {
            terms,
            offer,
            route,
            key,
            link,
            filtered: None,
        });
        Ok(())
    }
    pub(super) fn append(
        self,
        reader: &ChoiceProjection<'_>,
        links: &mut Vec<ProgressionLinkView>,
    ) -> AppServiceResult<()> {
        if !self.0.is_empty() {
            links.extend(project(reader, self.0)?.into_iter().map(|s| s.choice));
        }
        Ok(())
    }
}

impl Visit<'_> {
    pub(super) fn bind_rank(
        &mut self,
        reader: &ChoiceProjection<'_>,
        rank: u8,
    ) -> AppServiceResult<()> {
        if !matches!(self.key, PoolKey::Spells(_)) {
            return Err(invalid());
        }
        let terms = Terms::read(self.active.ok_or_else(invalid)?)?
            .slice(rank)
            .ok_or_else(invalid)?;
        if terms.printed {
            let ranks = spell_paths::printed_ranks(reader, self.domain())?;
            self.qualified = Some(
                self.domain()
                    .iter()
                    .filter(|key| terms.includes(&ranks, key))
                    .cloned()
                    .collect(),
            );
        }
        Ok(())
    }

    pub(super) fn rank_sources(
        &self,
        reader: &ChoiceProjection<'_>,
        rank: u8,
        offset: usize,
        active_only: bool,
    ) -> AppServiceResult<ProgressionChoiceSourcesView> {
        let active = self.active.ok_or_else(invalid)?;
        let mut occasions = vec![];
        for offer in &self.collection.offers {
            if !offer.spell.as_ref().is_some_and(|s| s.is_selection())
                || active_only && offer.provider != active.provider
                || self
                    .route
                    .member
                    .as_ref()
                    .is_some_and(|m| !offer.members.contains(m))
            {
                continue;
            }
            let Some(terms) = Terms::read(offer)?.slice(rank) else {
                continue;
            };
            let link = self.source(reader, offer)?;
            let route = self.source_route(offer)?;
            occasions.push(Occasion {
                terms,
                offer,
                route,
                key: self.key,
                link,
                filtered: std::ptr::eq(active, offer).then(|| self.members()),
            });
        }
        let mut rows = project(reader, occasions)?;
        // Keep the active source even for an empty filtered visit. Only
        // comparable sources with actual paths may be drawn alongside it.
        let active_scope = self.address().scope(self.key)?;
        rows.retain(|row| {
            row.choice.visit_scope == active_scope
                || !active_only
                    && row
                        .choice
                        .step
                        .as_ref()
                        .and_then(|s| s.spell.as_ref())
                        .and_then(|s| s.graph.as_ref())
                        .is_some_and(|g| g.onward > 0)
        });
        let next_offset = (offset + LIST_PAGE_SIZE < rows.len()).then_some(offset + LIST_PAGE_SIZE);
        Ok(ProgressionChoiceSourcesView {
            entries: rows.into_iter().skip(offset).take(LIST_PAGE_SIZE).collect(),
            next_offset,
        })
    }
}

fn project(
    reader: &ChoiceProjection<'_>,
    mut occasions: Vec<Occasion<'_>>,
) -> AppServiceResult<Vec<ProgressionChoiceSourceView>> {
    if occasions.is_empty() {
        return Ok(vec![]);
    }
    occasions.sort_by_key(|o| (o.terms.rank, o.terms.level));
    let providers = record_summaries(reader, occasions.iter().map(|o| &o.offer.provider))?;
    let keys = occasions
        .iter()
        .filter(|o| o.terms.printed)
        .flat_map(|o| o.offer.members.iter().cloned())
        .collect();
    let printed = spell_paths::printed_ranks(reader, &keys)?;
    let mut scopes = vec![];
    let mut groups: Vec<Vec<Occasion<'_>>> = vec![];
    let mut index = BTreeMap::new();
    for o in occasions {
        if o.route
            .member
            .as_ref()
            .is_some_and(|m| !o.terms.includes(&printed, m))
        {
            continue;
        }
        if !scopes.contains(&o.terms.scope) {
            scopes.push(o.terms.scope)
        }
        let group = index.entry((o.terms.rank, o.series()?)).or_insert_with(|| {
            groups.push(vec![]);
            groups.len() - 1
        });
        groups[*group].push(o);
    }
    let keys = groups
        .iter()
        .flat_map(|g| {
            g[0].filtered
                .unwrap_or(&g[0].offer.members)
                .iter()
                .filter(|k| g[0].terms.includes(&printed, k))
                .cloned()
        })
        .collect();
    let paths = spell_paths::onward(reader, &keys, &scopes)?;
    let mut rows = vec![];
    for mut group in groups {
        let summary = providers
            .get(&group[0].offer.provider)
            .ok_or_else(invalid)?;
        let level = display_level(summary);
        let mut details = Vec::new();
        for (i, o) in group.iter().enumerate() {
            if i > 0
                && o.terms.printed
                && group[i - 1].terms.printed
                && group[i - 1].terms.count == o.terms.count
            {
                continue;
            }
            let spell = o.spell()?;
            if o.terms.change == Change::Casting
                || (o.terms.rank == 0 && o.terms.scope == spell_paths::Scope::OtherRecipient)
            {
                details.push(spell.source.written.clone());
            } else if !o.terms.mixed && (o.terms.rank != 0 || spell.schedule_track.is_some()) {
                details.push(o.detail(spell, i > 0));
            }
        }
        let grouped = group.len() > 1;
        let Occasion {
            offer,
            terms,
            mut route,
            key,
            mut link,
            filtered,
        } = group.remove(0);
        let domain: BTreeSet<_> = offer
            .members
            .iter()
            .filter(|k| terms.includes(&printed, k))
            .cloned()
            .collect();
        let eligible = &paths[scopes
            .iter()
            .position(|c| *c == terms.scope)
            .ok_or_else(invalid)?];
        // A scoped Search visit remains traceable even for a terminal spell.
        // General reverse discovery shows the same spell paths as forward.
        if route.graph_rank.is_none()
            && route.member.as_ref().is_some_and(|m| !eligible.contains(m))
        {
            continue;
        }
        let onward = filtered.unwrap_or(&domain).intersection(eligible).count();
        route.graph_rank = Some(terms.rank);
        link.visit_scope = route.scope(key)?;
        link.witness = encode("collection:", &(key, &route))?;
        if route.spells.is_empty() {
            link.option_count = Some(domain.len());
        }
        let member = route.member.take();
        let step = link.step.as_mut().ok_or_else(invalid)?;
        steps::bind_collection(step, offer, &domain, levels::maximum(offer))?;
        let spell = step.spell.as_mut().ok_or_else(invalid)?;
        spell.offer_scope = route.scope(key)?;
        spell.structural_count = domain.len();
        spell.conditional_candidates = domain.intersection(&offer.conditional_members).count();
        if !route.spells.is_empty()
            && let Some(members) = filtered
        {
            details.push(spells::filter_note(members.len(), domain.len()));
        }
        spell.browse = route.search(key, offer);
        spell.search_all = route.search_all();
        let PoolKey::Spells(tradition) = key else {
            return Err(invalid());
        };
        let tradition = tradition.as_str();
        let rank = terms.rank;
        if terms.mixed {
            details.push(
                "Choose one spell across both ranks, from the tradition of your Adapted Cantrip."
                    .into(),
            );
            if rank == 1 {
                details.push("You cannot prepare or learn heightened versions or select this as a signature spell.".into());
            }
        }
        let label = if rank == 0 && spell.schedule_track.is_some() {
            format!(
                "{}{} cantrips",
                tradition[..1].to_uppercase(),
                &tradition[1..]
            )
        } else if rank == 0 {
            let common = if terms.common { "common " } else { "" };
            let noun = if terms.count == 1 {
                "cantrip"
            } else {
                "cantrips"
            };
            format!("Choose {} {common}{tradition} {noun}", terms.count)
        } else if !terms.printed
            && rank > 1
            && matches!(spell.source.effect, Benefit::Rule { rule } if matches!(rule.learned_rank, SpellRank::Through { .. }))
        {
            format!("Ranks 1–{rank} {tradition} spells")
        } else {
            format!("Rank {rank} {tradition} spells")
        };
        let label = if matches!(spell.source.effect, Benefit::Rule { rule } if rule.limit == SpellLimit::FeyGift)
        {
            format!("{label} · Fey")
        } else {
            label
        };
        let mut timing = if spell.schedule_track.is_some() {
            format!("From level {}", terms.level.unwrap_or(1))
        } else if let Some(trigger) = &spell.trigger {
            let rank = match trigger.effect {
                Benefit::SpellSlot { rank, .. } => rank,
                _ => rank,
            };
            let qualifier = if let Some(note) = catalog::catch_up(trigger, terms.level) {
                details.push(note.into());
                "Earliest"
            } else {
                "Normally"
            };
            terms.level.or(level).map_or_else(
                || format!("Rank-{rank} slot"),
                |level| format!("Rank-{rank} slot · {qualifier} level {level}"),
            )
        } else {
            terms
                .level
                .or(level)
                .map_or_else(|| "On acquisition".into(), |level| format!("Level {level}"))
        };
        if let Some(branch) = &spell.casting_branch {
            timing = format!("{branch} · {timing}");
        }
        if let Some(condition) = &spell.condition {
            use atlas_domain::{Condition, GuardTest};
            if let Some(class) = &spell.class_branch
                && spell.schedule_track.is_none()
            {
                timing = format!("{class} · {timing}");
            }
            // A class label covers the simple condition. A conjunction still
            // needs the full earlier-choice requirement in the preview.
            if spell.class_branch.is_none() || matches!(condition, Condition::All(_)) {
                let guard = match condition {
                    Condition::Test(GuardTest::Capability {
                        test: atlas_domain::CapabilityGuard::Restriction { text },
                    }) => text.clone(),
                    _ => crate::progression::qualification::outcome_guard(condition)
                        .map(|text| format!("If {text}."))
                        .unwrap_or_else(|| "Check the source for additional conditions.".into()),
                };
                details.insert(0, guard);
            }
        }
        if matches!(
            spell.source.effect,
            Benefit::Rule {
                rule: SpellRule {
                    change: Change::Innate,
                    limit: SpellLimit::AtWill | SpellLimit::AtWillDamage { .. },
                    ..
                }
            }
        ) {
            details.push("Cast at will as an innate spell.".into());
        }
        if rank == 0
            && spell.schedule_track.is_none()
            && let Benefit::Rule { rule } = spell.source.effect
        {
            let restriction = match rule.limit {
                SpellLimit::AtWillDamage { deals_damage: true } => {
                    Some("The cantrip must deal damage.".to_owned())
                }
                SpellLimit::AtWillDamage {
                    deals_damage: false,
                } => Some("The cantrip can’t deal damage or cause other direct harm.".to_owned()),
                SpellLimit::SpellAttack => {
                    Some("The cantrip must require a spell attack roll.".to_owned())
                }
                SpellLimit::IllusionOrMental => {
                    Some("Only illusion or mental cantrips qualify.".to_owned())
                }
                SpellLimit::MinimumSpellAttacks { count } => Some(format!(
                    "At least {count} of your choices must require a spell attack roll."
                )),
                _ => None,
            };
            details.extend(restriction);
            if rule.change == Change::Preparation {
                details.push("Prepare it in addition to your usual cantrips each day.".into());
            }
        }
        let group = match terms.change {
            Change::Book => "Spellbook",
            Change::Dirge => "Dirge",
            Change::Familiar => "Familiar",
            Change::Repertoire => "Repertoire",
            Change::Innate => "Innate spells",
            _ => "Spells",
        };
        if terms.change == Change::Repertoire
            && rank > 1
            && matches!(spell.source.effect,Benefit::Rule{rule} if rule.trigger==SpellTrigger::OrdinarySlot)
        {
            details.push("You can learn lower-rank spells heightened to this rank.".into());
        }
        if matches!(spell.source.effect, Benefit::Rule { rule } if rule.limit == SpellLimit::Cold) {
            details.push("Only cold spells qualify. You may learn a lower-rank spell heightened to this rank.".into());
        }
        if let Some(access) = &spell.access_qualification {
            details.push(access.clone())
        } else if spell.conditional_candidates > 0 {
            details
                .push("Other than common spells, only those learned or discovered qualify.".into())
        }
        // The connection previews the whole rank. Its first occasion alone
        // would hide later additions to the same repertoire or spellbook.
        if grouped {
            link.qualifications = std::iter::once(timing.clone())
                .chain(details.iter().cloned())
                .collect();
            if let Some(member) = member.filter(|m| offer.conditional_members.contains(m)) {
                link.qualifications
                    .push(spells::restriction(offer, &member));
            }
            if let Some(journal) = &spell.source.journal {
                link.qualifications.push(journal.heading.clone());
            }
        }
        spell.graph = Some(SpellGraphRankView {
            rank,
            label,
            timing,
            details,
            onward,
            group: group.into(),
            provider: record_title(summary),
        });

        let mut provider = graph::record_node(reader, summary);
        provider.visit_scope = route.inputs.spell_scope(reader, &offer.provider)?;
        rows.push(ProgressionChoiceSourceView {
            provider,
            choice: link,
            via: None,
            through: None,
            member: None,
        });
    }
    Ok(rows)
}
