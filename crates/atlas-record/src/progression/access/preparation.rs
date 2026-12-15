use super::class_archetype::ClassArchetypeAccess;
use super::{
    ARCHETYPES_JOURNAL, AccessMechanism, ClassSelector, FeatAccess, JournalOffers, class_choice,
    description, feat_facts, native_option, option_permission,
};
use crate::source_content::{
    ContentReferenceResolution, ContentReferenceTarget, SourceContentLocator,
};
use crate::source_record::{
    ItemSourceView, SourceBackedRecord, SourceContentOutcome, SourceContentStatus, SourceNodeView,
    SourceRelationshipKind, SourceRelationshipOccurrence,
};
use atlas_domain::RecordKey;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct AccessPreparation {
    pub unbound_selectors: BTreeSet<RecordKey>,
    journal: Vec<JournalOffers>,
    class_archetypes: ClassArchetypeAccess,
    feats: BTreeMap<RecordKey, Feat>,
    classes: BTreeMap<String, Vec<RecordKey>>,
    scheduled: BTreeMap<RecordKey, BTreeSet<u8>>,
    choices: Vec<(RecordKey, Vec<String>, String, String)>,
    options: BTreeMap<String, Vec<(RecordKey, Vec<String>)>>,
}

struct Feat {
    name: String,
    level: u8,
    skill: bool,
    archetype: bool,
    dedication: bool,
    multiclass: Option<String>,
    linked_pages: Vec<SourceContentLocator>,
    selector: Option<(String, ClassSelector)>,
    option_tag: Option<String>,
}

impl AccessPreparation {
    pub fn observe(
        &mut self,
        record: &SourceBackedRecord,
        outcomes: &[SourceContentOutcome],
        relationships: &[SourceRelationshipOccurrence],
    ) -> Result<(), String> {
        let key = record.key();
        let mut prepared = outcomes.iter().filter_map(|outcome| match &outcome.status {
            SourceContentStatus::Prepared(content) => Some(content),
            _ => None,
        });
        if key.to_string() == ARCHETYPES_JOURNAL {
            for page in prepared.clone() {
                if page.locator.field == "/text/content" && page.locator.owners.len() == 1 {
                    self.journal.push(JournalOffers::read(page)?);
                    self.class_archetypes.observe_journal(record, page);
                }
            }
        }
        let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
            return Ok(());
        };
        if key.pack().as_str() == "classes" && matches!(item, ItemSourceView::ClassSource(_)) {
            if let Some(name) = SourceNodeView::Item(item).name().value() {
                self.classes
                    .entry(atlas_domain::normalize_record_name(name))
                    .or_default()
                    .push(key.clone());
            }
            for occurrence in relationships {
                if occurrence.kind == SourceRelationshipKind::DeclaredGrant
                    && occurrence.locator.owners.is_empty()
                    && let Some(level) = super::class_grant_level(record, &occurrence.locator.field)
                    && let ContentReferenceResolution::Resolved(ContentReferenceTarget::Record {
                        key,
                    }) = &occurrence.resolution
                {
                    self.scheduled.entry(key.clone()).or_default().insert(level);
                }
            }
        }
        if key.pack().as_str() == "classfeatures" {
            if let Some(content) = prepared.clone().find(|content| {
                content.locator.field == description() && content.locator.owners.is_empty()
            }) {
                self.class_archetypes
                    .observe_feature(record, content, relationships);
            }
            if let Some((tags, traits)) = native_option(record) {
                for tag in tags {
                    self.options
                        .entry(tag)
                        .or_default()
                        .push((key.clone(), traits.clone()));
                }
            }
            if let Some((field, tag)) = class_choice(record)
                && let Some(traits) = item.traits().value()
            {
                self.choices
                    .push((key.clone(), traits.to_vec(), field, tag));
            }
        }
        if key.pack().as_str() != "feats-srd" {
            return Ok(());
        }
        let Some((level, skill, dedication, multiclass)) = feat_facts(record) else {
            return Ok(());
        };
        let archetype = item
            .traits()
            .value()
            .is_some_and(|traits| traits.iter().any(|trait_key| trait_key == "archetype"));
        let root = prepared
            .find(|value| value.locator.field == description() && value.locator.owners.is_empty());
        let linked_pages = root
            .into_iter()
            .flat_map(|description| &description.references)
            .filter_map(|link| match &link.resolution {
                ContentReferenceResolution::Resolved(ContentReferenceTarget::OwnedNode {
                    key,
                    owners,
                }) if link.visible
                    && key.to_string() == ARCHETYPES_JOURNAL
                    && owners.len() == 1 =>
                {
                    Some(SourceContentLocator {
                        record: key.clone(),
                        owners: owners.clone(),
                        field: "/text/content".to_owned(),
                    })
                }
                _ => None,
            })
            .collect();
        let multiclass = (dedication && multiclass)
            .then(|| {
                SourceNodeView::Item(item)
                    .name()
                    .value()
                    .and_then(|name| name.strip_suffix(" Dedication"))
                    .map(atlas_domain::normalize_record_name)
            })
            .flatten();
        let selector = if archetype && !dedication {
            root.and_then(|content| {
                let first = content.text.split('.').next()?.trim();
                let class = first.strip_prefix("You gain ")?;
                let class = ["a 1st- or 2nd-level ", "one ", "a ", "an "]
                    .into_iter()
                    .find_map(|prefix| class.strip_prefix(prefix))?;
                let class = class.split_once(" feat")?.0;
                ClassSelector::read(record, content, class, level, &mut self.unbound_selectors)
                    .map(|selector| (class.to_owned(), selector))
            })
        } else {
            None
        };
        self.feats.insert(
            key.clone(),
            Feat {
                name: SourceNodeView::Item(item)
                    .name()
                    .value()
                    .cloned()
                    .unwrap_or_default(),
                level,
                skill,
                archetype,
                dedication,
                multiclass,
                linked_pages,
                selector,
                option_tag: dedication
                    .then(|| root.and_then(|content| option_permission(item, content)))
                    .flatten(),
            },
        );
        Ok(())
    }

    pub fn routes(&self) -> Result<(Vec<FeatAccess>, usize, usize), serde_json::Error> {
        let mut facts = Vec::new();
        let mut seen = BTreeSet::new();
        let mut write = |fact: FeatAccess| -> Result<(), serde_json::Error> {
            // Repeated journal heading and embed declarations of the same unconditional offering are one route.
            let identity = match &fact.mechanism {
                AccessMechanism::ArchetypeFeat {
                    level,
                    skill,
                    notes,
                    ..
                } => serde_json::to_string(&(
                    &fact.source.record,
                    &fact.target,
                    level,
                    skill,
                    notes,
                ))?,
                _ => serde_json::to_string(&(&fact.source, &fact.target, &fact.mechanism))?,
            };
            if seen.insert(identity) {
                facts.push(fact);
            }
            Ok(())
        };
        let mut missing_owners = 0;
        let mut unavailable = 0;
        for page in &self.journal {
            unavailable += page.unavailable;
            let linked_owners = self
                .feats
                .iter()
                .filter(|(_, feat)| feat.dedication && feat.linked_pages.contains(&page.field))
                .map(|(key, _)| key)
                .collect::<BTreeSet<_>>();
            let listed_owners = page
                .members
                .iter()
                .filter(|member| {
                    !member.additional
                        && self
                            .feats
                            .get(&member.target)
                            .is_some_and(|feat| feat.dedication)
                })
                .map(|member| &member.target)
                .collect::<BTreeSet<_>>();
            let owner = match (linked_owners.len(), listed_owners.len()) {
                (_, 1) if linked_owners.is_empty() || listed_owners.is_subset(&linked_owners) => {
                    listed_owners.first()
                }
                (1, 0) => linked_owners.first(),
                _ => None,
            };
            let Some(&owner) = owner else {
                missing_owners += usize::from(!page.members.is_empty());
                continue;
            };
            let Some(dedication) = self.feats.get(owner) else {
                continue;
            };
            for member in &page.members {
                let Some(feat) = self.feats.get(&member.target) else {
                    continue;
                };
                if feat.dedication || (!member.additional && !feat.archetype) {
                    continue;
                }
                write(FeatAccess {
                    source: root_field(owner, description()),
                    target: member.target.clone(),
                    mechanism: AccessMechanism::ArchetypeFeat {
                        level: member.level.unwrap_or(feat.level),
                        skill: feat.skill,
                        evidence: member.evidence.clone(),
                        notes: member.notes.clone(),
                    },
                })?;
                if let (Some(origin), Some((class, selector))) =
                    (&dedication.multiclass, &feat.selector)
                    && origin == class
                    && let Some([target]) = self.classes.get(class).map(Vec::as_slice)
                {
                    write(FeatAccess {
                        source: root_field(&member.target, description()),
                        target: target.clone(),
                        mechanism: AccessMechanism::MulticlassPool {
                            dedication: owner.clone(),
                            selector_level: selector.level,
                            maximum_feat_level: selector.maximum,
                            excluded_traits: selector.excluded_traits.clone(),
                            effective_level: selector.effective.clone(),
                            repeatable: selector.repeatable,
                            option_tag: dedication.option_tag.clone(),
                            notes: selector.notes.clone(),
                        },
                    })?;
                }
            }
        }
        for (owner, traits, field, tag) in &self.choices {
            let Some(levels) = self.scheduled.get(owner) else {
                continue;
            };
            let Some(options) = self.options.get(tag) else {
                continue;
            };
            for (target, target_traits) in options {
                if owner != target && target_traits.iter().any(|value| traits.contains(value)) {
                    for &level in levels {
                        write(FeatAccess {
                            source: root_field(owner, field),
                            target: target.clone(),
                            mechanism: AccessMechanism::ClassOption { level },
                        })?;
                    }
                }
            }
        }
        for route in self.class_archetypes.routes(&self.classes, |key| {
            let feat = self.feats.get(key)?;
            (feat.dedication && feat.archetype).then_some((
                feat.level,
                feat.name.as_str(),
                feat.linked_pages.as_slice(),
            ))
        }) {
            write(route)?;
        }
        Ok((facts, missing_owners, unavailable))
    }
}

fn root_field(key: &RecordKey, field: &str) -> SourceContentLocator {
    SourceContentLocator {
        record: key.clone(),
        owners: Vec::new(),
        field: field.into(),
    }
}
