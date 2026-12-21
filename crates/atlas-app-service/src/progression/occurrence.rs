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
    let mut facts = vec![];
    if let Some(maximum) = maximum_feat_level {
        facts.push(format!("Choose a feat of level {maximum} or lower"));
    }
    for slug in excluded_traits {
        facts.push(format!("Excludes feats with the {slug} trait"));
    }
    let prerequisite_level = effective_level.as_ref().map(|policy| match policy {
        atlas_record::progression::access::PrerequisiteLevel::HalfCharacterLevel {
            authored_text,
        } => {
            facts.push(authored_text.clone());
            ProgressionPrerequisiteLevelView::HalfCharacterLevel {
                authored_text: authored_text.clone(),
            }
        }
    });
    if *repeatable {
        facts.push("Can be selected more than once".into());
    }
    if matches!(
        option_tag,
        Some(atlas_domain::SelectedClassOption::BardMuse)
    ) {
        facts.push("Choose a muse through Bard Dedication to access its feats.".into());
    }
    Some(Box::new(ProgressionSelectorView {
        class: class.to_string(),
        dedication: dedication.to_string(),
        selector_level: *selector_level,
        maximum_feat_level: *maximum_feat_level,
        excluded_traits: excluded_traits.clone(),
        prerequisite_level,
        repeatable: *repeatable,
        option_tag: *option_tag,
        facts,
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
        AccessMechanism::Selectable { level, terms, .. } => {
            use atlas_app_model::ProgressionSelectionView as Selection;
            use atlas_record::progression::access::selectable::SelectionRestrictions as R;
            let selection = match terms.restrictions {
                R::General { distinct_on_repeat } => Selection::GeneralFeat {
                    level: terms.maximum?,
                    distinct_on_repeat,
                },
                R::OwnClass => Selection::OwnClassFeat {
                    level: terms.maximum?,
                },
                R::Ancestry => Selection::ApplicableAncestryFeat {
                    level: terms.maximum?,
                },
                R::Adopted { requires_gm_ruling } => {
                    Selection::AdoptedAncestryFeat { requires_gm_ruling }
                }
                R::Elf {
                    requires_existing_features,
                } => Selection::ElfHeritage {
                    requires_existing_features,
                },
                R::Dedication {
                    waive_prior_archetype_lock,
                    waive_attributes_if_aiuvarin,
                } => Selection::MulticlassDedication {
                    level: terms.maximum?,
                    waive_prior_archetype_lock,
                    waive_attributes_if_aiuvarin,
                },
                R::Daily {
                    pick,
                    may_use_first_pick,
                    expires_at_next_daily_preparations,
                } => Selection::DailyFighterFeat {
                    pick,
                    maximum_level: terms.maximum?,
                    may_use_first_pick,
                    expires_at_next_daily_preparations,
                },
            };
            let mut evidence = vec![evidence_view(EvidenceKind::Selection, locator, None)];
            for field in &terms.witnesses {
                let mut source = locator.clone();
                source.field.clone_from(field);
                evidence.push(evidence_view(EvidenceKind::Selection, &source, None));
            }
            return Some((
                Mechanism::Selectable { selection },
                Some(if terms.offered {
                    Level::Offered { level: *level }
                } else {
                    Level::Printed {}
                }),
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
