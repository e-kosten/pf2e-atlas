//! Keep what the grant specifies separate from the evidence for applying it.
use super::{CheckedDeclaredGrant, STANDARD_SKILLS};
use crate::source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView, class_choices};
use atlas_domain::{GrantChoice, GrantExpression};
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

pub(super) fn unique_producer<'a>(
    rules: impl Iterator<Item = (usize, &'a RuleSource)>,
    item: ItemSourceView<'_>,
    flag: &str,
) -> Option<(usize, &'a ChoiceSetRule)> {
    let mut matches = rules.filter_map(|(i, rule)| match rule {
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
        && class_choices::pending_item_selection(c)
        && c.spinoff.as_value().is_none_or(String::is_empty))
    .then_some((i, c))
}

fn unique_choice<'a>(
    rules: &'a [RuleSource],
    item: ItemSourceView<'_>,
    flag: &str,
) -> Option<(usize, &'a ChoiceSetRule)> {
    let (i, c) = unique_producer(rules.iter().enumerate(), item, flag)?;
    class_choices::pending_on_branch(c).then_some((i, c))
}

pub(super) fn binding_flag(expression: &str) -> Option<&str> {
    let path = expression.strip_prefix("{item|flags.")?.strip_suffix('}')?;
    let flag = path
        .strip_prefix("system.rulesSelections.")
        .or_else(|| path.strip_prefix("pf2e.rulesSelections."))?;
    if !literal(flag) {
        return None;
    }
    Some(flag)
}

pub(super) fn producer(
    item: ItemSourceView<'_>,
    index: usize,
    expression: &str,
) -> Option<(usize, Vec<String>)> {
    let rules = class_choices::rules(item)?;
    let (producer, c) = unique_choice(&rules, item, binding_flag(expression)?)?;
    if producer >= index || !class_choices::pending_choice(c) {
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

/// The declared output survives a failed receiver check. Only verified
/// bindings support conclusions about what the receiving rule will consume.
#[derive(Debug, PartialEq, Eq)]
pub struct GrantSelection {
    pub output: GrantChoice,
    receiver_matches: bool,
    written: Option<bool>,
}

impl GrantSelection {
    pub(super) fn read_qualifier(&mut self, source: &SourceBackedRecord, uuid: &str, field: &str) {
        use super::access::qualification::{WrittenSelection, written_selection};
        let GrantChoice::Literal { flag, value } = &self.output else {
            return;
        };
        let Some(written) = written_selection(source, uuid, field) else {
            return;
        };
        self.written = Some(match written {
            WrittenSelection::Literal(expected) => {
                expected.eq_ignore_ascii_case(&value.replace(['-', '_'], " "))
            }
            WrittenSelection::ChosenLore if value == "lore" => {
                self.output = GrantChoice::ChosenLore { flag: flag.clone() };
                true
            }
            WrittenSelection::ChosenLore => false,
        });
    }

    pub fn has_caption(&self) -> bool {
        self.written.unwrap_or(
            self.receiver_matches || matches!(self.output, GrantChoice::KineticElement { .. }),
        )
    }
    fn verified(&self) -> bool {
        self.receiver_matches && self.written != Some(false)
    }
}

fn kinetic_element(
    item: ItemSourceView<'_>,
    index: usize,
    expression: &str,
    condition: Option<&GrantExpression>,
) -> Option<usize> {
    let rules = class_choices::rules(item)?;
    let (producer, c) = unique_choice(&rules, item, binding_flag(expression)?)?;
    let RuleSource::GrantItem(grant) = rules.get(index)? else {
        return None;
    };
    (producer < index
        && matches!(c.choices.as_value(),Some(Choices::String(path)) if path=="flags.system.kineticist.elements")
        && matches!(condition,Some(GrantExpression::Choice{producer:parent,value,parent:None,..}) if *parent < producer && value=="expand")
        && c.predicate.as_value().is_some_and(|p| !p.is_empty() && Some(p)==grant.predicate.as_value()))
        .then_some(producer)
}

pub(super) fn selections(
    item: ItemSourceView<'_>,
    index: usize,
    entries: &[(String, StringOrNumber)],
    condition: Option<&GrantExpression>,
) -> Vec<GrantSelection> {
    entries
        .iter()
        .map(|(key, value)| {
            let flag = key.clone();
            let output = match value {
                StringOrNumber::String(value) if literal(value) => GrantChoice::Literal {
                    flag,
                    value: value.clone(),
                },
                StringOrNumber::String(value) => {
                    if let Some((producer, values)) = producer(item, index, value) {
                        GrantChoice::FromChoice {
                            flag,
                            producer,
                            values,
                        }
                    } else if let Some(producer) = kinetic_element(item, index, value, condition) {
                        GrantChoice::KineticElement { flag, producer }
                    } else {
                        GrantChoice::Unresolved { flag }
                    }
                }
                _ => GrantChoice::Unresolved { flag },
            };
            GrantSelection {
                output,
                receiver_matches: false,
                written: None,
            }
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

impl CheckedDeclaredGrant {
    /// The receiver can confirm a binding. It cannot change the declared output.
    pub fn check_receiver(&mut self, target: &SourceBackedRecord) {
        let SourceNodeView::Item(item) = SourceNodeView::from(target.source()) else {
            return;
        };
        let rules = class_choices::rules(item);
        for selection in &mut self.choices {
            let (flag, values) = match &selection.output {
                GrantChoice::Literal { flag, value } => (flag, std::slice::from_ref(value)),
                GrantChoice::FromChoice { flag, values, .. } => (flag, values.as_slice()),
                _ => continue,
            };
            selection.receiver_matches = rules
                .as_deref()
                .and_then(|rules| unique_choice(rules, item, flag))
                .filter(|(_, c)| class_choices::pending_choice(c))
                .and_then(|(_, c)| c.choices.as_value())
                .is_some_and(|options| values.iter().all(|v| accepts(options, v)));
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
                .all(|s| s.verified() && matches!(s.output, GrantChoice::Literal { .. }))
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
