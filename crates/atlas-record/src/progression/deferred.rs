//! Cross-record choices consumed by a later GrantItem. Keep each possible
//! producer separate and never select a default when no character is present.
use super::awards::Award;
use super::{access::feat_facts, awards};
use crate::{
    source_content::ContentReferenceTarget,
    source_record::{
        ItemSourceView, SourceNodeView, SourceReferenceIndex, class_choices, foundry_slug,
    },
};
use atlas_domain::{DeferredGrantScope as Scope, Receipt, ReceiptLane, RecordKey};
use atlas_foundry_model::{
    RuleSource, SourceObject, SourcePresence, SourceValue,
    generated::{
        ActiveEffectLikeRule, FeatSystemSourceCategory, JSONValue, PredicateStatement as Statement,
        SourceFromSchemaAELikeSchemaMode as Mode, SourceFromSchemaAELikeSchemaPhase as Phase,
        SourceFromSchemaChoiceSetSchemaChoices as Choices,
        SourceFromSchemaGrantItemSchema as Grant,
    },
};
use std::collections::{BTreeMap, BTreeSet};

const ADEPT: &str = "flags.system.thaumaturge.adeptChoices";
const PARAGON: &str = "flags.system.thaumaturge.paragonChoices";
const INITIATE: &str = "flags.system.thaumaturge.initiateBenefit";

#[derive(Default)]
pub struct DeferredGrantPreparation {
    resolver: SourceReferenceIndex,
    features: BTreeSet<RecordKey>,
    consumers: Vec<Consumer>,
    producers: BTreeMap<String, Vec<Producer>>,
    duplicates: BTreeSet<RecordKey>,
    seen: BTreeSet<RecordKey>,
}

struct Consumer {
    key: RecordKey,
    field: String,
    level: u8,
    option: String,
    selector: Option<usize>,
    target: Option<String>,
}

struct Producer {
    key: RecordKey,
    field: String,
    level: u8,
    scope: Scope,
    target: Option<String>,
    excludes: Option<String>,
}

impl DeferredGrantPreparation {
    pub fn observe(&mut self, rules: &super::RuleInputs<'_>) {
        let record = rules.record;
        let key = record.key();
        match key.pack().as_str() {
            "classfeatures" => self.resolver.insert_source(key, record.source()),
            "actionspf2e" => {
                self.resolver.insert_source(key, record.source());
                return;
            }
            "feats-srd"
                if matches!(
                    key.id().as_str(),
                    "6dJokwhIMvjAHL52"
                        | "JxSxCTJOOayIdO4B"
                        | "mrM07U3MyElcLEx4"
                        | "yRRM1dsY6jakEMaC"
                ) => {}
            _ => return,
        }
        if !self.seen.insert(key.clone()) {
            self.duplicates.insert(key.clone());
            return;
        }
        let SourceNodeView::Item(ItemSourceView::FeatSource(feat)) =
            SourceNodeView::from(record.source())
        else {
            return;
        };
        let Some(system) = feat.system.as_value() else {
            return;
        };
        let feature = key.pack().as_str() == "classfeatures";
        if feature {
            if system.category.as_value() != Some(&FeatSystemSourceCategory::Classfeature) {
                return;
            }
            self.features.insert(key.clone());
        }
        let Some((level, _, _, _)) = feat_facts(record) else {
            return;
        };
        for (i, rule) in rules.indexed() {
            if let RuleSource::GrantItem(grant) = rule
                && let Some(consumer) = consumer(key, level, i, grant, rules)
            {
                self.consumers.push(consumer);
            }
        }
        if !feature {
            return;
        }
        let tags = system
            .traits
            .as_value()
            .and_then(|t| t.other_tags.as_value())
            .map(Vec::as_slice)
            .unwrap_or_default();
        let (field, slug) = if let Some(slug) = system.slug.as_value() {
            ("/system/slug", slug.clone())
        } else if let Some(name) = feat.name.as_value() {
            ("/name", foundry_slug(name))
        } else {
            return;
        };
        if tags.iter().any(|t| t == "gunslinger-way") && slug.starts_with("way-of-the-") {
            self.producers
                .entry(format!("feature:{slug}"))
                .or_default()
                .push(Producer {
                    key: key.clone(),
                    field: field.into(),
                    level,
                    scope: Scope::GunslingerWay,
                    target: None,
                    excludes: None,
                });
        }
        for (i, rule) in rules.indexed() {
            let RuleSource::ActiveEffectLike(effect) = rule else {
                continue;
            };
            let Some(path) = effect.path.as_value() else {
                continue;
            };
            if !path.starts_with("flags.system.") {
                continue;
            }
            for Binding {
                option,
                target,
                scope,
                member,
                excludes,
            } in bindings(effect, path, tags, &slug)
            {
                if rules.conflicting_write(i, &option) {
                    continue;
                }
                self.producers.entry(option).or_default().push(Producer {
                    key: key.clone(),
                    field: format!("/system/rules/{i}/value{member}"),
                    level,
                    scope,
                    target: Some(target),
                    excludes,
                });
            }
        }
    }

    pub fn finish(
        &self,
        slots: &BTreeMap<RecordKey, Option<u8>>,
    ) -> BTreeMap<RecordKey, Vec<Award>> {
        let mut result = BTreeMap::<RecordKey, Vec<Award>>::new();
        for read in &self.consumers {
            let Some(writes) = self.producers.get(&read.option) else {
                continue;
            };
            if self.duplicates.contains(&read.key) || read.target.is_some() && writes.len() != 1 {
                continue;
            }
            // A class feature's printed level does not prove the character
            // receives it there. Feats have a standalone acquisition floor.
            let opportunity = if self.features.contains(&read.key) {
                slots.get(&read.key).copied().flatten()
            } else {
                Some(read.level)
            };
            for write in writes {
                // Unscheduled options (such as a Way) supply a minimum.
                // A conflicting schedule cannot prove the option came first.
                let Some(prior) = slots.get(&write.key).copied().unwrap_or(Some(write.level))
                else {
                    continue;
                };
                if opportunity.is_none_or(|level| {
                    prior > level || (prior == level && write.scope != Scope::Doctrine)
                }) || write.key == read.key
                    || self.duplicates.contains(&write.key)
                {
                    continue;
                }
                let Some(uuid) = read.target.as_ref().or(write.target.as_ref()) else {
                    continue;
                };
                let Some(resolved) = self.resolver.resolve_global_reference(uuid) else {
                    continue;
                };
                let ContentReferenceTarget::Record { key: target } = resolved.target else {
                    continue;
                };
                if write.scope == Scope::GunslingerWay {
                    if target.pack().as_str() != "actionspf2e"
                        || resolved.item_family.as_deref() != Some("action")
                    {
                        continue;
                    }
                } else if !self.features.contains(&target) {
                    continue;
                }
                if target == read.key || target == write.key {
                    continue;
                }
                if let Some(excluded) = &write.excludes
                    && !resolved
                        .display_name
                        .as_deref()
                        .is_some_and(|name| &foundry_slug(name) == excluded)
                {
                    continue;
                }
                let earlier = atlas_domain::EarlierChoice {
                    producer: write.key.clone(),
                    producer_field: write.field.clone(),
                    scope: write.scope,
                    option: read.option.clone(),
                    selector: read.selector,
                    excludes: write.excludes.clone(),
                };
                result.entry(read.key.clone()).or_default().push(Award {
                    prompts: vec![],
                    condition: None,
                    proof: Default::default(),
                    timing: atlas_domain::OutcomeTiming {
                        trigger: atlas_domain::OutcomeTrigger::Acquisition,
                        earliest_level: opportunity,
                    },
                    receipt: Receipt {
                        target,
                        field: read.field.clone(),
                        occurrence: None,
                        declaration: None,
                        substitution: None,
                        lane: ReceiptLane::Outcome,
                        role: earlier.role(),
                        earlier: Some(earlier),
                    },
                });
            }
        }
        for rows in result.values_mut() {
            fn key(a: &Award) -> (&str, Option<&RecordKey>, &RecordKey) {
                (
                    &a.receipt.field,
                    a.receipt.earlier.as_ref().map(|e| &e.producer),
                    &a.receipt.target,
                )
            }
            rows.sort_by(|a, b| key(a).cmp(&key(b)));
        }
        result
    }
}

fn consumer(
    key: &RecordKey,
    level: u8,
    i: usize,
    grant: &Grant,
    rules: &super::RuleInputs<'_>,
) -> Option<Consumer> {
    if !matches!(grant.spinoff, SourcePresence::Missing)
        || grant.reevaluate_on_update.as_value() == Some(&true)
    {
        return None;
    }
    let uuid = grant.uuid.as_value()?;
    let mut row = Consumer {
        key: key.clone(),
        field: format!("/system/rules/{i}/uuid"),
        level,
        option: String::new(),
        selector: None,
        target: None,
    };
    if key.pack().as_str() == "classfeatures"
        && matches!(key.id().as_str(), "3JLW5vPshsJf3nCY" | "yc9RuXXxmZ9YidH6")
    {
        let [Statement::String(token)] = grant.predicate.as_value()?.as_slice() else {
            return None;
        };
        let mut plain = grant.clone();
        plain.predicate = SourcePresence::Missing;
        if !token.starts_with("feature:way-of-the-") || !class_choices::unaltered_grant(&plain) {
            return None;
        }
        row.option = token.clone();
        row.target = Some(uuid.clone());
    } else if !class_choices::unaltered_grant(grant) {
        return None;
    } else if let Some(option) = uuid
        .strip_prefix("{actor|")
        .and_then(|p| p.strip_suffix('}'))
    {
        row.option = option.into();
    } else {
        let flag = awards::binding_flag(uuid)?;
        let (n, prompt) = rules.granted_choice(flag)?;
        let Choices::String(path) = prompt.choices.as_value()? else {
            return None;
        };
        if n >= i
            || !matches!(path.as_str(), ADEPT | PARAGON)
            || !matches!(prompt.spinoff, SourcePresence::Missing)
        {
            return None;
        }
        row.option = path.clone();
        row.selector = Some(n);
    }
    Some(row)
}

struct Binding {
    option: String,
    target: String,
    scope: Scope,
    member: String,
    excludes: Option<String>,
}

fn bindings(
    effect: &ActiveEffectLikeRule,
    path: &str,
    tags: &[String],
    slug: &str,
) -> Vec<Binding> {
    use Scope::*;
    let tagged = |tag: &str| tags.iter().any(|t| t == tag);
    if !matches!(
        effect.phase,
        SourcePresence::Missing | SourcePresence::Value(Phase::ApplyAEs)
    ) || effect.merge.as_value() == Some(&true)
        || !matches!(effect.test_domains, SourcePresence::Missing)
        || !matches!(effect.spinoff, SourcePresence::Missing)
        || !effect.additional_fields.fields().is_empty()
        || !class_choices::unconditional(
            &effect.ignored,
            &SourcePresence::Missing,
            &effect.requires_equipped,
            &effect.requires_investment,
        )
    {
        return vec![];
    }
    let guard = match &effect.predicate {
        SourcePresence::Missing => None,
        SourcePresence::Value(group) => match group.as_slice() {
            [Statement::String(token)] => Some(token.as_str()),
            [] => None,
            _ => return vec![],
        },
        _ => return vec![],
    };
    match (effect.mode.as_value(), effect.value.as_value(), guard, path) {
        (Some(Mode::Override), Some(JSONValue::Object(SourceValue::Object(values))), None, _) => {
            let (scope, keys): (Scope, &[&str]) = match path {
                "flags.system.alchemist" if tagged("alchemist-research-field") => (
                    ResearchField,
                    &["fieldDiscovery", "advancedVials", "greaterFieldDiscovery"],
                ),
                "flags.system.cleric" if tagged("cleric-doctrine") => (
                    Doctrine,
                    &[
                        "firstDoctrine",
                        "secondDoctrine",
                        "thirdDoctrine",
                        "fourthDoctrine",
                        "fifthDoctrine",
                        "finalDoctrine",
                    ],
                ),
                _ => return vec![],
            };
            keys.iter()
                .filter_map(|name| {
                    let SourceValue::String(uuid) = single(values, name)? else {
                        return None;
                    };
                    Some(Binding {
                        option: format!("{path}.{name}"),
                        scope,
                        target: uuid.clone(),
                        member: format!("/{name}"),
                        excludes: None,
                    })
                })
                .collect()
        }
        (Some(Mode::Override), Some(JSONValue::String(uuid)), _, _) => {
            let scope = match (guard, path) {
                (
                    None,
                    "flags.system.gunslinger.initialDeed"
                    | "flags.system.gunslinger.slingersReload",
                ) if tagged("gunslinger-way") => GunslingerWay,
                (Some("feat:thaumaturge-dedication"), INITIATE)
                    if tagged("thaumaturge-implement") =>
                {
                    ThaumaturgeDedication
                }
                _ => return vec![],
            };
            vec![Binding {
                option: path.into(),
                scope,
                target: uuid.clone(),
                member: String::new(),
                excludes: None,
            }]
        }
        (Some(Mode::Add), Some(JSONValue::Object(SourceValue::Object(values))), _, _)
            if effect.priority.as_value().and_then(|n| n.as_u64()) == Some(20) =>
        {
            let Some(SourceValue::String(uuid)) = single(values, "value") else {
                return vec![];
            };
            let (scope, excludes) = match (guard, path) {
                (Some("class:thaumaturge"), ADEPT) if tagged("thaumaturge-implement") => {
                    let Some(SourceValue::Array(terms)) = single(values, "predicate") else {
                        return vec![];
                    };
                    let [SourceValue::Object(negation)] = terms.as_slice() else {
                        return vec![];
                    };
                    let [(op, SourceValue::String(condition))] = negation.fields() else {
                        return vec![];
                    };
                    if op != "not" || condition != &format!("feature:adept-benefit-{slug}") {
                        return vec![];
                    }
                    (ThaumaturgeImplement, Some(format!("adept-benefit-{slug}")))
                }
                (None, PARAGON)
                    if slug.starts_with("adept-benefit-")
                        && !values.fields().iter().any(|(k, _)| k == "predicate") =>
                {
                    (AdeptBenefit, None)
                }
                _ => return vec![],
            };
            vec![Binding {
                option: path.into(),
                scope,
                target: uuid.clone(),
                member: "/value".into(),
                excludes,
            }]
        }
        _ => vec![],
    }
}

fn single<'a>(object: &'a SourceObject, name: &str) -> Option<&'a SourceValue> {
    let mut matches = object.fields().iter().filter(|(key, _)| key == name);
    let (_, value) = matches.next()?;
    matches.next().is_none().then_some(value)
}
