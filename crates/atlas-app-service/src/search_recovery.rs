use atlas_app_model::{SearchRecoveryAction, SearchRecoveryView};
use atlas_search::{JournalPageSearch, SearchRecovery, SearchRecoveryRequest};

use crate::{AppServiceResult, AtlasAppService, ReadExecutionContext};

impl AtlasAppService {
    pub fn search_recovery(
        &self,
        request: atlas_app_model::SearchRecoveryRequest,
        execution: &ReadExecutionContext,
    ) -> AppServiceResult<SearchRecoveryView> {
        let vocabulary = self.search_recovery_vocabulary.clone();
        let cancellation = execution.clone();
        self.with_retrieval(execution, move |retrieval| {
            let generation = retrieval.artifact_generation()?;
            crate::connection_scope::check_generation(
                Some(&request.expected_artifact_generation),
                &generation,
            )?;
            let journal_pages = if !request.include_journal_pages {
                JournalPageSearch::Disabled
            } else if request
                .filter
                .as_ref()
                .is_some_and(crate::search_toolbar::journal_only_kind_scope)
            {
                JournalPageSearch::JournalOnly
            } else {
                JournalPageSearch::General
            };
            let action = retrieval.search_recovery(
                SearchRecoveryRequest {
                    text: &request.query,
                    filter: request.filter.as_ref(),
                    mode: crate::retrieval::retrieval_mode(request.mode),
                    content_scope: request.search_content,
                    journal_pages,
                },
                &vocabulary,
                &|| cancellation.check().is_err(),
            )?;
            cancellation.check()?;
            let action = action.map(|action| match action {
                SearchRecovery::ClearFilters => SearchRecoveryAction::ClearFilters,
                SearchRecovery::Spelling(queries) => SearchRecoveryAction::Spelling { queries },
            });
            Ok(SearchRecoveryView {
                artifact_generation: generation,
                action,
            })
        })
    }
}
