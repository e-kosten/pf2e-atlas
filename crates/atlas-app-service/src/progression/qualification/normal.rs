//! Additional, sourced facts for normal entry. Only selected native offers can
//! establish prerequisites. A prior companion grant is always context.
use super::*;
use atlas_app_model::{
    ClassFeatureKind, ProgressionAccessRole, ProgressionEntryEvidenceKind as Kind,
    ProgressionEntryEvidenceView as Evidence, ProgressionRecordQualification,
    ProgressionRouteLevelView as Level,
};
use atlas_domain::CompanionCapability;
use atlas_record::{
    progression::{
        access::{feat_facts, fixed_class_feature},
        class_sources::CLASSES,
        companions::{CompanionEvidence, catalogs},
        starting_class_skills,
    },
    source_record::SourceNodeView,
};

#[derive(Default)]
pub(super) struct Entry(BTreeMap<RecordKey, Vec<Support>>);

struct Support {
    fact: Established,
    level: u8,
    location: SourceContentLocator,
}

enum Established {
    Feature {
        key: RecordKey,
        name: String,
    },
    Training(ProficiencySubject),
    EarlierGrant {
        key: RecordKey,
        name: String,
        capability: CompanionCapability,
    },
}

#[derive(Default)]
struct Needs {
    features: BTreeSet<RecordKey>,
    training: bool,
    companions: BTreeMap<RecordKey, CompanionCapability>,
}

fn offer_level(route: &Occurrence) -> Option<u8> {
    if route.kind != ProgressionAccessRole::Offer || route.provider == route.target {
        return None;
    }
    match (&route.mechanism, route.route_level?) {
        (Mechanism::ClassFeat {}, Level::Printed {}) => route.printed_level,
        (Mechanism::ArchetypeFeat { .. }, Level::Offered { level }) => Some(level),
        _ => None,
    }
}

impl Needs {
    fn collect(&mut self, node: &Requirement, native: bool) -> AppServiceResult<()> {
        match &node.body {
            Fact::Record {
                record_key,
                qualification: ProgressionRecordQualification::Plain,
            } if native => {
                if let Ok(key) = RecordKey::parse(record_key)
                    && key.pack().as_str() == "classfeatures"
                {
                    self.features.insert(key);
                }
            }
            Fact::Proficiency {
                subject: ProficiencySubject::Skill { .. },
                minimum: ProficiencyRank::Trained,
                ..
            } if native => self.training = true,
            Fact::Companion { capability } => {
                for key in catalogs().map_err(invalid_artifact)?[capability].direct_providers() {
                    self.companions.insert(key.clone(), *capability);
                }
            }
            _ => {
                for child in node.children() {
                    self.collect(child, native)?;
                }
            }
        }
        Ok(())
    }

    fn relevant(&self, key: &RecordKey) -> bool {
        self.features.contains(key) || self.companions.contains_key(key)
    }
}

impl Entry {
    pub(super) fn load(
        retrieval: &AtlasRetrievalService,
        page: &SelectedPage<'_>,
        endpoints: &[(&mut Occurrence, RecordKey, RecordKey)],
    ) -> AppServiceResult<Self> {
        let mut needs = BTreeMap::<RecordKey, Needs>::new();
        for (route, provider, target) in endpoints {
            if !matches!(offer_level(route), Some(1..)) {
                continue;
            }
            let native = matches!(route.mechanism, Mechanism::ClassFeat {});
            for node in page.requirements(target) {
                needs
                    .entry(provider.clone())
                    .or_default()
                    .collect(node, native)?;
            }
        }
        let classes = needs
            .iter()
            .filter(|(key, need)| {
                key.pack().as_str() == "classes"
                    && CLASSES.iter().any(|c| c.id == key.id().as_str())
                    && (need.training || !need.features.is_empty() || !need.companions.is_empty())
            })
            .map(|(key, _)| key.clone())
            .collect::<Vec<_>>();
        let schedules = retrieval.checked_class_schedules(&classes)?;
        let mut keys = needs
            .iter()
            .filter(|(key, need)| {
                key.pack().as_str() == "feats-srd" && need.companions.contains_key(key)
            })
            .map(|(key, _)| key.clone())
            .collect::<BTreeSet<_>>();
        // A returned schedule also verifies the class source hash for its
        // starting skills. Never use a class with no admitted schedule.
        let mut verified = BTreeSet::new();
        let mut slots = BTreeMap::new();
        for slot in schedules.iter() {
            let provider = &slot.evidence.record;
            let need = &needs[provider];
            if need.training {
                verified.insert(provider.clone());
                keys.insert(provider.clone());
            }
            if need.relevant(&slot.target) {
                keys.insert(slot.target.clone());
                slots
                    .entry((provider, &slot.target))
                    .and_modify(|v| *v = None)
                    .or_insert(Some(slot));
            }
        }
        let mut sources = BTreeMap::new();
        for batch in keys.into_iter().collect::<Vec<_>>().chunks(256) {
            sources.extend(retrieval.progression_grant_sources(batch)?);
        }
        let mut entry = Entry::default();
        for provider in verified {
            if let Some(source) = sources.get(&provider) {
                entry.training(source);
            }
        }
        for ((provider, target), slot) in slots {
            if let Some(slot) = slot
                && let Some(level @ 1..) = slot.level
                && let Some(source) = sources.get(target)
                && let Some(class) = CLASSES.iter().find(|c| c.id == provider.id().as_str())
                && let Some(name) = fixed_class_feature(source, level)
                && crate::presentation::class_reader::advancement_feature_kind(class.slug, name)
                    == ClassFeatureKind::ListedFeature
            {
                let facts = entry.0.entry(provider.clone()).or_default();
                if needs[provider].features.contains(target) {
                    facts.push(Support {
                        fact: Established::Feature {
                            key: target.clone(),
                            name: name.to_owned(),
                        },
                        level,
                        location: slot.evidence.clone(),
                    });
                }
                if let Some(grant) =
                    needs[provider].prior_grant(source, level, slot.evidence.clone())
                {
                    facts.push(grant);
                }
            }
        }
        for (provider, need) in &needs {
            if provider.pack().as_str() == "feats-srd"
                && let Some(source) = sources.get(provider)
                && let Some((level @ 1.., _, true, _)) = feat_facts(source)
                && let Some(grant) = need.prior_grant(
                    source,
                    level,
                    SourceContentLocator {
                        record: provider.clone(),
                        owners: vec![],
                        field: "/system/description/value".into(),
                    },
                )
            {
                entry.0.entry(provider.clone()).or_default().push(grant);
            }
        }
        Ok(entry)
    }

    fn training(&mut self, source: &SourceBackedRecord) {
        for grant in starting_class_skills(source) {
            self.0
                .entry(source.key().clone())
                .or_default()
                .push(Support {
                    fact: Established::Training(grant.subject),
                    level: 1,
                    location: SourceContentLocator {
                        record: source.key().clone(),
                        owners: vec![],
                        field: grant.field,
                    },
                });
        }
    }

    pub(super) fn apply(
        &self,
        retrieval: &AtlasRetrievalService,
        provider: &RecordKey,
        route: &Occurrence,
        result: &mut ProgressionRouteQualificationView,
    ) {
        let (Some(level), Some(facts)) = (offer_level(route), self.0.get(provider)) else {
            return;
        };
        let independent = result.route_requirements.applicable();
        if independent.is_empty()
            || result.normal_entry.is_some()
            || !matches!(
                result.prerequisite_policy,
                Policy::Applies | Policy::Adjusted
            )
        {
            return;
        }
        let mut evidence = vec![];
        let normal = independent
            .iter()
            .filter_map(|node| {
                remaining(node, &mut |needed| {
                    let Some(fact) = facts.iter().find(|f| f.matches(needed, level)) else {
                        return false;
                    };
                    evidence.push(fact.evidence(retrieval, needed));
                    !matches!(fact.fact, Established::EarlierGrant { .. })
                })
            })
            .collect::<Vec<_>>();
        evidence.retain(|fact| {
            fact.kind != Kind::PriorCompanionGrant
                || normal.iter().any(|node| contains_path(node, &fact.path))
        });
        result.entry_evidence = evidence;
        if result
            .entry_evidence
            .iter()
            .any(|fact| fact.kind != Kind::PriorCompanionGrant)
        {
            result.normal_entry = Some(residual(result.prerequisite_policy, normal));
        }
    }
}

fn contains_path(node: &Requirement, path: &str) -> bool {
    node.path == path
        || node
            .children()
            .iter()
            .any(|child| contains_path(child, path))
}

impl Needs {
    fn prior_grant(
        &self,
        source: &SourceBackedRecord,
        level: u8,
        location: SourceContentLocator,
    ) -> Option<Support> {
        let capability = *self.companions.get(source.key())?;
        CompanionEvidence::from_record(source, std::iter::empty())?;
        let name = SourceNodeView::from(source.source())
            .name()
            .value()?
            .clone();
        Some(Support {
            fact: Established::EarlierGrant {
                key: source.key().clone(),
                name,
                capability,
            },
            level,
            location,
        })
    }
}

impl Support {
    fn matches(&self, node: &Requirement, offer: u8) -> bool {
        self.level > 0
            // Starting training is intrinsic to choosing the class. Scheduled
            // features and prior grants need a strictly earlier level.
            && (self.level < offer || (offer == 1 && matches!(self.fact, Established::Training(_))))
            && match (&self.fact, &node.body) {
                (
                    Established::Feature { key, .. },
                    Fact::Record {
                        record_key,
                        qualification: ProgressionRecordQualification::Plain,
                    },
                ) => key.to_string() == *record_key,
                (
                    Established::Training(skill),
                    Fact::Proficiency {
                        subject,
                        minimum: ProficiencyRank::Trained,
                        ..
                    },
                ) => skill == subject,
                (
                    Established::EarlierGrant { capability, .. },
                    Fact::Companion { capability: needed },
                ) => capability == needed,
                _ => false,
            }
    }

    fn evidence(&self, retrieval: &AtlasRetrievalService, node: &Requirement) -> Evidence {
        let level = self.level;
        let (kind, key, label) = match &self.fact {
            Established::Feature { key, name } => (
                Kind::ScheduledFeature,
                key,
                format!("{name} at level {level}"),
            ),
            Established::Training(_) => (
                Kind::StartingSkill,
                &self.location.record,
                format!("{} at level {level}", node.label),
            ),
            Established::EarlierGrant { key, name, .. } => (
                Kind::PriorCompanionGrant,
                key,
                format!("{name} can grant {} at level {level}", node.label),
            ),
        };
        Evidence {
            path: node.path.clone(),
            kind,
            level,
            label,
            source: crate::projection::content_location(self.location.clone()),
            support: super::super::navigation(key, retrieval),
        }
    }
}

#[cfg(test)]
mod tests;
