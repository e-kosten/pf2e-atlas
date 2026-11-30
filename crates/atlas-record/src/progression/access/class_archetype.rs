//! Source proof for entering a class archetype and taking its dedication slot.

use super::{ARCHETYPES_JOURNAL, AccessMechanism, FeatAccess, JournalEvidence, description};
use crate::source_content::{
    ContentReferenceKind, ContentReferenceOccurrence, ContentReferenceResolution,
    ContentReferenceTarget, PreparedSourceContent, SourceContentLocator,
};
use crate::source_record::{
    ItemSourceView, SourceBackedRecord, SourceNodeView, SourceRelationshipKind,
    SourceRelationshipOccurrence,
};
use atlas_domain::RecordKey;
use atlas_foundry_model::{
    RuleSource, SourceContext, SourcePresence,
    generated::{
        FeatSystemSourceCategory, ItemSystemSourceRules, PredicateStatement, StringOrNumber,
    },
};
use scraper::{ElementRef, Html, Selector};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct ClassArchetypeAccess {
    pages: Vec<ArchetypePage>,
    features: BTreeMap<RecordKey, EntryFeature>,
}

struct ArchetypePage {
    entry: RecordKey,
    dedication_candidates: BTreeSet<RecordKey>,
    evidence: JournalEvidence,
}

struct EntryFeature {
    grant: SourceContentLocator,
    dedication: RecordKey,
    class_traits: Vec<String>,
    requirements: Vec<String>,
    dedication_names: Vec<String>,
}

impl ClassArchetypeAccess {
    pub(super) fn observe_journal(
        &mut self,
        record: &SourceBackedRecord,
        content: &PreparedSourceContent,
    ) {
        if record.key().to_string() != ARCHETYPES_JOURNAL
            || &content.locator.record != record.key()
            || content.locator.field != "/text/content"
            || content.locator.owners.len() != 1
            || !record.node_at(&content.locator.owners).is_some_and(|node| {
                matches!(node, SourceNodeView::JournalPage(_))
                    && node
                        .name()
                        .value()
                        .is_some_and(|name| name.ends_with(" (Class Archetype)"))
            })
        {
            return;
        }

        if let Some(page) = ArchetypePage::read(content) {
            self.pages.push(page);
        }
    }

    pub(super) fn observe_feature(
        &mut self,
        record: &SourceBackedRecord,
        content: &PreparedSourceContent,
        relationships: &[SourceRelationshipOccurrence],
    ) {
        if let Some(feature) = EntryFeature::read(record, content, relationships) {
            self.features.insert(record.key().clone(), feature);
        }
    }

    pub(super) fn routes<'a>(
        &self,
        classes: &BTreeMap<String, Vec<RecordKey>>,
        dedication: impl Fn(&RecordKey) -> Option<(u8, &'a str, &'a [SourceContentLocator])>,
    ) -> Vec<FeatAccess> {
        let mut routes = Vec::new();
        for (entry, feature) in &self.features {
            let Some((2, dedication_name, linked_pages)) = dedication(&feature.dedication) else {
                continue;
            };
            if !feature
                .dedication_names
                .contains(&super::normalize_title(dedication_name))
            {
                continue;
            }
            let mut pages = self.pages.iter().filter(|page| {
                &page.entry == entry
                    && (page.dedication_candidates.contains(&feature.dedication)
                        || linked_pages.contains(&page.evidence.field))
            });
            let Some(page) = pages.next().filter(|_| pages.next().is_none()) else {
                continue;
            };
            if let [class_trait] = feature.class_traits.as_slice()
                && let Some([class]) = classes.get(class_trait).map(Vec::as_slice)
            {
                routes.push(FeatAccess {
                    source: SourceContentLocator {
                        record: class.clone(),
                        owners: Vec::new(),
                        field: "/name".to_owned(),
                    },
                    target: entry.clone(),
                    mechanism: AccessMechanism::ClassArchetypeEntry {
                        level: 1,
                        evidence: page.evidence.clone(),
                        notes: feature.requirements.clone(),
                    },
                });
            }
            routes.push(FeatAccess {
                source: feature.grant.clone(),
                target: feature.dedication.clone(),
                mechanism: AccessMechanism::ClassArchetypeDedication {
                    level: 2,
                    evidence: page.evidence.clone(),
                    notes: feature.requirements.clone(),
                },
            });
        }
        routes
    }
}

impl ArchetypePage {
    fn read(content: &PreparedSourceContent) -> Option<Self> {
        let html = Html::parse_fragment(&content.html);
        let blocks = Selector::parse("h2, h3, h4, p").ok()?;
        let markers = Selector::parse("[data-atlas-reference]").ok()?;
        let mut entries = BTreeMap::new();
        let mut dedication_candidates = BTreeSet::new();

        for block in html.select(&blocks) {
            let mut references = block.select(&markers);
            let Some(marker) = references.next().filter(|_| references.next().is_none()) else {
                continue;
            };
            let Some((reference, target)) = marked_target(content, marker) else {
                continue;
            };
            let name = marker.text().collect::<String>();
            let text = block.text().collect::<String>();
            let Some(suffix) = text.trim_start().strip_prefix(name.trim()) else {
                continue;
            };
            let suffix = suffix.trim();
            if block.value().name() == "p" {
                if target.pack().as_str() == "feats-srd"
                    && suffix.is_empty()
                    && matches!(reference.kind, ContentReferenceKind::Embed { .. })
                {
                    dedication_candidates.insert(target.clone());
                }
            } else if target.pack().as_str() == "classfeatures" && suffix == "1st" {
                entries
                    .entry(target.clone())
                    .or_insert_with(|| JournalEvidence {
                        field: content.locator.clone(),
                        path: reference.path.clone(),
                        authored_target: reference.authored_target.clone(),
                    });
            } else if target.pack().as_str() == "feats-srd" && suffix == "Feat 2" {
                dedication_candidates.insert(target.clone());
            }
        }

        let mut entries = entries.into_iter();
        let (entry, evidence) = entries.next().filter(|_| entries.next().is_none())?;
        Some(Self {
            entry,
            dedication_candidates,
            evidence,
        })
    }
}

fn marked_target<'a>(
    content: &'a PreparedSourceContent,
    element: ElementRef<'_>,
) -> Option<(&'a ContentReferenceOccurrence, &'a RecordKey)> {
    let ordinal = element
        .value()
        .attr("data-atlas-reference")?
        .parse::<usize>()
        .ok()?;
    let reference = content
        .references
        .iter()
        .find(|reference| reference.visible && reference.ordinal == ordinal)?;
    let ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { key }) =
        &reference.resolution
    else {
        return None;
    };
    (reference.label.item_family.as_deref() == Some("feat")).then_some((reference, key))
}

impl EntryFeature {
    fn read(
        record: &SourceBackedRecord,
        content: &PreparedSourceContent,
        relationships: &[SourceRelationshipOccurrence],
    ) -> Option<Self> {
        if record.key().pack().as_str() != "classfeatures"
            || &content.locator.record != record.key()
            || content.locator.field != description()
            || !content.locator.owners.is_empty()
        {
            return None;
        }
        let SourceNodeView::Item(ItemSourceView::FeatSource(feat)) =
            SourceNodeView::from(record.source())
        else {
            return None;
        };
        let system = feat.system.as_value()?;
        if system.category.as_value() != Some(&FeatSystemSourceCategory::Classfeature)
            || system.level.as_value()?.value.as_value()?.as_u64() != Some(1)
        {
            return None;
        }
        let dedication_names = mandatory_slot_names(&content.text);
        if dedication_names.is_empty() {
            return None;
        }
        let mut grants = relationships.iter().filter_map(|relationship| {
            let ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { key }) =
                &relationship.resolution
            else {
                return None;
            };
            (key.pack().as_str() == "feats-srd"
                && has_level_two_grant(record, &system.rules, relationship))
            .then_some((&relationship.locator, key))
        });
        let (grant, dedication) = grants.next().filter(|_| grants.next().is_none())?;
        let requirements = system
            .prerequisites
            .as_value()?
            .value
            .as_value()?
            .iter()
            .map(|clause| clause.value.as_value().cloned())
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            grant: grant.clone(),
            dedication: dedication.clone(),
            class_traits: system.traits.as_value()?.value.as_value()?.clone(),
            requirements,
            dedication_names,
        })
    }
}

fn mandatory_slot_names(text: &str) -> Vec<String> {
    text.split('.')
        .filter_map(|sentence| {
            let sentence = super::normalize_title(sentence).replace("2nd- level", "2nd-level");
            let (_, slot) = sentence.split_once("must select ")?;
            let name = slot.strip_suffix(" as your 2nd-level class feat")?;
            Some(name.strip_prefix("the ").unwrap_or(name).to_owned())
        })
        .collect()
}

fn has_level_two_grant(
    record: &SourceBackedRecord,
    rules: &SourcePresence<ItemSystemSourceRules>,
    relationship: &SourceRelationshipOccurrence,
) -> bool {
    if relationship.kind != SourceRelationshipKind::DeclaredGrant
        || &relationship.locator.record != record.key()
        || !relationship.locator.owners.is_empty()
    {
        return false;
    }
    let field = &relationship.locator.field;
    let Some(index) = field
        .strip_prefix("/system/rules/")
        .and_then(|tail| tail.strip_suffix("/uuid"))
        .and_then(|index| index.parse::<usize>().ok())
    else {
        return false;
    };
    let Some(rule) = rules.as_value().and_then(|rules| rules.get(index)) else {
        return false;
    };
    let Ok(RuleSource::GrantItem(grant)) = rule.interpret(SourceContext::new(
        record.key().to_string(),
        "class archetype entry",
        format!("$.system.rules[{index}]"),
    )) else {
        return false;
    };
    grant.uuid.as_value() == relationship.authored_target.as_ref()
        && grant.reevaluate_on_update.as_value() == Some(&true)
        && [
            &grant.ignored,
            &grant.in_memory_only,
            &grant.requires_equipped,
            &grant.requires_investment,
        ]
        .into_iter()
        .all(|value| {
            matches!(
                value,
                SourcePresence::Missing | SourcePresence::Null | SourcePresence::Value(false)
            )
        })
        && matches!(grant.alterations, SourcePresence::Missing)
        && matches!(
            grant.preselect_choices,
            SourcePresence::Missing | SourcePresence::Null
        )
        && matches!(
            grant.predicate.as_value().map(Vec::as_slice),
            Some([PredicateStatement::GreaterThanEqualTo(bound)])
                if matches!(
                    bound.gte.as_value(),
                    Some((operand, StringOrNumber::Number(level)))
                        if operand == "self:level" && level.as_u64() == Some(2)
                )
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source_content::{ContentAudience, ContentVisibilityRule};
    use crate::source_record::{
        SourceContentStatus, SourceReferenceIndex, prepare_record_content,
        resolve_source_relationships,
    };
    use atlas_foundry_model::admit_document_source;
    use serde_json::{Value, json};

    fn record(pack: &str, kind: &str, body: Value) -> SourceBackedRecord {
        let admitted = admit_document_source(
            kind,
            SourceContext::new(pack, "class archetype fixture", "$"),
            &serde_json::to_vec(&body).unwrap(),
        )
        .unwrap();
        SourceBackedRecord::new(pack, admitted.model.unwrap()).unwrap()
    }

    fn sample_routes(
        class_traits: &[&str],
        requirement: &str,
        predicate: Value,
        page_name: &str,
    ) -> Vec<FeatAccess> {
        let label = "Fixture Dedication";
        let feature = record(
            "classfeatures",
            "Item",
            json!({
                "_id": "OmgtSDV1FubDUqWR", "name": "Fixture Feature", "type": "feat",
                "system": {
                    "category": "classfeature", "level": {"value": 1},
                    "traits": {"value": class_traits},
                    "prerequisites": {"value": [{"value": requirement}]},
                    "description": {"value": "<p>You must select Fixture Dedication as your 2nd-level class feat.</p>"},
                    "rules": [{
                        "key": "GrantItem", "reevaluateOnUpdate": true, "predicate": predicate,
                        "uuid": "Compendium.pf2e.feats-srd.Item.BwDIwjHasZwcd61Z"
                    }]
                }
            }),
        );
        let feats = record(
            "feats-srd",
            "Item",
            json!({
                "_id": "BwDIwjHasZwcd61Z", "name": label, "type": "feat",
                "system": {"category": "class", "level": {"value": 2},
                           "traits": {"value": ["archetype", "class", "dedication"]}}
            }),
        );
        let journal = record(
            "journals",
            "JournalEntry",
            json!({
                "_id": "vx5FGEG34AxI2dow", "name": "Archetypes",
                "pages": [{"_id": "FJGPBhYmD7xTFsrW", "name": page_name,
                            "type": "text", "text": {"format": 1, "content": concat!(
                    "<h3>@UUID[Compendium.pf2e.classfeatures.Item.OmgtSDV1FubDUqWR] <span>1st</span></h3>",
                    "<p>@Embed[Compendium.pf2e.feats-srd.Item.BwDIwjHasZwcd61Z inline header=true]</p>"
                )}}]
            }),
        );
        let mut resolver = SourceReferenceIndex::default();
        for record in [&feature, &feats, &journal] {
            resolver.insert_source(record.key(), record.source());
        }
        let mut access = ClassArchetypeAccess::default();
        let audience = ContentAudience {
            include_gm: false,
            include_owner: false,
            implicit_check_dc: ContentVisibilityRule::None,
        };
        for outcome in prepare_record_content(&journal, audience, None, Some(&resolver)) {
            if let SourceContentStatus::Prepared(content) = outcome.status {
                access.observe_journal(&journal, &content);
            }
        }
        let relationships = resolve_source_relationships(&feature, Some(&resolver));
        for outcome in prepare_record_content(&feature, audience, None, Some(&resolver)) {
            if let SourceContentStatus::Prepared(content) = outcome.status {
                access.observe_feature(&feature, &content, &relationships);
            }
        }
        access.routes(
            &BTreeMap::from([(
                "gunslinger".to_owned(),
                vec!["classes:Z9li154CPNmun29Q".parse().unwrap()],
            )]),
            |key| (key == feats.key()).then(|| (2, label, &[][..])),
        )
    }

    #[test]
    fn class_archetype_preserves_entry_and_mandatory_slot_levels() {
        let routes = sample_routes(
            &["gunslinger"],
            "You must be a gunslinger.",
            json!([{"gte": ["self:level", 2]}]),
            "Fixture (Class Archetype)",
        );
        let [entry, slot] = routes.as_slice() else {
            panic!("expected an entry and a dedication slot, found {routes:?}");
        };
        assert_eq!(entry.source.record.to_string(), "classes:Z9li154CPNmun29Q");
        assert_eq!(entry.target, slot.source.record);
        assert!(matches!(
            entry.mechanism,
            AccessMechanism::ClassArchetypeEntry { level: 1, .. }
        ));
        assert!(matches!(
            &slot.mechanism,
            AccessMechanism::ClassArchetypeDedication { level: 2, notes, .. }
                if notes == &["You must be a gunslinger."]
        ));
        assert_eq!(slot.source.field, "/system/rules/0/uuid");
    }

    #[test]
    fn class_archetype_retains_broad_casting_conditions_as_authored() {
        let prose = "You must have a class, such as clerics, that prepares spells in spell slots.";
        let routes = sample_routes(
            &[],
            prose,
            json!([{"gte": ["self:level", 2]}]),
            "Fixture (Class Archetype)",
        );
        assert!(matches!(
            routes.as_slice(),
            [FeatAccess {
                mechanism: AccessMechanism::ClassArchetypeDedication { notes, .. },
                ..
            }] if notes == &[prose]
        ));
    }

    #[test]
    fn class_archetype_requires_a_checked_entry_section_and_exact_level_predicate() {
        for (predicate, name) in [
            (json!([{"gte": ["self:level", 2]}]), "Ordinary Archetype"),
            (
                json!([{"gte": ["self:level", 4]}]),
                "Fixture (Class Archetype)",
            ),
            (
                json!([{"gte": ["self:level", 2]}, "self:trait:gunslinger"]),
                "Fixture (Class Archetype)",
            ),
        ] {
            assert!(
                sample_routes(
                    &["gunslinger"],
                    "You must be a gunslinger.",
                    predicate,
                    name,
                )
                .is_empty()
            );
        }
    }
}
