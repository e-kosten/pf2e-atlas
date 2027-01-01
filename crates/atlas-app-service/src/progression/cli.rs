//! CLI visits reuse the same checked page and path readers as browser actions.
use super::{
    AppServiceResult, AtlasAppService, ReadExecutionContext, collections, paths, workspace,
};
use atlas_app_model::{
    ProgressionAccessEntryView, ProgressionInputEdit, ProgressionLinkRole, ProgressionLinkView,
    ProgressionPathContextView, ProgressionSubject, ProgressionSubjectRead,
    ProgressionSubjectRequest, ProgressionSubjectResponse, ProgressionSubjectResult,
};
use std::collections::BTreeMap;

impl AtlasAppService {
    /// A dependent spell decision takes precedence over opening the member.
    /// An ambiguous page cannot supply a replayable member action.
    pub fn next_spell_action(entry: &ProgressionAccessEntryView) -> Option<&ProgressionLinkView> {
        let mut choices = entry
            .facts
            .iter()
            .filter(|link| link.step.as_ref().is_some_and(|step| step.spell_source));
        if let Some(choice) = choices.next() {
            return (choices.next().is_none()
                && choice.role == ProgressionLinkRole::Decision
                && choice.visit_scope.is_some()
                && matches!(choice.subject, ProgressionSubject::Choice { .. }))
            .then_some(choice);
        }
        let [action] = entry.actions.as_slice() else {
            return None;
        };
        (action.role == ProgressionLinkRole::Decision
            && action.visit_scope.is_some()
            && matches!(&action.subject, ProgressionSubject::Record { record_key }
                if record_key == &entry.navigation.record_key))
        .then_some(action)
    }

    pub fn progression_spell_options(
        &self,
        mut request: ProgressionSubjectRequest,
        filters: BTreeMap<String, String>,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<ProgressionSubjectResponse> {
        if !filters.is_empty() {
            collections::spells::narrow(&mut request, filters)?;
        }
        self.progression_subject(request, execution)
    }

    pub fn progression_spell_path(
        &self,
        key: String,
        generation: String,
        edits: Vec<ProgressionInputEdit>,
        input_page: Option<(String, usize)>,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<Option<Box<ProgressionPathContextView>>> {
        self.with_retrieval(execution, move |retrieval| {
            workspace::check_generation(retrieval, &generation)?;
            let subject = ProgressionSubject::Record {
                record_key: key.clone(),
            };
            let read = match input_page {
                Some((input, offset)) => ProgressionSubjectRead::InputOptions {
                    subject,
                    input,
                    query: String::new(),
                    offset,
                },
                None => ProgressionSubjectRead::PathContext {
                    subject,
                    edit: None,
                },
            };
            let request = ProgressionSubjectRequest {
                key,
                artifact_generation: generation,
                visit_scope: None,
                read,
            };
            match paths::read_context(retrieval, &request, Some(&edits))? {
                Some(ProgressionSubjectResult::PathContext { context }) => Ok(Some(context)),
                None => Ok(None),
                _ => Err(super::choices::invalid()),
            }
        })
    }
}

#[test]
fn a_dependent_spell_decision_must_be_unambiguous_before_replaying_the_member() {
    let mut entry: ProgressionAccessEntryView = serde_json::from_value(serde_json::json!({
        "id":"mystery", "title":"Mystery", "context":[], "routes":[],
        "requirements":{"kind":"omitted"},
        "navigation":{"record_key":"mystery","embedded_path":[]},
        "actions":[{
            "role":"decision", "witness":"one", "title":"Mystery", "visit_scope":"selected",
            "subject":{"kind":"record","record_key":"mystery"}
        }],
        "facts":[{
            "role":"decision", "witness":"two", "title":"Deity", "visit_scope":"prior",
            "subject":{"kind":"choice","key":"deity"},
            "step":{"provider":"oracle","spell_source":true,"purpose":"choice","pool":"deities","offer":"oracle"}
        }]
    })).unwrap();
    let next = AtlasAppService::next_spell_action;
    assert_eq!(next(&entry), entry.facts.first());
    entry.facts.push(entry.facts[0].clone());
    assert!(next(&entry).is_none());
    entry.facts.pop();
    entry.facts[0].visit_scope = None;
    assert!(next(&entry).is_none());
    entry.facts.clear();
    assert_eq!(next(&entry), entry.actions.first());
    entry.navigation.record_key = "another".into();
    assert!(next(&entry).is_none());
}
