use super::ProgressionAccessKind;
use atlas_app_model::{
    ProgressionAccessMechanismView as Mechanism, ProgressionAccessOccurrenceView as Occurrence,
    ProgressionAccessRole as Role, ProgressionPrerequisiteLevelView,
    ProgressionRouteEvidenceKind as EvidenceKind, ProgressionRouteEvidenceView,
    ProgressionRouteLevelView as Level, ProgressionSelectorView,
};
use atlas_domain::RecordKey;
use atlas_record::{progression::access::AccessMechanism, source_content::SourceContentLocator};
use atlas_search::{AtlasRetrievalService, IndexedFeatAccess};

pub(super) fn indexed_selector(route: &IndexedFeatAccess) -> Option<Box<ProgressionSelectorView>> {
    selector(
        &route.fact.mechanism,
        &route.fact.target,
        &route.fact.source,
        &route.occurrence_id,
    )
}

fn selector(
    mechanism: &AccessMechanism,
    class: &RecordKey,
    locator: &SourceContentLocator,
    occurrence_id: &str,
) -> Option<Box<ProgressionSelectorView>> {
    let AccessMechanism::MulticlassPool {
        dedication,
        selector_level,
        maximum_feat_level,
        excluded_traits,
        effective_level,
        repeatable,
        option_tag,
        notes,
    } = mechanism
    else {
        return None;
    };
    Some(Box::new(ProgressionSelectorView {
        class: class.to_string(),
        dedication: dedication.to_string(),
        dedication_title: None,
        selector_level: *selector_level,
        maximum_feat_level: *maximum_feat_level,
        excluded_traits: excluded_traits.clone(),
        // The checked selector reader populates this field only for its verified
        // half-character-level prerequisite template.
        prerequisite_level: effective_level.as_ref().map(|text| {
            ProgressionPrerequisiteLevelView::HalfCharacterLevel {
                authored_text: text.clone(),
            }
        }),
        repeatable: *repeatable,
        requires_bard_muse: option_tag.as_deref() == Some("bard-muse"),
        authored_notes: notes.clone(),
        occurrence_id: occurrence_id.to_owned(),
        evidence: evidence_view(EvidenceKind::MulticlassSelector, locator, None),
    }))
}

pub(super) fn explicit(
    route: &IndexedFeatAccess,
    target: &RecordKey,
    printed_level: Option<u8>,
) -> Option<Occurrence> {
    let source = &route.fact.source;
    let (mechanism, route_level, evidence) = explicit_facts(
        &route.fact.mechanism,
        source,
        &route.fact.target,
        &route.occurrence_id,
    )?;
    let mut result = occurrence(
        &source.record,
        target,
        &route.occurrence_id,
        printed_level,
        mechanism,
        route_level,
        evidence,
    );
    result.notes = super::access::access_notes(&route.fact.mechanism);
    Some(result)
}

type Facts = (Mechanism, Option<Level>, Vec<ProgressionRouteEvidenceView>);

fn explicit_facts(
    mechanism: &AccessMechanism,
    locator: &SourceContentLocator,
    authored_target: &RecordKey,
    occurrence_id: &str,
) -> Option<Facts> {
    let (mechanism, route_level, evidence) = match mechanism {
        AccessMechanism::Selectable { level, pool } => {
            use atlas_app_model::ProgressionSelectionView as Selection;
            use atlas_record::progression::access::selectable::Pool::*;
            let selection = match pool {
                GeneralTraining => Selection::GeneralFeat {
                    level: pool.maximum_level()?,
                    distinct_on_repeat: true,
                },
                NaturalAmbition => Selection::OwnClassFeat {
                    level: pool.maximum_level()?,
                },
                AncestralParagon => Selection::ApplicableAncestryFeat {
                    level: pool.maximum_level()?,
                },
                AdoptedAncestry => Selection::AdoptedAncestryFeat {
                    requires_gm_ruling: true,
                },
                ElfAtavism => Selection::ElfHeritage {
                    requires_existing_features: true,
                },
                Multitalented => Selection::MulticlassDedication {
                    level: pool.maximum_level()?,
                    waive_prior_archetype_lock: true,
                    waive_attributes_if_aiuvarin: true,
                },
                CombatFlexibility | ImprovedFlexibilityFirst | ImprovedFlexibilitySecond => {
                    Selection::DailyFighterFeat {
                        pick: if *pool == ImprovedFlexibilitySecond {
                            2
                        } else {
                            1
                        },
                        maximum_level: pool.maximum_level()?,
                        may_use_first_pick: *pool == ImprovedFlexibilitySecond,
                        expires_at_next_daily_preparations: true,
                    }
                }
            };
            let mut evidence = vec![evidence_view(EvidenceKind::Selection, locator, None)];
            let mut add = |field: &str| {
                let mut source = locator.clone();
                source.field = field.into();
                evidence.push(evidence_view(EvidenceKind::Selection, &source, None));
            };
            if locator.field != "/system/description/value" {
                add("/system/description/value");
                if *pool == AdoptedAncestry {
                    add("/system/rules/1");
                    add("/system/rules/2");
                } else {
                    add("/system/rules/1/uuid");
                }
            }
            return Some((
                Mechanism::Selectable { selection },
                Some(if *pool == AdoptedAncestry {
                    Level::Printed {}
                } else {
                    Level::Offered { level: *level }
                }),
                evidence,
            ));
        }
        AccessMechanism::ArchetypeFeat {
            level,
            skill,
            evidence,
            ..
        } => (
            Mechanism::ArchetypeFeat { skill_feat: *skill },
            Some(Level::Offered { level: *level }),
            evidence_view(
                EvidenceKind::ArchetypeListing,
                &evidence.field,
                Some(&evidence.path),
            ),
        ),
        AccessMechanism::ClassOption { level } => (
            Mechanism::ClassChoice {},
            Some(Level::Offered { level: *level }),
            evidence_view(EvidenceKind::ClassChoice, locator, None),
        ),
        AccessMechanism::ClassArchetypeEntry {
            level, evidence, ..
        } => (
            Mechanism::ClassArchetypeChoice {},
            Some(Level::Offered { level: *level }),
            evidence_view(
                EvidenceKind::ClassArchetypeRule,
                &evidence.field,
                Some(&evidence.path),
            ),
        ),
        AccessMechanism::ClassArchetypeDedication {
            level, evidence, ..
        } => (
            Mechanism::RequiredDedication {},
            Some(Level::Required { level: *level }),
            evidence_view(
                EvidenceKind::ClassArchetypeRule,
                &evidence.field,
                Some(&evidence.path),
            ),
        ),
        AccessMechanism::MulticlassPool { .. } => (
            Mechanism::MulticlassFeat {
                selector: selector(mechanism, authored_target, locator, occurrence_id)?,
            },
            None,
            evidence_view(EvidenceKind::MulticlassSelector, locator, None),
        ),
    };
    Some((mechanism, route_level, vec![evidence]))
}

pub(super) fn indexed_facts(
    kind: ProgressionAccessKind,
    authored: Option<&AccessMechanism>,
    locator: Option<&SourceContentLocator>,
    authored_target: &RecordKey,
    level: Option<u8>,
    ancestry_trait: Option<&str>,
    occurrence_id: &str,
) -> Option<Facts> {
    if let Some(authored) = authored {
        return explicit_facts(authored, locator?, authored_target, occurrence_id);
    }
    let granted = || level.map(|level| Level::Granted { level });
    let (mechanism, route_level) = match kind {
        ProgressionAccessKind::ClassFeat => (Mechanism::ClassFeat {}, Some(Level::Printed {})),
        ProgressionAccessKind::AncestryFeat => (
            Mechanism::AncestryFeat {
                pool: None,
                trait_key: ancestry_trait?.to_owned(),
            },
            Some(Level::Printed {}),
        ),
        ProgressionAccessKind::ScheduledGrant => (Mechanism::ScheduledGrant {}, granted()),
        ProgressionAccessKind::FixedGrant => (Mechanism::FixedGrant {}, granted()),
        _ => return None,
    };
    let role = if kind == ProgressionAccessKind::AncestryFeat {
        EvidenceKind::AncestryPool
    } else {
        EvidenceKind::Grant
    };
    Some((
        mechanism,
        route_level,
        locator
            .map(|locator| evidence_view(role, locator, None))
            .into_iter()
            .collect(),
    ))
}

pub(super) fn evidence_view(
    kind: EvidenceKind,
    location: &SourceContentLocator,
    occurrence: Option<&str>,
) -> ProgressionRouteEvidenceView {
    ProgressionRouteEvidenceView {
        navigation: None,
        kind,
        location: crate::projection::content_location(location.clone()),
        occurrence: occurrence.map(str::to_owned),
    }
}

pub(super) fn occurrence(
    provider: &RecordKey,
    target: &RecordKey,
    occurrence_id: &str,
    printed_level: Option<u8>,
    mechanism: Mechanism,
    route_level: Option<Level>,
    evidence: impl IntoIterator<Item = ProgressionRouteEvidenceView>,
) -> Occurrence {
    let provider = provider.to_string();
    let target = target.to_string();
    let id = format!(
        "{}:{provider}{}:{target}{occurrence_id}",
        provider.len(),
        target.len()
    );
    let (kind, label) = match &mechanism {
        Mechanism::ClassFeat {} => (Role::Offer, "Class feat"),
        Mechanism::ArchetypeFeat {
            skill_feat: true, ..
        } => (Role::Offer, "Skill feat"),
        Mechanism::ArchetypeFeat { .. } => (Role::Offer, "Archetype feat"),
        Mechanism::ClassChoice { .. } => (Role::Offer, "Class choice"),
        Mechanism::ClassArchetypeChoice { .. } => (Role::Offer, "Class archetype"),
        Mechanism::RequiredDedication { .. } => (Role::RequiredDedication, "Required dedication"),
        Mechanism::MulticlassFeat { .. } => (Role::Offer, "Multiclass feat"),
        Mechanism::Selectable { .. } => (Role::Offer, "Potential choice"),
        Mechanism::AncestryFeat { .. } => (Role::Offer, "Ancestry feat"),
        Mechanism::ScheduledGrant { .. } => (Role::Grant, "Scheduled grant"),
        Mechanism::FixedGrant { .. } => (Role::Grant, "Granted by dedication"),
        Mechanism::DeclaredGrant { .. } => (Role::DeclaredGrant, "Declared grant"),
    };
    Occurrence {
        id,
        kind,
        label: label.into(),
        notes: Vec::new(),
        provider,
        target,
        printed_level,
        route_level,
        grant_choices: Vec::new(),
        allow_duplicate: None,
        mechanism,
        evidence: evidence.into_iter().collect(),
        qualification: None,
    }
}

/// Attach only destinations supported by this read. Rule declarations and
/// schedule slots open their containing record, authored offers their passage.
pub(super) fn hydrate(
    route: &mut Occurrence,
    retrieval: &AtlasRetrievalService,
    page: &super::page::SelectedPage<'_>,
) {
    for evidence in &mut route.evidence {
        let location = &evidence.location;
        let mut view = crate::definitions::record_navigation(
            location.record.clone(),
            location.owners.clone(),
            retrieval.source_fingerprint(),
        );
        if matches!(
            location.field.as_str(),
            "/system/description/value"
                | "/text/content"
                | "/system/ancestry/slug"
                | "/system/traits/value"
        ) {
            view.field = Some(location.field.clone());
        }
        if let Some(path) = &evidence.occurrence {
            view.passage = page.passage(location, path);
        }
        evidence.navigation = Some(Box::new(view));
    }
}

pub(super) fn heritage_feat(
    heritage: &RecordKey,
    target: &RecordKey,
    access: &atlas_record::progression::AncestryFeatAccess,
    printed_level: Option<u8>,
) -> Occurrence {
    occurrence(
        heritage,
        target,
        &format!("ancestry:{}", access.trait_key),
        printed_level,
        Mechanism::AncestryFeat {
            pool: None,
            trait_key: access.trait_key.clone(),
        },
        Some(Level::Printed {}),
        [evidence_view(
            EvidenceKind::AncestryPool,
            &access.locator,
            None,
        )],
    )
}

pub(super) fn native_ancestry(
    feat: &atlas_search::NativeAncestryFeat,
    heritage: &RecordKey,
) -> Occurrence {
    let evidence = [
        (heritage, "/system/ancestry/slug"),
        (&feat.target, "/system/traits/value"),
    ]
    .map(|(record, field)| {
        evidence_view(
            EvidenceKind::AncestryPool,
            &SourceContentLocator {
                record: record.clone(),
                field: field.into(),
                owners: Vec::new(),
            },
            None,
        )
    });
    occurrence(
        &feat.ancestry,
        &feat.target,
        "native-ancestry-feat",
        feat.level,
        Mechanism::AncestryFeat {
            pool: None,
            trait_key: feat.trait_key.clone(),
        },
        Some(Level::Printed {}),
        evidence,
    )
}
