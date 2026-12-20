//! Keep the selected inputs and their current source coordinates together.
use super::*;
use reviewed::evidence::{Claim, prompt_flag};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Inputs<'a> {
    pub(super) paths: BTreeMap<&'a str, Vec<String>>,
    pub(super) prompts: BTreeMap<&'a str, Option<usize>>,
}

impl Inputs<'_> {
    pub(super) fn prompt(&self, flag: &str) -> Option<usize> {
        self.prompts.get(flag).copied().flatten()
    }

    // An occurrence is local to a repeated path in the *verified* sequence.
    // Every occurrence participates in the digest, including unclaimed guards.
    pub(super) fn fields(&self, award: &Award) -> Option<Vec<&str>> {
        for flag in &award.prompts {
            self.prompt(flag)?;
        }
        award
            .claim
            .iter()
            .map(|c| {
                let paths = self.paths.get(c.path())?;
                match c {
                    Claim::Unique(_) if paths.len() == 1 => Some(paths[0].as_str()),
                    Claim::Repeated { occurrence, .. } if paths.len() > 1 => {
                        paths.get(*occurrence).map(String::as_str)
                    }
                    _ => None,
                }
            })
            .collect()
    }
}

// Verify the passive context and the rules that actually feed the decision.
// Independent effects and linked Lore have their own evidence. Include every
// occurrence of a claimed path or flag so that duplicates invalidate a grant.
impl Training {
    pub(super) fn reserved(&self, path: &str) -> bool {
        self.award.iter().any(|a| {
            a.claim.iter().any(|c| c.path() == path)
                || prompt_flag(path).is_some_and(|flag| a.prompts.iter().any(|p| p == flag))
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
        let mut inputs = Inputs::default();
        assert_eq!(
            self.digest(&context, &mut inputs).as_ref(),
            Some(&self.digest),
            "review training evidence for {}",
            record.key()
        );
        self.award
            .iter()
            .map(|a| {
                inputs.fields(a).unwrap();
                a.grant_key(&inputs).unwrap()
            })
            .collect()
    }

    pub(super) fn digest<'a>(
        &self,
        context: &'a Context<'_>,
        inputs: &mut Inputs<'a>,
    ) -> Option<String> {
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
                Some(RuleSource::ChoiceSet(c)) => c.flag.as_value().is_some_and(|flag| {
                    inputs
                        .prompts
                        .entry(flag)
                        .and_modify(|slot| *slot = None)
                        .or_insert(Some(i));
                    prompts().any(|p| p == flag)
                }),
                Some(RuleSource::ActiveEffectLike(e)) => e.path.as_value().is_some_and(|path| {
                    inputs
                        .paths
                        .entry(path)
                        .or_default()
                        .push(format!("/system/rules/{i}"));
                    self.reserved(path) || overlaps(path)
                }),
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

    pub(super) fn verified<'a>(&self, context: &'a Context<'_>, inputs: &mut Inputs<'a>) -> bool {
        self.digest(context, inputs).as_ref() == Some(&self.digest)
            && context.description().is_some_and(|text| {
                self.award.iter().all(|a| {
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
            })
    }
}
