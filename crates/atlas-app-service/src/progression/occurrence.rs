use super::ProgressionAccessKind;
use atlas_app_model::{
    ProgressionAccessMechanismView as Mechanism, ProgressionAccessOccurrenceView as Occurrence,
    ProgressionAccessRole as Role, ProgressionRouteEvidenceKind as EvidenceKind,
    ProgressionRouteEvidenceView, ProgressionRouteLevelView as Level, ProgressionSelectorView,
};
use atlas_domain::RecordKey;
use atlas_record::{progression::access::AccessMechanism, source_content::SourceContentLocator};
use atlas_search::{AtlasRetrievalService, IndexedFeatAccess};

/// Add all matching native pools to the selected routes, in one lookup per page.
/// A direct ancestry destination has no matching feat memberships.
pub(super) fn describe_ancestry_access<'a>(
    retrieval: &AtlasRetrievalService,
    endpoints: impl Iterator<Item = (&'a mut Occurrence, &'a RecordKey)>,
) -> crate::AppServiceResult<()> {
    let targets = endpoints
        .filter(|(route, _)| {
            matches!(
                route.mechanism,
                Mechanism::Selectable {
                    selection: atlas_domain::AccessSelection::AdoptedAncestryFeat { .. },
                }
            )
        })
        .collect::<Vec<_>>();
    if targets.is_empty() {
        return Ok(());
    }
    let memberships = retrieval
        .ancestry_feat_memberships(&targets.iter().map(|(_, key)| *key).collect::<Vec<_>>())?;
    for (route, target) in targets {
        if let Some(traits) = memberships.get(target) {
            for key in traits {
                let label = retrieval.trait_label(key).unwrap_or(key);
                route.label.push_str(&format!(" · {label} feat pool"));
            }
        } else {
            route.label = "Ancestry choice".into();
        }
    }
    Ok(())
}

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
    let mut facts = vec![];
    let mut restrictions = vec![];
    if let Some(maximum) = maximum_feat_level {
        facts.push(format!("Choose a feat of level {maximum} or lower"));
    }
    for slug in excluded_traits {
        let fact = format!("Excludes feats with the {slug} trait");
        restrictions.push(fact.clone());
        facts.push(fact);
    }
    if let Some(atlas_domain::PrerequisiteLevel::HalfCharacterLevel { authored_text }) =
        effective_level
    {
        facts.push(authored_text.clone());
    }
    if *repeatable {
        facts.push("Can be selected more than once".into());
    }
    if matches!(
        option_tag,
        Some(atlas_domain::SelectedClassOption::BardMuse)
    ) {
        let fact = "Choose a muse through Bard Dedication to access its feats.";
        restrictions.push(fact.into());
        facts.push(fact.into());
    }
    Some(Box::new(ProgressionSelectorView {
        class: class.to_string(),
        dedication: dedication.to_string(),
        dedication_title: None,
        selector_level: *selector_level,
        maximum_feat_level: *maximum_feat_level,
        excluded_traits: excluded_traits.clone(),
        prerequisite_level: effective_level.clone(),
        repeatable: *repeatable,
        option_tag: *option_tag,
        facts,
        restrictions,
        authored_notes: notes.clone(),
        occurrence_id: occurrence_id.to_owned(),
        evidence: evidence_view(EvidenceKind::MulticlassSelector, locator, None),
    }))
}

/// The prepared selection address is the same whether a member is reached
/// through a named selector or through an individual qualified pool.
pub(super) fn selection(
    source: &SourceContentLocator,
    mechanism: &AccessMechanism,
    member: &RecordKey,
    level: Option<u8>,
) -> crate::AppServiceResult<Option<Occurrence>> {
    let AccessMechanism::Selectable { pool, .. } = mechanism else {
        return Ok(None);
    };
    let invalid = || crate::AppServiceError::invalid_request("This selection is unavailable.");
    let name = serde_json::to_value(pool).map_err(|_| invalid())?;
    let access = IndexedFeatAccess {
        occurrence_id: format!("choice:{}", name.as_str().ok_or_else(invalid)?),
        fact: atlas_record::progression::access::FeatAccess {
            source: source.clone(),
            target: member.clone(),
            mechanism: mechanism.clone(),
        },
    };
    Ok(explicit(&access, member, level))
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
        AccessMechanism::Selectable {
            level,
            selection,
            witnesses,
            offered,
            ..
        } => {
            let mut evidence = vec![evidence_view(EvidenceKind::Selection, locator, None)];
            for field in witnesses {
                let mut source = locator.clone();
                source.field.clone_from(field);
                evidence.push(evidence_view(EvidenceKind::Selection, &source, None));
            }
            return Some((
                Mechanism::Selectable {
                    selection: *selection,
                },
                offered.then_some(Level::Offered { level: *level }),
                evidence,
            ));
        }
        AccessMechanism::ArchetypeFeat {
            level,
            skill,
            evidence,
            listing,
            ..
        } => {
            let evidence = std::iter::once(evidence)
                .chain(&listing.supporting)
                .map(|citation| {
                    evidence_view(
                        EvidenceKind::ArchetypeListing,
                        &citation.field,
                        Some(&citation.path),
                    )
                })
                .collect();
            return Some((
                Mechanism::ArchetypeFeat { skill_feat: *skill },
                Some(Level::Offered { level: *level }),
                evidence,
            ));
        }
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

pub(super) fn occurrence_id(provider: &str, target: &str, identity: &str) -> String {
    format!(
        "{}:{provider}{}:{target}{identity}",
        provider.len(),
        target.len()
    )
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
    let id = self::occurrence_id(&provider, &target, occurrence_id);
    let (kind, label) = match &mechanism {
        Mechanism::BuildChoice { .. } => (Role::Offer, "Potential choice"),
        Mechanism::ClassFeat {} => (Role::Offer, "Class feat"),
        Mechanism::ArchetypeFeat {
            skill_feat: true, ..
        } => (Role::Offer, "Skill feat"),
        Mechanism::ArchetypeFeat { .. } => (Role::Offer, "Archetype feat"),
        Mechanism::ClassChoice { .. } => (Role::Offer, "Class choice"),
        Mechanism::ClassArchetypeChoice { .. } => (Role::Offer, "Class archetype"),
        Mechanism::RequiredDedication { .. } => (Role::RequiredDedication, "Required dedication"),
        Mechanism::MulticlassFeat { .. } => (Role::Offer, "Multiclass feat"),
        Mechanism::Selectable {
            selection: atlas_domain::AccessSelection::AdoptedAncestryFeat { .. },
        } => (Role::Offer, "Conditional access"),
        Mechanism::Selectable { .. } => (Role::Offer, "Potential choice"),
        Mechanism::AncestryFeat { .. } => (Role::Offer, "Ancestry feat"),
        Mechanism::ScheduledGrant { .. } => (Role::Grant, "Scheduled grant"),
        Mechanism::FixedGrant { .. } => (Role::Grant, "Granted by dedication"),
        Mechanism::DeclaredGrant { .. } => (Role::DeclaredGrant, "Declared grant"),
    };
    Occurrence {
        section_heading: None,
        id,
        kind,
        label: label.into(),
        notes: Vec::new(),
        provider,
        target,
        printed_level,
        route_level,
        award: None,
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
    pool: Option<&str>,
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
            pool: pool.map(str::to_owned),
            trait_key: feat.trait_key.clone(),
        },
        Some(Level::Printed {}),
        evidence,
    )
}
