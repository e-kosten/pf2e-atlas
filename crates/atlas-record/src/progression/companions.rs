//! Reviewed companion acquisition paths over admitted Foundry records.
use crate::{
    source_content::{ContentReferenceResolution, ContentReferenceTarget},
    source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView},
};
use atlas_domain::{CompanionCapability, RecordKey};
use atlas_foundry_model::{
    RuleSource, SourcePresence,
    generated::{
        ChoiceSetPackQueryItemType, PredicateStatement,
        SourceFromSchemaChoiceSetSchemaChoices as Choices,
    },
};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

pub(super) const CATALOG: &str =
    include_str!(concat!(env!("OUT_DIR"), "/companion_acquisition.json"));

type CompanionCatalogs = BTreeMap<CompanionCapability, CompanionCatalog>;

static CATALOGS: LazyLock<Result<CompanionCatalogs, String>> = LazyLock::new(|| {
    let catalogs: CompanionCatalogs =
        serde_json::from_str(CATALOG).map_err(|error| error.to_string())?;
    for capability in [
        CompanionCapability::Familiar,
        CompanionCapability::AnimalCompanion,
        CompanionCapability::ConstructCompanion,
    ] {
        if catalogs
            .get(&capability)
            .is_none_or(|catalog| catalog.grants.is_empty())
        {
            return Err(format!("missing grant catalog for {capability:?}"));
        }
    }
    Ok(catalogs)
});

pub fn catalogs() -> Result<&'static CompanionCatalogs, &'static str> {
    CATALOGS.as_ref().map_err(String::as_str)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompanionCatalog {
    grants: Vec<RecordKey>,
    #[serde(default)]
    special_grants: Vec<RecordKey>,
    declared: BTreeMap<RecordKey, Vec<RecordKey>>,
    choices: BTreeMap<RecordKey, Vec<RecordKey>>,
    #[serde(default)]
    special_choices: BTreeMap<RecordKey, Vec<RecordKey>>,
    #[serde(default)]
    notes: BTreeMap<RecordKey, String>,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum RouteKind {
    Grant,
    Choice,
    SpecialChoice,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct RouteStep {
    pub source: RecordKey,
    pub target: RecordKey,
    pub kind: RouteKind,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct ProviderContext {
    pub label: String,
    pub owner: Option<RecordKey>,
}

#[derive(Default)]
pub struct CompanionOwners(BTreeMap<(String, String), Option<RecordKey>>);

impl CompanionOwners {
    pub fn observe(&mut self, record: &SourceBackedRecord) {
        let item = SourceNodeView::from(record.source());
        let (Some(kind), Some(name)) = (item.source_type().value(), item.name().value()) else {
            return;
        };
        if matches!(
            (record.key().pack().as_str(), kind),
            ("ancestries", "ancestry") | ("classes", "class")
        ) {
            self.0
                .entry((kind.into(), atlas_domain::normalize_record_name(name)))
                .and_modify(|key| *key = None)
                .or_insert_with(|| Some(record.key().clone()));
        }
    }

    pub fn contexts(
        &self,
        record: &SourceBackedRecord,
        path: &str,
        labels: &BTreeMap<String, String>,
    ) -> Vec<ProviderContext> {
        let Some((category, folder)) = path
            .split_once("/feats/")
            .and_then(|(_, path)| path.split_once('/'))
            .and_then(|(category, tail)| {
                tail.split_once('/').map(|(folder, _)| (category, folder))
            })
        else {
            return vec![];
        };
        let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
            return vec![];
        };
        if !matches!(category, "ancestry" | "class") {
            return vec![];
        }
        let shared = category == "class" && folder == "shared-class-feats";
        item.traits()
            .value()
            .into_iter()
            .flatten()
            .filter_map(|key| {
                if !shared && key != folder {
                    return None;
                }
                let label = labels.get(key)?;
                let target = self.0.get(&(
                    category.to_owned(),
                    atlas_domain::normalize_record_name(label),
                ));
                if shared && target.is_none() {
                    return None;
                }
                Some(ProviderContext {
                    label: label.clone(),
                    owner: target.cloned().flatten(),
                })
            })
            .collect()
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct CompanionProvider {
    pub contexts: Vec<ProviderContext>,
    pub notes: BTreeMap<RecordKey, String>,
    pub key: RecordKey,
    pub special: bool,
    pub paths: Vec<Vec<RouteStep>>,
}

impl CompanionCatalog {
    pub fn keys(&self) -> impl Iterator<Item = &RecordKey> {
        self.grants.iter().chain(&self.special_grants).chain(
            self.edge_specs().into_iter().flat_map(|(_, edges)| {
                edges
                    .iter()
                    .flat_map(|(source, targets)| std::iter::once(source).chain(targets))
            }),
        )
    }

    fn edge_specs(&self) -> [(RouteKind, &BTreeMap<RecordKey, Vec<RecordKey>>); 3] {
        [
            (RouteKind::Grant, &self.declared),
            (RouteKind::Choice, &self.choices),
            (RouteKind::SpecialChoice, &self.special_choices),
        ]
    }

    pub fn providers(
        &self,
        evidence: &BTreeMap<RecordKey, CompanionEvidence>,
    ) -> Vec<CompanionProvider> {
        let incoming = self.checked_edges(evidence);
        self.grants
            .iter()
            .map(|key| (key, false))
            .chain(self.special_grants.iter().map(|key| (key, true)))
            .filter(|(key, _)| evidence.contains_key(key))
            .map(|(key, special)| {
                let mut paths = Vec::new();
                collect_paths(key, &incoming, &mut Vec::new(), &mut paths);
                paths.sort_unstable();
                paths.dedup();
                CompanionProvider {
                    contexts: vec![],
                    notes: self
                        .notes
                        .iter()
                        .filter(|(k, _)| {
                            *k == key
                                || paths
                                    .iter()
                                    .flatten()
                                    .any(|edge| **k == edge.source || **k == edge.target)
                        })
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect(),
                    key: key.clone(),
                    special,
                    paths,
                }
            })
            .collect()
    }

    pub fn validate(
        &self,
        evidence: &BTreeMap<RecordKey, CompanionEvidence>,
    ) -> Result<(), String> {
        let mut destinations = BTreeSet::new();
        for key in self.grants.iter().chain(&self.special_grants) {
            if !destinations.insert(key) {
                return Err(format!("duplicate companion provider {key}"));
            }
        }
        if let Some(key) = self.keys().find(|key| !evidence.contains_key(*key)) {
            return Err(format!(
                "missing or unsupported companion catalog record {key}"
            ));
        }
        let keys: BTreeSet<_> = self.keys().collect();
        if let Some(key) = self.notes.keys().find(|key| !keys.contains(key)) {
            return Err(format!("note for unknown companion catalog record {key}"));
        }
        let checked = self.checked_edges(evidence);
        for (kind, edges) in self.edge_specs() {
            for (source, targets) in edges {
                let mut distinct = BTreeSet::new();
                for target in targets {
                    let step = RouteStep {
                        source: source.clone(),
                        target: target.clone(),
                        kind,
                    };
                    if !distinct.insert(target)
                        || !checked
                            .get(target)
                            .is_some_and(|steps| steps.contains(&step))
                    {
                        return Err(format!(
                            "invalid companion {kind:?} route {source} → {target}"
                        ));
                    }
                }
            }
        }
        let reachable: BTreeSet<_> = self
            .providers(evidence)
            .into_iter()
            .flat_map(|provider| provider.paths.into_iter().flatten())
            .collect();
        if let Some(step) = checked
            .values()
            .flatten()
            .find(|step| !reachable.contains(step))
        {
            return Err(format!(
                "companion route does not reach an acquisition record: {step:?}"
            ));
        }
        Ok(())
    }

    fn checked_edges(
        &self,
        evidence: &BTreeMap<RecordKey, CompanionEvidence>,
    ) -> BTreeMap<RecordKey, Vec<RouteStep>> {
        let mut result: BTreeMap<RecordKey, Vec<RouteStep>> = BTreeMap::new();
        for (kind, edges) in self.edge_specs() {
            for (source, targets) in edges {
                let Some(facts) = evidence.get(source) else {
                    continue;
                };
                for target in targets {
                    let Some(option) = evidence.get(target) else {
                        continue;
                    };
                    let valid = match kind {
                        RouteKind::Grant => facts.declared.contains(target),
                        RouteKind::Choice => facts.selector.is_some_and(|(tag, exclude)| {
                            option.tags.contains(tag)
                                && (!exclude || !option.tags.contains("class-archetype"))
                        }),
                        RouteKind::SpecialChoice => facts.leshy_boon && option.leshy_familiar,
                    };
                    if valid {
                        result.entry(target.clone()).or_default().push(RouteStep {
                            source: source.clone(),
                            target: target.clone(),
                            kind,
                        });
                    }
                }
            }
        }
        result
    }

    pub fn note(&self, key: &RecordKey) -> Option<&str> {
        self.notes.get(key).map(String::as_str)
    }
}

fn collect_paths(
    target: &RecordKey,
    incoming: &BTreeMap<RecordKey, Vec<RouteStep>>,
    suffix: &mut Vec<RouteStep>,
    paths: &mut Vec<Vec<RouteStep>>,
) {
    match incoming.get(target) {
        Some(steps) => {
            for step in steps {
                if &step.source == target || suffix.iter().any(|tail| tail.target == step.source) {
                    continue;
                }
                suffix.push(step.clone());
                collect_paths(&step.source, incoming, suffix, paths);
                suffix.pop();
            }
        }
        None if !suffix.is_empty() => paths.push(suffix.iter().rev().cloned().collect()),
        None => {}
    }
}

#[derive(Default)]
pub struct CompanionEvidence {
    declared: BTreeSet<RecordKey>,
    tags: BTreeSet<String>,
    selector: Option<(&'static str, bool)>,
    leshy_boon: bool,
    leshy_familiar: bool,
}

impl CompanionEvidence {
    /// Use the published literal relationship only once its retained rule or
    /// level-one class entry supports this specific path.
    pub fn from_record<'a>(
        rules: &super::RuleInputs<'_>,
        declared: impl Iterator<Item = (&'a str, &'a ContentReferenceResolution)>,
    ) -> Option<Self> {
        let record = rules.record;
        let key = record.key();
        let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
            return None;
        };
        let evidence = match (key.pack().as_str(), item) {
            ("classes", ItemSourceView::ClassSource(class)) => {
                let items = class.system.as_value()?.items.as_value()?;
                let fields = items
                    .entries
                    .iter()
                    .filter(|(_, entry)| {
                        entry.level.as_value().and_then(|level| level.as_u64()) == Some(1)
                    })
                    .map(|(name, _)| format!("/system/items/{name}/uuid"))
                    .collect();
                Self {
                    declared: matching_grants(declared, &fields),
                    ..Self::default()
                }
            }
            (
                "feats-srd" | "classfeatures" | "boons-and-curses" | "pathfinder-society-boons",
                ItemSourceView::FeatSource(feat),
            ) => {
                let mut facts = Self::default();
                if let Some(tags) = feat
                    .system
                    .as_value()
                    .and_then(|system| system.traits.as_value())
                    .and_then(|traits| traits.other_tags.as_value())
                {
                    facts.tags.extend(tags.iter().cloned());
                }
                let mut fields = BTreeSet::new();
                for (index, rule) in rules.indexed() {
                    if let RuleSource::GrantItem(grant) = rule
                        && grant.ignored.as_value() != Some(&true)
                        && grant.in_memory_only.as_value() != Some(&true)
                        && grant_predicate(key, &grant.predicate)
                    {
                        fields.insert(format!("/system/rules/{index}/uuid"));
                    }
                }
                facts.declared = matching_grants(declared, &fields);
                facts.selector = checked_selector(rules);
                facts.leshy_boon = key.pack().as_str() == "pathfinder-society-boons"
                    && key.id().as_str() == "Mu5GQ9ZEz3geAYxK";
                facts.leshy_familiar =
                    key.pack().as_str() == "feats-srd" && key.id().as_str() == "7y1BCJLrdk9mKXlc";
                facts
            }
            _ => return None,
        };
        Some(evidence)
    }
}

fn matching_grants<'a>(
    declarations: impl Iterator<Item = (&'a str, &'a ContentReferenceResolution)>,
    fields: &BTreeSet<String>,
) -> BTreeSet<RecordKey> {
    declarations.filter_map(|(field, resolution)| {
        if fields.contains(field)
            && let ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { key }) = resolution
        {
            return Some(key.clone());
        }
        None
    }).collect()
}

fn checked_selector(rules: &super::RuleInputs<'_>) -> Option<(&'static str, bool)> {
    let (flag, tag, exclude) = selector_for(rules.record.key())?;
    let (_, choice) = rules.granted_choice(flag)?;
    let Choices::ChoiceSetPackQuery(query) = choice.choices.as_value()? else {
        return None;
    };
    (choice.flag.as_value()? == flag
        && (flag != "order" || choice.roll_option.as_value()? == "feat:order-explorer")
        && query.slugs_as_values.as_value() != Some(&true)
        && matches!(
            query.item_type,
            SourcePresence::Missing | SourcePresence::Value(ChoiceSetPackQueryItemType::Feat)
        )
        && selector_filter(query.filter.as_value()?, tag, exclude))
    .then_some((tag, exclude))
}

fn selector_for(key: &RecordKey) -> Option<(&'static str, &'static str, bool)> {
    Some(match (key.pack().as_str(), key.id().as_str()) {
        ("classfeatures", "jIAgXe2FetAKBwt7") => ("innovation", "inventor-innovation", false),
        ("feats-srd", "JIpjpZ8VneQomkZw") => ("innovation", "inventor-innovation", true),
        ("classfeatures", "8STJEFVJISujgpMR") => ("druidicOrder", "druid-order", false),
        ("feats-srd", "9onf3uGvZRnNLPR6") => ("order", "druid-order", true),
        ("classfeatures", "M89l9FOnjHe63wD7") => ("arcaneThesis", "wizard-arcane-thesis", false),
        ("classfeatures", "P3rO6yeGY7YbccRG") => ("animisticPractice", "animistic-practice", false),
        _ => return None,
    })
}

impl RouteStep {
    /// Restrictions on checked, non-native selectors. These explain the
    /// adjacent choice only and confer no eligibility or automatic award.
    pub fn selection_limit(&self) -> Option<&'static str> {
        if self.kind != RouteKind::Choice {
            return None;
        }
        match selector_for(&self.source)? {
            ("order", "druid-order", true) => Some(
                "Choose a 1st-level feat from that order. Membership counts for feat prerequisites only. Other order benefits do not apply.",
            ),
            ("innovation", "inventor-innovation", true) => {
                Some("Gain the innovation without modifications or other abilities that use it.")
            }
            _ => None,
        }
    }
}

fn selector_filter(
    filter: &[PredicateStatement],
    tag: &str,
    exclude_class_archetype: bool,
) -> bool {
    let Some(PredicateStatement::String(label)) = filter.first() else {
        return false;
    };
    if label.strip_prefix("item:tag:") != Some(tag) {
        return false;
    }
    match (&filter[1..], exclude_class_archetype) {
        ([], false) => true,
        ([PredicateStatement::Negation(negation)], true) => {
            matches!(negation.not.as_value(), Some(PredicateStatement::String(value)) if value == "item:tag:class-archetype")
                && negation.additional_fields.fields().is_empty()
        }
        _ => false,
    }
}

fn unconditional(predicate: &SourcePresence<Vec<PredicateStatement>>) -> bool {
    matches!(predicate, SourcePresence::Missing) || predicate.as_value().is_some_and(Vec::is_empty)
}

fn grant_predicate(key: &RecordKey, predicate: &SourcePresence<Vec<PredicateStatement>>) -> bool {
    let order = match (key.pack().as_str(), key.id().as_str()) {
        ("classfeatures", "POBvoXifa9HaejAg") => "feat:order-explorer:animal-order",
        ("classfeatures", "u4nlOzPj2WHkIj9l" | "IiYUhFGqq2Nw0b5Y" | "X0k3njLOLX0322Po") => {
            "feat:order-explorer:leaf-order"
        }
        _ => return unconditional(predicate),
    };
    let Some([PredicateStatement::Disjunction(disjunction)]) =
        predicate.as_value().map(Vec::as_slice)
    else {
        return false;
    };
    matches!(disjunction.or.as_value().map(Vec::as_slice),
        Some([PredicateStatement::String(a), PredicateStatement::String(b)])
            if (a == "class:druid" && b == order) || (a == order && b == "class:druid"))
        && disjunction.additional_fields.fields().is_empty()
}

#[test]
fn class_and_companion_routes_require_the_same_uncontested_prompt() {
    use super::{RuleInputs, tests::record};
    use serde_json::json;
    let choice = json!({"key":"ChoiceSet","flag":"innovation","choices":{"filter":["item:tag:inventor-innovation"]}});
    let grant = json!({"key":"GrantItem","uuid":"{item|flags.system.rulesSelections.innovation}"});
    for (rules, admitted) in [
        (
            json!([choice, {"key":"ChoiceSet","flag":"other","choices":123}, grant]),
            true,
        ),
        (
            json!([choice, {"key":"ChoiceSet","flag":"innovation","choices":123}, grant]),
            false,
        ),
        (json!([choice, choice, grant]), false),
        (
            json!([choice, grant, {"key":"GrantItem","uuid":grant["uuid"],"predicate":42}]),
            false,
        ),
        (json!([grant, choice]), false),
    ] {
        let owner = record(
            "classfeatures",
            json!({"_id":"jIAgXe2FetAKBwt7","type":"feat","name":"Innovation","system":{"rules":rules}}),
        );
        let inputs = RuleInputs::read(&owner);
        assert_eq!(inputs.class_option().is_some(), admitted, "{rules}");
        assert_eq!(checked_selector(&inputs).is_some(), admitted, "{rules}");
    }
}
