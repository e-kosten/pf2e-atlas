use super::ProgressionAccessKind;
use atlas_app_model::{
    ProgressionAccessMechanismView as Mechanism, ProgressionAccessOccurrenceView as Occurrence,
    ProgressionAccessRole as Role, ProgressionPrerequisiteLevelView,
    ProgressionRouteEvidenceKind as EvidenceKind, ProgressionRouteEvidenceView,
    ProgressionSelectorView,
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
        selector_level: *selector_level,
        maximum_feat_level: *maximum_feat_level,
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
    let (mechanism, evidence) = explicit_facts(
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
        [evidence],
    );
    result.notes = super::access::access_notes(&route.fact.mechanism);
    Some(result)
}

fn explicit_facts(
    mechanism: &AccessMechanism,
    locator: &SourceContentLocator,
    authored_target: &RecordKey,
    occurrence_id: &str,
) -> Option<(Mechanism, ProgressionRouteEvidenceView)> {
    let result = match mechanism {
        AccessMechanism::ArchetypeFeat {
            level,
            skill,
            evidence,
            ..
        } => (
            Mechanism::ArchetypeFeat {
                offered_level: *level,
                skill_feat: *skill,
            },
            evidence_view(
                EvidenceKind::ArchetypeListing,
                &evidence.field,
                Some(&evidence.path),
            ),
        ),
        AccessMechanism::ClassOption { level } => (
            Mechanism::ClassChoice {
                offered_level: *level,
            },
            evidence_view(EvidenceKind::ClassChoice, locator, None),
        ),
        AccessMechanism::ClassArchetypeEntry {
            level, evidence, ..
        } => (
            Mechanism::ClassArchetypeChoice {
                offered_level: *level,
            },
            evidence_view(
                EvidenceKind::ClassArchetypeRule,
                &evidence.field,
                Some(&evidence.path),
            ),
        ),
        AccessMechanism::ClassArchetypeDedication {
            level, evidence, ..
        } => (
            Mechanism::RequiredDedication { level: *level },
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
            evidence_view(EvidenceKind::MulticlassSelector, locator, None),
        ),
    };
    Some(result)
}

pub(super) fn indexed_facts(
    kind: ProgressionAccessKind,
    authored: Option<&AccessMechanism>,
    locator: Option<&SourceContentLocator>,
    authored_target: &RecordKey,
    level: Option<u8>,
    ancestry_trait: Option<&str>,
    occurrence_id: &str,
) -> Option<(Mechanism, Vec<ProgressionRouteEvidenceView>)> {
    if let Some(authored) = authored {
        let (facts, evidence) = explicit_facts(authored, locator?, authored_target, occurrence_id)?;
        return Some((facts, vec![evidence]));
    }
    let facts = match kind {
        ProgressionAccessKind::ClassFeat => Mechanism::ClassFeat {},
        ProgressionAccessKind::AncestryFeat => Mechanism::AncestryFeat {
            pool: None,
            trait_key: ancestry_trait?.to_owned(),
        },
        ProgressionAccessKind::ScheduledGrant => Mechanism::ScheduledGrant {
            granted_level: level,
        },
        ProgressionAccessKind::FixedGrant => Mechanism::FixedGrant {
            granted_level: level,
        },
        _ => return None,
    };
    let role = if kind == ProgressionAccessKind::AncestryFeat {
        EvidenceKind::AncestryPool
    } else {
        EvidenceKind::Grant
    };
    Some((
        facts,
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
        [evidence_view(
            EvidenceKind::AncestryPool,
            &access.locator,
            None,
        )],
    )
}

pub(super) fn native_ancestry(
    ancestry: &RecordKey,
    feat: &RecordKey,
    trait_key: &str,
    printed_level: Option<u8>,
) -> Occurrence {
    let evidence = [
        (ancestry, "/system/ancestry/slug"),
        (feat, "/system/traits/value"),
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
        ancestry,
        feat,
        "native-ancestry-feat",
        printed_level,
        Mechanism::AncestryFeat {
            pool: None,
            trait_key: trait_key.into(),
        },
        evidence,
    )
}
