//! Identify the original source inputs independently of their ordinals.
use super::*;

impl Award {
    // A moved rule may only be rebound after checking the entire cited
    // input and establishing an unambiguous path or producer.
    pub(super) fn relocate(&self, context: &Context<'_>) -> Option<Self> {
        let mut award = self.clone();
        for (id, p) in award.claim.iter_mut().zip(&self.paths) {
            if path(context, *id) == Some(p.as_str()) {
                continue;
            }
            let mut matches =
                (0..context.rules.len()).filter(|&i| path(context, i) == Some(p.as_str()));
            *id = matches.next()?;
            if matches.next().is_some() {
                return None;
            }
        }
        let prompt = |id| {
            let flag = &self.prompts.iter().find(|p| p.rule == id)?.flag;
            context.rules.iter().position(
                |r| matches!(r,Some(RuleSource::ChoiceSet(c)) if c.flag.as_value()==Some(flag)),
            )
        };
        if let Some(field) = self.key.strip_prefix("/system/rules/") {
            let index = field.strip_suffix(":training")?.parse().ok()?;
            award.key = format!("/system/rules/{}:training", prompt(index)?);
        }
        for lesson in award
            .grant
            .iter_mut()
            .chain(award.fallback.iter_mut().flat_map(|f| &mut f.grant))
        {
            if let Some(ref mut id) = lesson.rule {
                *id = *award.claim.get(self.claim.iter().position(|i| i == id)?)?;
            }
            if let Some(ref mut i) = lesson.prompt {
                *i = prompt(*i)?;
            }
            if let Some(ref mut i) = lesson.different {
                *i = prompt(*i)?;
            }
        }
        Some(award)
    }
}
pub(super) fn path<'a>(context: &'a Context<'_>, index: usize) -> Option<&'a str> {
    let RuleSource::ActiveEffectLike(effect) = context.rules.get(index)?.as_ref()? else {
        return None;
    };
    effect.path.as_value().map(String::as_str)
}
// Verify the passive context and the rules that actually feed the decision.
// Independent effects and linked Lore have their own evidence. Include every
// occurrence of a claimed path or flag so that duplicates invalidate a grant.
impl Training {
    pub(super) fn reserved(&self, path: &str) -> bool {
        self.award.iter().any(|a| {
            a.paths.iter().any(|name| name == path)
                || a.prompts.iter().any(|p| p.referenced_by(path))
        })
    }
    #[cfg(test)]
    pub(in crate::progression::outcomes) fn check_source(
        &self,
        record: &SourceBackedRecord,
    ) -> Vec<String> {
        let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
            panic!("expected an item")
        };
        let rules = evidence_rules(record, item);
        let context = Context {
            record,
            item,
            rules: &rules,
        };
        assert_eq!(
            self.digest(&context).as_ref(),
            Some(&self.digest),
            "review training evidence for {}",
            record.key()
        );
        self.award
            .iter()
            .map(|a| a.relocate(&context).unwrap().grant_key())
            .collect()
    }

    pub(super) fn digest(&self, context: &Context<'_>) -> Option<String> {
        use sha2::{Digest, Sha256};
        let prompts = || self.award.iter().flat_map(|a| &a.prompts);
        // No structured slot can independently anchor a purely written grant.
        // Include competing ranks, but leave unrelated training independent.
        let written = self.award.iter().any(Award::written_choice);
        let overlaps = |path: &str| {
            self.award.iter().all(|a| a.claim.is_empty())
                && path.strip_prefix("system.skills.").is_some_and(|slot| {
                    let name = slot.split('.').next().unwrap_or_default();
                    name.starts_with('{')
                        || self
                            .award
                            .iter()
                            .flat_map(|a| &a.grant)
                            .flat_map(|lesson| &lesson.subjects)
                            .any(|s| s.eq_ignore_ascii_case(name))
                })
        };
        let mut input = Vec::new();
        for (i, raw) in context
            .item
            .rules()
            .value()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let include = match context.rules.get(i)?.as_ref() {
                Some(rule @ RuleSource::GrantItem(_)) => self.award.iter().any(|a| {
                    a.original_uuid
                        .as_deref()
                        .is_some_and(|uuid| substitutions::claimed_rule(rule, uuid))
                }),
                Some(RuleSource::ChoiceSet(c)) => c
                    .flag
                    .as_value()
                    .is_some_and(|flag| prompts().any(|p| p.flag == *flag)),
                Some(RuleSource::ActiveEffectLike(e)) => e
                    .path
                    .as_value()
                    .is_some_and(|path| self.reserved(path) || overlaps(path)),
                _ => false,
            };
            if include || written {
                input.push(raw);
            }
        }
        let bytes = match context.item {
            ItemSourceView::FeatSource(feat) => {
                let s = feat.system.as_value()?;
                serde_json::to_vec(&(
                    &s.description,
                    &s.action_type,
                    &s.actions,
                    &s.frequency,
                    &s.level,
                    &s.subfeatures,
                    input,
                ))
            }
            ItemSourceView::BackgroundSource(b) => {
                let s = b.system.as_value()?;
                serde_json::to_vec(&(&s.description, &s.trained_skills, input))
            }
            ItemSourceView::HeritageSource(h) => {
                serde_json::to_vec(&(&h.system.as_value()?.description, input))
            }
            _ => return None,
        }
        .ok()?;
        Some(format!("{:x}", Sha256::digest(bytes)))
    }

    pub(super) fn verified(&self, context: &Context<'_>) -> bool {
        let Some(text) = context.description() else {
            return false;
        };
        self.digest(context).as_ref() == Some(&self.digest)
            && self.award.iter().all(|a| {
                text.matches(&a.clause).count() == 1
                    && a.grant
                        .iter()
                        .chain(a.fallback.iter().flat_map(|f| &f.grant))
                        .all(|term| {
                            term.clause
                                .as_ref()
                                .is_none_or(|c| text.matches(c).count() == 1)
                        })
            })
    }
}
