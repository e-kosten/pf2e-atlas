//! A browsing limit affects pages, never the source of a feat offer.
use super::*;
use atlas_record::progression::{access::AccessMechanism, decisions::Terms};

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

impl Visit<'_> {
    pub(super) fn has_other_restrictions(&self) -> bool {
        if self.route == Route::default() {
            return false;
        }
        if self.ceiling.is_none() {
            return true;
        }
        // These local choices have an extra condition (e.g. no tandem feats)
        // in addition to the level. Keep an explicit way out of the offer.
        matches!(self.active.map(|o| &o.source), Some(PoolSource::Decision(d))
             if matches!(d.mode, Terms::Fury | Terms::InstinctAbility | Terms::Monk | Terms::Kinetic | Terms::Synergy))
    }

    pub(super) fn filter(&mut self, requested: Option<u8>) -> AppServiceResult<()> {
        if !supported(self.key) {
            return if requested.is_none() {
                Ok(())
            } else {
                Err(invalid())
            };
        }
        self.ceiling = self.active.and_then(maximum);
        if let Some(level) = requested {
            if !(1..=20).contains(&level) || self.ceiling.is_some_and(|cap| level >= cap) {
                return Err(invalid());
            }
            self.filtered = Some(
                self.domain()
                    .iter()
                    .filter(|k| self.collection.level(k).is_some_and(|l| l <= level))
                    .cloned()
                    .collect(),
            );
        }
        self.maximum = requested.or(self.ceiling);
        Ok(())
    }

    pub(super) fn edit_maximum(
        &self,
        edit: &ProgressionInputEdit,
    ) -> AppServiceResult<Option<String>> {
        if !supported(self.key) || edit.input != "maximum-level" {
            return Err(invalid());
        }
        let requested = match (edit.operation, &edit.value) {
            (ProgressionInputOperation::Clear, None) => None,
            (ProgressionInputOperation::Set, Some(value)) => {
                let level = value.parse::<u8>().map_err(|_| invalid())?;
                if !(1..=20).contains(&level) || level.to_string() != *value {
                    return Err(invalid());
                }
                Some(level)
            }
            _ => return Err(invalid()),
        };
        let mut route = if self
            .ceiling
            .is_some_and(|cap| requested.is_none_or(|l| l > cap))
        {
            Route::default()
        } else {
            self.route.clone()
        };
        route.maximum = requested.filter(|v| Some(*v) != self.ceiling);
        route.scope(self.key)
    }

    pub(super) fn describe_level(
        &self,
        reader: &ChoiceProjection<'_>,
        ctx: &mut ProgressionPathContextView,
    ) -> AppServiceResult<()> {
        if !supported(self.key) {
            return Ok(());
        }
        ctx.maximum_levels = (1..=20).collect();
        ctx.maximum_level = self.maximum;
        ctx.offer_maximum = self.ceiling;
        let mut anchor = visit_link(
            reader,
            self.key,
            &self.route,
            self.active,
            ProgressionLinkRole::Pool,
            self.domain(),
            vec![],
        )?;
        if let Some(offer) = self.active.filter(|o| o.separate_slot) {
            label_slot(&mut anchor, offer);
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
        link.section = Some("feat_slots".into());
        link.qualifications = vec![
            std::mem::replace(&mut link.title, title.into()),
            format!("Up to level {maximum_level}"),
        ];
    }
}
