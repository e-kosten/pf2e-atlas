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
    option_tag: Option<atlas_domain::SelectedClassOption>,
    rules: Vec<super::qualification::ListingRule>,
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
                    && let Some(authored) = occurrence.authored_target.as_deref()
                    && let Some(Some(level)) = super::checked_class_grant_level(
                        record,
                        &occurrence.locator.field,
                        authored,
                    )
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
                rules: root
                    .map(|page| super::qualification::listing_rules(&page.html, &page.references))
                    .unwrap_or_default(),
                option_tag: dedication
                    .then(|| root.and_then(|content| option_permission(item, content)))
                    .flatten(),
            },
        );
        Ok(())
    }

    pub fn routes(&self) -> Result<(Vec<FeatAccess>, usize, usize), serde_json::Error> {
        // Include the section and every effective term in the identity. Repeated
        // headings and embeds may contribute addresses to the same application.
        let mut facts = BTreeMap::<String, FeatAccess>::new();
        let mut write = |fact: FeatAccess| -> Result<(), serde_json::Error> {
            let identity = match &fact.mechanism {
                AccessMechanism::ArchetypeFeat {
                    level,
                    skill,
                    notes,
                    listing,
                    evidence,
                } => serde_json::to_string(&(
                    &fact.source,
                    &fact.target,
                    level,
                    skill,
                    notes,
                    &evidence.field,
                    listing,
                ))?,
                _ => serde_json::to_string(&fact)?,
            };
            match facts.entry(identity) {
                std::collections::btree_map::Entry::Vacant(entry) => {
                    entry.insert(fact);
                }
                std::collections::btree_map::Entry::Occupied(mut entry) => {
                    if let (
                        AccessMechanism::ArchetypeFeat {
                            evidence, listing, ..
                        },
                        AccessMechanism::ArchetypeFeat { evidence: next, .. },
                    ) = (&mut entry.get_mut().mechanism, fact.mechanism)
                    {
                        let mut addresses = std::mem::take(&mut listing.supporting);
                        addresses.extend([evidence.clone(), next]);
                        addresses.sort_by(|a, b| {
                            (&a.path, &a.authored_target).cmp(&(&b.path, &b.authored_target))
                        });
                        addresses.dedup();
                        *evidence = addresses.remove(0);
                        listing.supporting = addresses;
                    }
                }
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
                        listing: checked_listing(&dedication.rules, member),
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
                            effective_level: selector.effective.clone().map(|authored_text| {
                                super::PrerequisiteLevel::HalfCharacterLevel { authored_text }
                            }),
                            repeatable: selector.repeatable,
                            option_tag: dedication.option_tag,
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
        Ok((facts.into_values().collect(), missing_owners, unavailable))
    }
}

fn root_field(key: &RecordKey, field: &str) -> SourceContentLocator {
    SourceContentLocator {
        record: key.clone(),
        owners: Vec::new(),
        field: field.into(),
    }
}

fn checked_listing(
    rules: &[super::qualification::ListingRule],
    member: &super::JournalMember,
) -> super::ListingTerms {
    let mut terms = super::ListingTerms {
        additional: member.additional,
        ..Default::default()
    };
    for rule in rules
        .iter()
        .filter(|rule| rule.matches(&member.target, &member.evidence.field, member.additional))
    {
        if let Some(path) = &rule.occurrence {
            terms.exceptions.push(path.clone());
        }
        if terms
            .exception
            .as_ref()
            .is_some_and(|other| other != &rule.rule)
        {
            terms.uncertain = true;
        }
        terms.exception = Some(rule.rule.clone());
    }
    if terms.uncertain {
        terms.exception = None;
    }
    terms.exceptions.sort();
    terms.exceptions.dedup();
    terms
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progression::access::{
        JournalEvidence, JournalMember,
        qualification::{AuthoredPrerequisiteRule, Clause, listing_rules},
    };
    use crate::source_content::{
        ContentReferenceKind, ContentReferenceLabel, ContentReferenceOccurrence,
    };
    use atlas_domain::{OwnedContentIdentity, OwnedContentLocator};

    #[test]
    fn listing_policy_precedes_equivalence_and_addresses_are_stable() {
        let owner = RecordKey::parse("feats-srd:dedication000001").unwrap();
        let target = RecordKey::parse("feats-srd:offeredfeat00001").unwrap();
        let muse = RecordKey::parse("classfeatures:4ripp6EfdVpS0d60").unwrap();
        let journal = RecordKey::parse(ARCHETYPES_JOURNAL).unwrap();
        let page = |id: &str| SourceContentLocator {
            record: journal.clone(),
            owners: vec![OwnedContentLocator {
                collection: "pages".into(),
                identity: OwnedContentIdentity::Stable(id.into()),
            }],
            field: "/text/content".into(),
        };
        let linked = page("attached");
        let other = page("other");
        let reference = |ordinal, name: &str, target| ContentReferenceOccurrence {
            ordinal,
            path: format!("/references/{ordinal}"),
            kind: ContentReferenceKind::Uuid,
            authored_target: name.into(),
            resolution: ContentReferenceResolution::Resolved(target),
            visible: true,
            audiences: vec![],
            label: ContentReferenceLabel {
                explicit: false,
                block: String::new(),
                target_name: Some(name.into()),
                item_family: None,
            },
        };
        let references = [
            reference(
                0,
                "Loremaster",
                ContentReferenceTarget::OwnedNode {
                    key: journal.clone(),
                    owners: linked.owners.clone(),
                },
            ),
            reference(
                1,
                "Enigma",
                ContentReferenceTarget::Record { key: muse.clone() },
            ),
        ];
        let rules = listing_rules(
            r#"<p>You can take feats in the Loremaster's additional feats entry even if you don't meet the <span data-atlas-reference="1">Enigma</span> prerequisite.</p>"#,
            &references,
        );
        assert_eq!(rules.len(), 1);
        let feat = |dedication, rules| Feat {
            name: String::new(),
            level: 4,
            archetype: true,
            skill: false,
            dedication,
            multiclass: None,
            option_tag: None,
            rules,
            linked_pages: vec![linked.clone(), other.clone()],
            selector: None,
        };
        let mut input = AccessPreparation::default();
        input.feats.insert(owner, feat(true, rules));
        input.feats.insert(target.clone(), feat(false, vec![]));
        let member = |field: &SourceContentLocator, path: &str, additional| JournalMember {
            target: target.clone(),
            level: Some(4),
            additional,
            notes: vec![],
            evidence: JournalEvidence {
                field: field.clone(),
                path: path.into(),
                authored_target: "Selected".into(),
            },
        };
        input.journal.push(JournalOffers {
            field: linked.clone(),
            unavailable: 0,
            members: vec![
                member(&linked, "/b", true),
                member(&linked, "/native", false),
                member(&linked, "/a", true),
            ],
        });
        input.journal.push(JournalOffers {
            field: other.clone(),
            unavailable: 0,
            members: vec![member(&other, "/a", true)],
        });
        let (forward, missing, unavailable) = input.routes().unwrap();
        input.journal.reverse();
        for page in &mut input.journal {
            page.members.reverse();
        }
        assert_eq!(input.routes().unwrap().0, forward);
        assert_eq!((missing, unavailable, forward.len()), (0, 0, 3));
        let mut scoped = 0;
        for row in forward {
            let AccessMechanism::ArchetypeFeat {
                listing, evidence, ..
            } = row.mechanism
            else {
                panic!("not an archetype listing")
            };
            if listing.additional && evidence.field == linked {
                scoped += 1;
                assert_eq!(
                    listing.exception,
                    Some(AuthoredPrerequisiteRule::Waive(Clause::Muse(muse.clone())))
                );
                assert_eq!(evidence.path, "/a");
                assert_eq!(listing.supporting, [member(&linked, "/b", true).evidence]);
                assert_eq!(listing.exceptions, ["/references/1"]);
            } else {
                assert_eq!(listing.exception, None);
                assert!(listing.supporting.is_empty());
            }
        }
        assert_eq!(scoped, 1);
    }
}
