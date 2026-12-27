//! Evidence shared by all consumers of one item during a preparation pass.
use crate::source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView, class_choices};
use atlas_foundry_model::{
    RuleSource, SourceValue,
    generated::SourceFromSchemaChoiceSetSchemaChoices as Choices,
    generated::{ChoiceSetRule, RuleElementSource},
};
use std::collections::BTreeMap;

/// A rejected specific rule stays in its authored position. It cannot erase
/// unrelated evidence, shift a reference or supply a new prompt binding.
pub struct RuleInputs<'a> {
    pub(super) record: &'a SourceBackedRecord,
    pub(super) slots: Vec<Option<RuleSource>>,
    prompts: BTreeMap<String, Option<usize>>,
    literals: std::cell::OnceCell<BTreeMap<usize, Vec<Option<atlas_domain::Literal>>>>,
    declaration_text:
        std::cell::OnceCell<Option<(crate::source_content::SourceContentLocator, scraper::Html)>>,
}

impl<'a> RuleInputs<'a> {
    pub fn read(record: &'a SourceBackedRecord) -> Self {
        let mut inputs = Self {
            record,
            slots: Vec::new(),
            prompts: BTreeMap::new(),
            literals: Default::default(),
            declaration_text: Default::default(),
        };
        let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
            return inputs;
        };
        let mut unresolved = false;
        for (i, raw) in item.rules().value().unwrap_or_default().iter().enumerate() {
            let rule = class_choices::decode(i, raw);
            if let Some(RuleSource::ChoiceSet(choice)) = &rule {
                if let Some(flag) = choice
                    .flag
                    .as_value()
                    .filter(|f| !f.is_empty())
                    .cloned()
                    .or_else(|| default_flag(item, choice))
                {
                    inputs
                        .prompts
                        .entry(flag)
                        .and_modify(|p| *p = None)
                        .or_insert(Some(i));
                }
            } else if raw.key.as_value().is_some_and(|k| k == "ChoiceSet") {
                // A malformed writer can contest a flag, never authorize it.
                let mut known = false;
                for (name, value) in raw.additional_fields.fields() {
                    if name == "flag"
                        && let SourceValue::String(flag) = value
                        && !flag.is_empty()
                    {
                        known = true;
                        inputs.prompts.insert(flag.clone(), None);
                    }
                }
                unresolved |= !known;
            }
            inputs.slots.push(rule);
        }
        if unresolved {
            inputs.prompts.clear();
        }
        inputs
    }

    pub(super) fn declaration_text(
        &self,
    ) -> Option<&(crate::source_content::SourceContentLocator, scraper::Html)> {
        self.declaration_text
            .get_or_init(|| {
                let locator = super::access::description_locator(self.record);
                let text = self.record.authored_content_at(&locator).value()?;
                Some((locator, scraper::Html::parse_fragment(text)))
            })
            .as_ref()
    }

    pub fn record(&self) -> &'a SourceBackedRecord {
        self.record
    }

    /// The raw selector on rejected evidence can veto an overlapping
    /// claim, but never supply positive evidence for a new grant.
    fn rejected(&self, key: &str) -> impl Iterator<Item = &'a RuleElementSource> {
        let raw = match SourceNodeView::from(self.record.source()) {
            SourceNodeView::Item(item) => item.rules().value().unwrap_or_default(),
            _ => &[],
        };
        raw.iter().zip(&self.slots).filter_map(move |(raw, rule)| {
            (rule.is_none() && raw.key.as_value().is_some_and(|k| k == key)).then_some(raw)
        })
    }

    pub(super) fn rejected_values(
        &self,
        key: &'static str,
        field: &'static str,
    ) -> impl Iterator<Item = &str> {
        self.rejected(key).flat_map(move |raw| {
            raw.additional_fields
                .fields()
                .iter()
                .filter_map(move |(name, value)| match value {
                    SourceValue::String(value) if name == field => Some(value.as_str()),
                    _ => None,
                })
        })
    }

    /// A writer of an enclosing object or a nested field can change the same value.
    /// Rejected rules can contest that value but cannot supply it.
    pub(super) fn conflicting_write(&self, index: usize, path: &str) -> bool {
        let child_of = |field: &str, parent: &str| {
            field
                .strip_prefix(parent)
                .is_some_and(|tail| tail.starts_with('.'))
        };
        self.indexed()
            .filter_map(|(i, rule)| match rule {
                RuleSource::ActiveEffectLike(effect) if i != index => {
                    effect.path.as_value().map(String::as_str)
                }
                _ => None,
            })
            .chain(self.rejected_values("ActiveEffectLike", "path"))
            .any(|other| other == path || child_of(other, path) || child_of(path, other))
    }

    pub(super) fn indexed(&self) -> impl Iterator<Item = (usize, &RuleSource)> + Clone {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, r)| Some((i, r.as_ref()?)))
    }

    pub(super) fn prompt(&self, flag: &str) -> Option<(usize, &ChoiceSetRule)> {
        let i = (*self.prompts.get(flag)?)?;
        let RuleSource::ChoiceSet(choice) = self.slots.get(i)?.as_ref()? else {
            return None;
        };
        (class_choices::pending_selection(choice)
            && choice.spinoff.as_value().is_none_or(String::is_empty))
        .then_some((i, choice))
    }

    pub(super) fn pending(&self, flag: &str) -> Option<(usize, &ChoiceSetRule)> {
        let (i, choice) = self.prompt(flag)?;
        class_choices::pending_choice(choice).then_some((i, choice))
    }

    pub(super) fn granted_choice(&self, flag: &str) -> Option<(usize, &ChoiceSetRule)> {
        let (producer, prompt) = self.pending(flag)?;
        if self
            .rejected_values("GrantItem", "uuid")
            .any(|uuid| super::awards::binding_flag(uuid) == Some(flag))
        {
            return None;
        }
        class_choices::selected_grant(self.slots[producer + 1..].iter().flatten(), flag)
            .then_some((producer, prompt))
    }

    pub(super) fn class_option(&self) -> Option<(usize, &str)> {
        let (index, flag, tag) = class_choices::class_option_selector(self.indexed())?;
        (self.granted_choice(flag)?.0 == index).then_some((index, tag))
    }

    pub(super) fn flags(&self) -> impl Iterator<Item = &String> {
        self.prompts.keys()
    }
}

/// Foundry derives an omitted flag from the rule slug or the containing item.
/// Restrict defaults to plain slugs whose camel-case conversion is unambiguous.
fn default_flag(item: ItemSourceView<'_>, rule: &ChoiceSetRule) -> Option<String> {
    let ItemSourceView::FeatSource(feat) = item else {
        return None;
    };
    let slug = rule
        .slug
        .as_value()
        .or_else(|| feat.system.as_value()?.slug.as_value());
    let name;
    let slug = if let Some(value) = slug {
        value.as_str()
    } else {
        let raw = SourceNodeView::Item(item).name().value()?;
        if !raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b' ' || b == b'-')
        {
            return None;
        }
        name = crate::source_record::foundry_slug(raw);
        name.as_str()
    };
    if !slug
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b == b'-' || b.is_ascii_digit())
    {
        return None;
    }
    let mut parts = slug.split('-');
    let mut result = parts.next()?.to_owned();
    for part in parts {
        let mut chars = part.chars();
        result.push(chars.next()?.to_ascii_uppercase());
        result.push_str(chars.as_str());
    }
    Some(result)
}

impl RuleInputs<'_> {
    /// Admit each option once. Retain holes so producer and option numbers
    /// always refer to the source, even where one entry cannot be verified.
    pub(super) fn literal_options(
        &self,
        producer: usize,
    ) -> Option<&[Option<atlas_domain::Literal>]> {
        self.literals
            .get_or_init(|| {
                self.indexed()
                    .filter_map(|(i, rule)| {
                        let RuleSource::ChoiceSet(c) = rule else {
                            return None;
                        };
                        if !class_choices::pending_selection(c)
                            || !c.additional_fields.fields().is_empty()
                            || !c.spinoff.as_value().is_none_or(String::is_empty)
                        {
                            return None;
                        }
                        let options = match c.choices.as_value()? {
                            Choices::Array(entries) => {
                                entries.iter().map(|e| self.checked_literal(e)).collect()
                            }
                            Choices::ChoiceSetConfig(config)
                                if config.config.as_value().is_some_and(|v| v == "skills")
                                    && matches!(
                                        config.predicate,
                                        atlas_foundry_model::SourcePresence::Missing
                                    )
                                    && config.additional_fields.fields().is_empty() =>
                            {
                                super::STANDARD_SKILLS
                                    .iter()
                                    .map(|s| {
                                        Some(atlas_domain::Literal {
                                            value: s.to_ascii_lowercase(),
                                            eligibility: None,
                                        })
                                    })
                                    .collect()
                            }
                            _ => return None,
                        };
                        Some((i, options))
                    })
                    .collect()
            })
            .get(&producer)
            .map(Vec::as_slice)
    }
}
