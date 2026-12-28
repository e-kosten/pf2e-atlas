//! A browsing limit affects pages, never the source of a feat offer.
use super::*;
use atlas_record::progression::{access::AccessMechanism, decisions::Terms};

pub(super) fn exact(key: &PoolKey) -> bool {
    supported(key)
        || matches!(
            key,
            PoolKey::Ancestry(_)
                | PoolKey::Archetype(_)
                | PoolKey::Lineage(_)
                | PoolKey::Evolution
                | PoolKey::Spellshape(_)
                | PoolKey::Impulse(_)
        )
}

pub(super) fn supported(key: &PoolKey) -> bool {
    matches!(key, PoolKey::Class(_) | PoolKey::General | PoolKey::Skill)
}

pub(super) fn maximum(offer: &PoolOffer) -> Option<u8> {
    match &offer.source {
        PoolSource::Selector { mechanism, .. } => match mechanism.as_ref() {
            AccessMechanism::Selectable { selection, .. } => selection.maximum_level(),
            AccessMechanism::MulticlassPool {
                maximum_feat_level, ..
            } => *maximum_feat_level,
            _ => None,
        },
        PoolSource::Decision(d) => match d.mode {
            Terms::General | Terms::Wizard | Terms::Fury | Terms::InstinctAbility | Terms::Monk => {
                Some(1)
            }
            Terms::Kinetic | Terms::Synergy => Some(2),
            Terms::AdvancedGeneral => Some(7),
            _ => None,
        },
        _ => None,
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Exact {
    #[default]
    Unlisted,
    At(u8),
}
impl Exact {
    fn key(self) -> String {
        match self {
            Self::Unlisted => "unlisted".into(),
            Self::At(n) => format!("exact:{n}"),
        }
    }
}

impl Visit<'_> {
    pub(super) fn has_other_restrictions(&self) -> bool {
        // Only offer a second way out when leaving the offer would add
        // alternatives that the level field cannot reveal on its own.
        self.collection.members.difference(self.domain()).any(|k| {
            self.ceiling
                .is_none_or(|cap| self.collection.level(k).is_none_or(|l| l <= cap))
        })
    }

    fn offered<'a>(&'a self, key: &'a RecordKey) -> impl Iterator<Item = u8> + 'a {
        self.collection
            .offers
            .iter()
            .filter(|o| matches!(o.source, PoolSource::Archetype))
            .filter_map(|o| o.witnesses.get(key))
            .flatten()
            .map(|a| a.fact.mechanism.level())
    }
    pub(super) fn ordered(&self) -> Vec<RecordKey> {
        let mut keys = self.collection.ordered(self.members());
        if matches!(self.key, PoolKey::Archetype(_)) {
            keys.sort_by_key(|k| {
                self.offered(k)
                    .min()
                    .or_else(|| self.collection.level(k))
                    .unwrap_or(u8::MAX)
            });
        }
        keys
    }
    pub(super) fn matches(
        &self,
        key: &RecordKey,
        exact: Option<Exact>,
        maximum: Option<u8>,
    ) -> bool {
        let test = |level: Option<u8>| match exact {
            Some(Exact::Unlisted) => level.is_none(),
            Some(Exact::At(n)) => level == Some(n),
            None => maximum.is_none_or(|n| level.is_some_and(|v| v <= n)),
        };
        let mut offers = self.offered(key).peekable();
        if offers.peek().is_some() {
            offers.any(|l| test(Some(l)))
        } else {
            test(self.collection.level(key))
        }
    }

    pub(super) fn filter(
        &mut self,
        requested: Option<u8>,
        at: Option<Exact>,
    ) -> AppServiceResult<()> {
        self.ceiling = self
            .active
            .or(self.group)
            .filter(|_| supported(self.key))
            .and_then(maximum);
        if requested.is_some_and(|level| {
            !supported(self.key)
                || !(1..=20).contains(&level)
                || self.ceiling.is_some_and(|cap| level >= cap)
        }) || at.is_some_and(|v| {
            !exact(self.key) || requested.is_some() || !self.valid_exact(v) || self.exceeds(v)
        }) {
            return Err(invalid());
        }
        if requested.is_some() || at.is_some() {
            self.filtered = Some(
                self.domain()
                    .iter()
                    .filter(|k| self.matches(k, at, requested))
                    .cloned()
                    .collect(),
            );
        }
        self.maximum = requested.or(self.ceiling);
        self.exact = at;
        Ok(())
    }
    fn valid_exact(&self, at: Exact) -> bool {
        match at {
            Exact::At(n) => (1..=20).contains(&n),
            Exact::Unlisted => self
                .collection
                .members
                .iter()
                .any(|k| self.matches(k, Some(at), None)),
        }
    }
    fn exceeds(&self, at: Exact) -> bool {
        self.ceiling.is_some_and(|cap| match at {
            Exact::At(n) => n > cap,
            Exact::Unlisted => true,
        })
    }
    pub(super) fn edit_level(
        &self,
        edit: &ProgressionInputEdit,
    ) -> AppServiceResult<Option<String>> {
        if !exact(self.key) || edit.input != "level" {
            return Err(invalid());
        }
        let (at, requested) = match (edit.operation, edit.value.as_deref()) {
            (ProgressionInputOperation::Clear, None) => (None, None),
            (ProgressionInputOperation::Set, Some(value)) => {
                if let Some(s) = value.strip_prefix("exact:") {
                    let at = Exact::At(s.parse().map_err(|_| invalid())?);
                    if !self.valid_exact(at) || value != at.key() {
                        return Err(invalid());
                    }
                    (Some(at), None)
                } else if value == "unlisted" && self.valid_exact(Exact::Unlisted) {
                    (Some(Exact::Unlisted), None)
                } else {
                    let level = value.parse::<u8>().map_err(|_| invalid())?;
                    if !supported(self.key)
                        || !(1..=20).contains(&level)
                        || level.to_string() != value
                    {
                        return Err(invalid());
                    }
                    (None, Some(level))
                }
            }
            _ => return Err(invalid()),
        };
        let leave = at.map_or_else(
            || {
                self.ceiling
                    .is_some_and(|cap| requested.is_none_or(|l| l > cap))
            },
            |at| self.exceeds(at),
        );
        let mut route = if leave {
            Route::default()
        } else {
            self.route.clone()
        };
        if route
            .member
            .as_ref()
            .is_some_and(|k| !self.matches(k, at, requested))
        {
            route.member = None;
        }
        route.exact = at;
        route.maximum = requested.filter(|v| Some(*v) != self.ceiling);
        route.scope(self.key)
    }

    pub(super) fn describe_level(
        &self,
        reader: &ChoiceProjection<'_>,
        ctx: &mut ProgressionPathContextView,
    ) -> AppServiceResult<()> {
        if exact(self.key) {
            for n in 1..=20 {
                ctx.levels.push(ProgressionInputOptionView {
                    key: Exact::At(n).key(),
                    title: format!("At level {n}"),
                });
            }
            if self.ceiling.is_none() && self.valid_exact(Exact::Unlisted) {
                ctx.levels.push(ProgressionInputOptionView {
                    key: Exact::Unlisted.key(),
                    title: "Unlisted".into(),
                });
            }
            if supported(self.key) {
                ctx.levels
                    .extend((1..=20).map(|n| ProgressionInputOptionView {
                        key: n.to_string(),
                        title: format!("Up to level {n}"),
                    }));
            }
            ctx.level = self
                .exact
                .map(Exact::key)
                .or_else(|| self.maximum.map(|n| n.to_string()));
            ctx.offer_maximum = self.ceiling;
        }
        let mut anchor = visit_link(
            reader,
            self.key,
            &self.route,
            self.active,
            ProgressionLinkRole::Pool,
            self.domain(),
            vec![],
        )?;
        if self.group.is_some() {
            anchor.step = self.step()?;
            anchor.offer_maximum = self.ceiling;
        }
        ctx.anchor = Some(anchor);
        Ok(())
    }
}

pub(super) fn label_slot(link: &mut ProgressionLinkView, offer: &PoolOffer) {
    use atlas_domain::AccessSelection;
    if let PoolSource::Selector { mechanism, .. } = &offer.source
        && let AccessMechanism::Selectable {
            selection:
                AccessSelection::DailyFighterFeat {
                    pick,
                    maximum_level,
                    ..
                },
            ..
        } = **mechanism
    {
        let title = match pick {
            1 => "First daily feat",
            2 => "Second daily feat",
            _ => "Daily feat",
        };
        if let Some(step) = link.step.as_mut() {
            step.pool_title = Some(link.title.clone());
        }
        link.qualifications = vec![
            std::mem::replace(&mut link.title, title.into()),
            format!("Up to level {maximum_level}"),
        ];
    }
}
