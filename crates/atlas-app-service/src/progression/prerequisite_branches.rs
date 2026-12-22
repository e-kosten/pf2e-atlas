//! Evidence for presentation of a record's direct prerequisites. A branch
//! belongs to the record it describes, independently of where it is opened.
use super::{AppServiceResult, AtlasRetrievalService, RecordKey, RequirementProjection};
use atlas_app_model::{
    ProgressionPrerequisiteBranchView, ProgressionRecordQualification,
    ProgressionRequirementBody as Body, ProgressionRequirementView as Requirement,
    ProgressionResult,
};
use std::collections::BTreeSet;

// Keep the author’s grouping intact. In particular a leaf beneath an
// alternative cannot establish a fact for a sibling.
fn mandatory(tree: &mut [Requirement]) -> &mut [Requirement] {
    let leaves = match tree {
        [
            Requirement {
                body: Body::AllOf { children },
                ..
            },
        ] => children.as_mut_slice(),
        [leaf] => std::slice::from_mut(leaf),
        _ => return &mut [],
    };
    if leaves
        .iter()
        .any(|leaf| matches!(leaf.body, Body::AllOf { .. } | Body::AnyOf { .. }))
    {
        return &mut [];
    }
    let mut unique = BTreeSet::new();
    for leaf in leaves.iter_mut() {
        if leaf.link_suffix.is_some() {
            continue;
        }
        let identity = match &leaf.body {
            Body::Record {
                record_key,
                qualification: ProgressionRecordQualification::Plain,
            } if leaf
                .navigation
                .as_ref()
                .is_some_and(|nav| nav.record_key == *record_key)
                && leaf.subject_key.is_none() =>
            {
                record_key
            }
            Body::Proficiency { .. }
            | Body::DistinctSkills { .. }
            | Body::AttributeMinimum { .. }
                if leaf.navigation.is_none() =>
            {
                let Some(key) = &leaf.subject_key else {
                    continue;
                };
                key
            }
            _ => continue,
        };
        if !unique.insert(identity.clone()) {
            // Identical witnesses with separate source paths stay separate.
            for item in leaves.iter_mut() {
                item.shareable = false;
            }
            return &mut [];
        }
        leaf.shareable = true;
    }
    leaves
}

pub(super) fn project(
    retrieval: &AtlasRetrievalService,
    owner: &RecordKey,
    result: &mut ProgressionResult,
) -> AppServiceResult<Vec<ProgressionPrerequisiteBranchView>> {
    let tree = match result {
        ProgressionResult::Overview(overview) => &mut overview.prerequisites,
        ProgressionResult::Prerequisites { prerequisites }
        | ProgressionResult::GraphRoot { prerequisites, .. } => prerequisites,
        _ => return Ok(Vec::new()),
    };
    let keys: Vec<_> = mandatory(tree)
        .iter()
        .filter(|leaf| leaf.shareable && leaf.has_prerequisites)
        .filter_map(|leaf| RecordKey::parse(&leaf.navigation.as_ref()?.record_key).ok())
        .filter(|key| key != owner)
        .collect();
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    // One batch of already-indexed trees. Do not call project on the results.
    let projection = RequirementProjection::load(retrieval, &keys)?;
    Ok(keys
        .into_iter()
        .filter_map(|key| {
            let (mut prerequisites, _) = projection.tree(&key);
            let leaves = mandatory(&mut prerequisites);
            if !leaves.iter().any(|leaf| leaf.shareable) {
                return None;
            }
            Some(ProgressionPrerequisiteBranchView {
                record_key: key.to_string(),
                prerequisites,
            })
        })
        .collect())
}
