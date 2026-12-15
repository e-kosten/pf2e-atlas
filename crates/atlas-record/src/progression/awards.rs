//! Bind only selections whose producing and consuming choices can be identified.
use super::{CheckedDeclaredGrant, STANDARD_SKILLS};
use crate::source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView, class_choices};
use atlas_domain::GrantChoice;
use atlas_foundry_model::{
    RuleSource,
    generated::{
        ChoiceSetRule, SourceFromSchemaChoiceSetSchemaChoices as Choices, StringOrNumber,
        StringOrNumberOrObject,
    },
};

fn literal(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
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

fn choice<'a>(
    rules: &'a [RuleSource],
    item: ItemSourceView<'_>,
    flag: &str,
) -> Option<(usize, &'a ChoiceSetRule)> {
    let mut matches = rules.iter().enumerate().filter_map(|(i, rule)| match rule {
        RuleSource::ChoiceSet(c)
            if match c.flag.as_value() {
                Some(f) if !f.is_empty() => f == flag,
                _ => default_flag(item, c).as_deref() == Some(flag),
            } =>
        {
            Some((i, c))
        }
        _ => None,
    });
    let (i, c) = matches.next()?;
    (matches.next().is_none()
        && class_choices::pending_choice(c)
        && c.spinoff.as_value().is_none_or(String::is_empty))
    .then_some((i, c))
}

fn producer(
    item: ItemSourceView<'_>,
    index: usize,
    expression: &str,
) -> Option<(usize, Vec<String>)> {
    let path = expression.strip_prefix("{item|flags.")?.strip_suffix('}')?;
    let flag = path
        .strip_prefix("system.rulesSelections.")
        .or_else(|| path.strip_prefix("pf2e.rulesSelections."))?;
    if !literal(flag) {
        return None;
    }
    let rules = class_choices::rules(item)?;
    let (producer, c) = choice(&rules, item, flag)?;
    if producer >= index {
        return None;
    }
    let entries = match c.choices.as_value()? {
        Choices::Array(entries) if !entries.is_empty() => entries,
        Choices::ChoiceSetConfig(config)
            if config.config.as_value().is_some_and(|c| c == "skills") =>
        {
            return Some((
                producer,
                STANDARD_SKILLS
                    .iter()
                    .map(|v| v.to_ascii_lowercase())
                    .collect(),
            ));
        }
        _ => return None,
    };
    let mut values = Vec::new();
    for entry in entries {
        let StringOrNumberOrObject::String(v) = entry.value.as_value()? else {
            return None;
        };
        if !literal(v) || values.contains(v) {
            return None;
        }
        values.push(v.clone());
    }
    Some((producer, values))
}

pub(super) fn selections(
    item: ItemSourceView<'_>,
    index: usize,
    entries: &[(String, StringOrNumber)],
) -> Vec<GrantChoice> {
    entries
        .iter()
        .map(|(key, value)| {
            let flag = key.clone();
            if let StringOrNumber::String(value) = value {
                if literal(value) {
                    return GrantChoice::Literal {
                        flag,
                        value: value.clone(),
                    };
                }
                if let Some((producer, values)) = producer(item, index, value) {
                    return GrantChoice::FromChoice {
                        flag,
                        producer,
                        values,
                    };
                }
            }
            GrantChoice::Unresolved { flag }
        })
        .collect()
}

fn accepts(choices: &Choices, value: &str) -> bool {
    match choices {
        Choices::Array(options) => {
            let mut matching = options.iter().filter(|option| {
                matches!(option.value.as_value(), Some(StringOrNumberOrObject::String(key)) if key == value)
            });
            matching.next().is_some() && matching.next().is_none()
        }
        Choices::ChoiceSetConfig(config)
            if config.config.as_value().is_some_and(|c| c == "skills") =>
        {
            STANDARD_SKILLS
                .iter()
                .any(|skill| skill.eq_ignore_ascii_case(value))
        }
        _ => false,
    }
}

/// Only a binding to the same verified producer proves that every branch
/// grants a skill. No individual skill follows from this fact.
pub(super) fn grants_selected_skill(
    item: ItemSourceView<'_>,
    index: usize,
    binding: &str,
    choices: &[GrantChoice],
) -> bool {
    !choices.is_empty() && producer(item,index,binding).is_some_and(|(source,options)|{
       options.iter().all(|value|super::subjects::named_skill(value).is_some()) &&
       choices.iter().any(|selection|matches!(selection,GrantChoice::FromChoice{producer,values,..} if *producer==source && *values==options))
    })
}

impl CheckedDeclaredGrant {
    pub fn bind_choices(&mut self, target: Option<&SourceBackedRecord>) {
        if self.choices.is_empty() {
            return;
        }
        let target = target.and_then(|src| match SourceNodeView::from(src.source()) {
            SourceNodeView::Item(item) => Some((item, class_choices::rules(item)?)),
            _ => None,
        });
        for selection in &mut self.choices {
            let (flag, values) = match selection {
                GrantChoice::Literal { flag, value } => (flag, std::slice::from_ref(value)),
                GrantChoice::FromChoice { flag, values, .. } => (flag, values.as_slice()),
                GrantChoice::Unresolved { .. } => continue,
            };
            if !target
                .as_ref()
                .and_then(|(item, rules)| choice(rules, *item, flag))
                .and_then(|(_, c)| c.choices.as_value())
                .is_some_and(|options| values.iter().all(|v| accepts(options, v)))
            {
                *selection = GrantChoice::Unresolved { flag: flag.clone() };
            }
        }
    }

    /// Called only for the sole complementary item and rule at a resolved endpoint.
    /// A scheduled or altered item, conditional activation or ambiguous selection
    /// cannot establish that both declarations concern the same award.
    pub fn corroborates(&self, provider: &SourceBackedRecord, field: &str) -> bool {
        if !self.plain_award
            || self.allow_duplicate != Some(false)
            || self.rechecks() != Some(false)
            || self.condition.is_some()
            || self.choices.is_empty()
            || !self
                .choices
                .iter()
                .all(|s| matches!(s, GrantChoice::Literal { .. }))
        {
            return false;
        }
        let SourceNodeView::Item(item) = SourceNodeView::from(provider.source()) else {
            return false;
        };

        let matches = |k: &str, level: Option<u64>| {
            field
                == format!(
                    "/system/items/{}/uuid",
                    k.replace('~', "~0").replace('/', "~1")
                )
                && level == Some(1)
        };
        match item {
            ItemSourceView::BackgroundSource(src) => src
                .system
                .as_value()
                .and_then(|s| s.items.as_value())
                .is_some_and(|m| {
                    m.entries
                        .iter()
                        .any(|(k, e)| matches(k, e.level.as_value().and_then(|n| n.as_u64())))
                }),
            ItemSourceView::AncestrySource(src) => src
                .system
                .as_value()
                .and_then(|s| s.items.as_value())
                .is_some_and(|m| {
                    m.entries
                        .iter()
                        .any(|(k, e)| matches(k, e.level.as_value().and_then(|n| n.as_u64())))
                }),
            _ => false,
        }
    }
}
