use std::collections::BTreeMap;

use atlas_app_model::{
    AddSavedListItemRequest, AppErrorCode, BatchAddSavedListItemsRequest, BatchSavedListItemInput,
    BatchSavedListItemMutationView, BatchSavedListItemOutcomeView, BatchSavedListItemResultView,
    CreateSavedListRequest, DeleteSavedListView, FilterSavedListRequest, ImportSavedListRequest,
    ImportSavedListView, ImportedListResolutionView, ListAttachmentView,
    RecordResolutionAmbiguousView, RemoveSavedListItemRequest, ReorderSavedListItemRequest,
    SavedListCreationView, SavedListDetailView, SavedListExportDocumentView,
    SavedListExportItemView, SavedListExportListView, SavedListIndexView,
    SavedListItemMutationOutcomeView, SavedListItemMutationView, SavedListItemNoteView,
    SavedListItemSnapshotView, SavedListItemStatusView, SavedListItemView, SavedListMutationView,
    SavedListSummaryView, UpdateSavedListItemNoteRequest, UpdateSavedListRequest,
};
use atlas_domain::RecordKey;
use atlas_local_state::{
    AddSavedListItemOutcome, HydratedSavedListItem, ImportSavedList, ImportSavedListItem,
    NewSavedList, ReorderSavedListItem, ResolvedSavedListItem, SavedList, SavedListItem,
    SavedListItemStatus, UpdateSavedList, hydrate_saved_list_item,
};
use atlas_search::{
    GetRecordsRequest, RecordRefResolutionResult, ResolveRecordRefRequest, SearchErrorKind,
};
use serde_json::json;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::error::{AppServiceError, AppServiceResult};
use crate::saved_edit::{SavedEditCheck, require_name};
use crate::service::AtlasAppService;

enum ListTarget {
    Existing(String),
    Create(CreateSavedListRequest),
}

impl AtlasAppService {
    pub fn saved_lists(&self, include_archived: bool) -> AppServiceResult<SavedListIndexView> {
        self.with_state(move |session| {
            let store = session.local_state()?;
            let lists = store.saved_lists().list(include_archived)?;
            Ok(SavedListIndexView {
                lists: lists.into_iter().map(saved_list_summary).collect(),
            })
        })
    }

    pub fn saved_list_header(&self, list_ref: &str) -> AppServiceResult<SavedListSummaryView> {
        self.with_state(|session| {
            session
                .local_state()?
                .saved_lists()
                .get(list_ref)?
                .map(saved_list_summary)
                .ok_or_else(|| saved_list_not_found(list_ref))
        })
    }

    fn saved_list(
        &self,
        list_ref: &str,
        execution: &crate::ReadExecutionContext,
    ) -> AppServiceResult<SavedListDetailView> {
        let list_ref = list_ref.to_owned();
        let check = execution.clone();
        self.with_saved_operation(execution, move |runtime| {
            let state = runtime.read_state()?;
            let list = state
                .local_state()?
                .saved_lists()
                .get_with_items(&list_ref)?
                .ok_or_else(|| saved_list_not_found(&list_ref))?;
            let sort = atlas_domain::ResultSort::SavedOrder {};
            let keys = list
                .items
                .iter()
                .filter_map(|item| RecordKey::parse(&item.record_key).ok())
                .collect::<Vec<_>>();
            if keys.is_empty() {
                return Ok(saved_list_without_reference(list, sort, false, false, None));
            }
            let records = match state.exact_records() {
                Ok(records) => records,
                Err(error) if error.reference_unavailable() => {
                    return Ok(saved_list_without_reference(
                        list,
                        sort,
                        false,
                        true,
                        Some(AppServiceError::from(error).into_app_error()),
                    ));
                }
                Err(error) => return Err(error.into()),
            };
            let mut summaries = Vec::with_capacity(keys.len());
            for batch in keys.chunks(256) {
                check.check()?;
                summaries.extend(records.summaries(batch)?);
            }
            check.check()?;
            let displays = records.creature_displays(&summaries);
            let records_by_key = summaries
                .into_iter()
                .zip(displays)
                .map(|(record, display)| {
                    let mut view =
                        crate::projection::record_summary_view_with_display(&record, display);
                    for badge in &mut view.traits {
                        if let Some(label) = records.trait_label(&badge.value) {
                            badge.label = label.into();
                        }
                    }
                    (
                        record.key.to_string(),
                        HydratedListRecord {
                            view,
                            summary: record,
                        },
                    )
                })
                .collect();
            Ok(SavedListDetailView {
                reference_error: None,
                sort,
                list: saved_list_summary(list.list),
                items: list
                    .items
                    .into_iter()
                    .map(|item| saved_list_item_view(item, &records_by_key))
                    .collect(),
            })
        })
    }

    pub fn saved_list_snapshot(
        &self,
        list_ref: &str,
        sort: Option<atlas_domain::ResultSort>,
    ) -> AppServiceResult<SavedListDetailView> {
        let sort = crate::result_order::saved_list_sort(sort)?;
        if sort.is_record_order() {
            return self.saved_list_with_filter(
                list_ref,
                None,
                None,
                sort,
                false,
                &crate::ReadExecutionContext::uncancellable(),
            );
        }
        self.with_state(|session| {
            let list = session
                .local_state()?
                .saved_lists()
                .get_with_items(list_ref)?
                .ok_or_else(|| saved_list_not_found(list_ref))?;
            Ok(saved_list_without_reference(
                list,
                atlas_domain::ResultSort::SavedOrder {},
                false,
                true,
                None,
            ))
        })
    }

    pub fn filter_saved_list(
        &self,
        list_ref: &str,
        request: FilterSavedListRequest,
    ) -> AppServiceResult<SavedListDetailView> {
        self.filter_saved_list_with_execution(
            list_ref,
            request,
            &crate::ReadExecutionContext::uncancellable(),
        )
    }
    pub fn filter_saved_list_with_execution(
        &self,
        list_ref: &str,
        request: FilterSavedListRequest,
        execution: &crate::ReadExecutionContext,
    ) -> AppServiceResult<SavedListDetailView> {
        let sort = crate::result_order::saved_list_sort(request.sort)?;
        let filter = request.filter;
        let query = request
            .query
            .as_deref()
            .map(str::trim)
            .filter(|query| !query.is_empty());
        if filter.is_none() && query.is_none() && !sort.is_record_order() {
            return self.saved_list(list_ref, execution);
        }
        self.saved_list_with_filter(list_ref, filter.as_ref(), query, sort, true, execution)
    }

    pub fn create_saved_list(
        &self,
        mut request: CreateSavedListRequest,
    ) -> AppServiceResult<SavedListCreationView> {
        let first = request.first_item.take();
        let list = self.with_write(move |session| {
            let store = session.local_state()?;
            create_list(&store.saved_lists(), request)
        })?;
        // A committed list always has an address, even if reference admission
        // or attachment subsequently fails. Retry only against this key.
        let attachment = first.map(
            |item| match self.add_saved_list_item(&list.list_key, item) {
                Ok(receipt)
                    if receipt.outcome == SavedListItemMutationOutcomeView::AlreadyPresent =>
                {
                    ListAttachmentView::AlreadyPresent
                }
                Ok(_) => ListAttachmentView::Added,
                Err(error) => ListAttachmentView::Failed {
                    error: error.into_app_error(),
                },
            },
        );
        // Return the committed identity. A summary read before attachment
        // would have a stale count, and a follow-up read could fail after commit.
        Ok(SavedListCreationView {
            list: atlas_app_model::CreatedListView {
                list_key: list.list_key,
                slug: list.slug,
                name: list.name,
            },
            attachment,
        })
    }

    pub fn saved_list_item_note(
        &self,
        list_ref: &str,
        record_key: &str,
    ) -> AppServiceResult<SavedListItemNoteView> {
        self.with_state(|session| {
            saved_list_note_view(&session.local_state()?.saved_lists(), list_ref, record_key)
        })
    }

    pub fn update_saved_list_item_note(
        &self,
        list_ref: &str,
        record_key: &str,
        request: UpdateSavedListItemNoteRequest,
    ) -> AppServiceResult<SavedListItemNoteView> {
        self.save_list_item_note(list_ref, record_key, |current| {
            let mut check = SavedEditCheck::default();
            let value = check.value("note", current, request.note);
            check.finish()?;
            Ok(value)
        })
    }

    pub fn set_saved_list_item_note(
        &self,
        list_ref: &str,
        record_key: &str,
        note: Option<String>,
    ) -> AppServiceResult<SavedListItemNoteView> {
        self.save_list_item_note(list_ref, record_key, |_| Ok(note))
            .map_err(|error| {
                if error.app_error().code == AppErrorCode::SavedListItemNotFound {
                    AppServiceError::invalid_request("record is not in this list")
                } else {
                    error
                }
            })
    }

    fn save_list_item_note(
        &self,
        list_ref: &str,
        record_key: &str,
        value: impl FnOnce(&Option<String>) -> AppServiceResult<Option<String>>,
    ) -> AppServiceResult<SavedListItemNoteView> {
        self.with_write(|session| {
            let lists = session.local_state()?.saved_lists();
            let mut view = saved_list_note_view(&lists, list_ref, record_key)?;
            let next = value(&view.note)?;
            if next != view.note {
                lists.update_item_note(&view.list_key, record_key, next.as_deref())?;
                view.note = next;
            }
            Ok(view)
        })
    }

    pub fn update_saved_list(
        &self,
        list_ref: &str,
        request: UpdateSavedListRequest,
    ) -> AppServiceResult<SavedListMutationView> {
        self.save_list_metadata(list_ref, |current| {
            if current.list_key != list_ref {
                return Err(saved_list_not_found(list_ref));
            }
            let mut check = SavedEditCheck::default();
            let slug = request
                .slug
                .map(|edit| check.value("slug", &current.slug, edit));
            let name = request
                .name
                .map(|edit| check.value("name", &current.name, edit));
            let description = request
                .description
                .map(|edit| check.value("description", &current.description, edit));
            let tags = request
                .tags
                .map(|edit| check.value("tags", &current.tags, edit));
            let archived = request
                .archived
                .map(|edit| check.value("archived", &current.archived, edit));
            check.finish()?;
            Ok(ListMetadataEdit {
                slug,
                name,
                description,
                tags,
                archived,
            })
        })
    }

    pub fn edit_saved_list_metadata(
        &self,
        list_ref: &str,
        slug: Option<String>,
        name: Option<String>,
        description: Option<Option<String>>,
        tags: Option<Vec<String>>,
        archived: Option<bool>,
    ) -> AppServiceResult<SavedListMutationView> {
        self.save_list_metadata(list_ref, |_| {
            Ok(ListMetadataEdit {
                slug,
                name,
                description,
                tags,
                archived,
            })
        })
    }

    fn save_list_metadata(
        &self,
        list_ref: &str,
        edit: impl FnOnce(&SavedList) -> AppServiceResult<ListMetadataEdit>,
    ) -> AppServiceResult<SavedListMutationView> {
        self.with_write(|session| {
            let lists = session.local_state()?.saved_lists();
            let current = lists
                .get(list_ref)?
                .ok_or_else(|| saved_list_not_found(list_ref))?;
            let edit = edit(&current)?;
            if let Some(name) = &edit.name {
                require_name(name, "List")?;
            }
            let list = lists
                .update(UpdateSavedList {
                    list_key: current.list_key,
                    slug: edit.slug.unwrap_or(current.slug),
                    name: edit.name.unwrap_or(current.name),
                    description: edit.description.unwrap_or(current.description),
                    tags: edit.tags,
                    archived: edit.archived.unwrap_or(current.archived),
                })?
                .ok_or_else(|| saved_list_not_found(list_ref))?;
            Ok(SavedListMutationView {
                list: saved_list_summary(list),
            })
        })
    }

    pub fn add_saved_list_item(
        &self,
        list_ref: &str,
        request: AddSavedListItemRequest,
    ) -> AppServiceResult<SavedListItemMutationView> {
        let key = RecordKey::parse(&request.record_ref)
            .map_err(|_| AppServiceError::invalid_request("An exact record key is required"))?;
        self.with_write(move |session| {
            let lists = session.local_state()?.saved_lists();
            let list = lists
                .get(list_ref)?
                .filter(|list| list.list_key == list_ref)
                .ok_or_else(|| saved_list_not_found(list_ref))?;
            let record = exact_add_record(session, &key, &request.record_ref)?;
            add_resolved_list_record(&lists, &list, record, request.note)
        })
    }

    pub fn add_saved_list_items(
        &self,
        request: BatchAddSavedListItemsRequest,
    ) -> AppServiceResult<BatchSavedListItemMutationView> {
        self.write_saved_list_items(ListTarget::Existing(request.list_ref), request.items)
    }

    /// Create a new list and commit all successfully resolved inputs in one write.
    pub fn create_saved_list_with_items(
        &self,
        request: CreateSavedListRequest,
        items: Vec<BatchSavedListItemInput>,
    ) -> AppServiceResult<BatchSavedListItemMutationView> {
        if request.first_item.is_some() {
            return Err(AppServiceError::invalid_request(
                "Batch creation takes items separately",
            ));
        }
        if items.is_empty() {
            return self.with_write(move |session| {
                let lists = session.local_state()?.saved_lists();
                let list = create_list(&lists, request)?;
                apply_list_add_batch(&lists, list, [])
            });
        }
        self.write_saved_list_items(ListTarget::Create(request), items)
    }

    fn write_saved_list_items(
        &self,
        target: ListTarget,
        items: Vec<BatchSavedListItemInput>,
    ) -> AppServiceResult<BatchSavedListItemMutationView> {
        if let ListTarget::Existing(list_ref) = &target
            && let [item] = items.as_slice()
            && let Ok(key) = RecordKey::parse(&item.record_ref)
        {
            let item = item.clone();
            return self.with_write(move |session| {
                let lists = session.local_state()?.saved_lists();
                let list = lists
                    .get(list_ref)?
                    .ok_or_else(|| saved_list_not_found(list_ref))?;
                let resolved = exact_add_record(session, &key, &item.record_ref);
                apply_list_add_batch(&lists, list, [(item.record_ref, item.note, resolved)])
            });
        }
        let (target, resolved, revision) = self.with_workspace(
            &crate::ReadExecutionContext::uncancellable(),
            move |session| {
                let target = match target {
                    ListTarget::Existing(list_ref) => ListTarget::Existing(
                        session
                            .local_state()?
                            .saved_lists()
                            .get(&list_ref)?
                            .ok_or_else(|| saved_list_not_found(&list_ref))?
                            .list_key,
                    ),
                    create => create,
                };
                let resolved = items
                    .into_iter()
                    .map(|item| {
                        let record = resolve_record_ref(session.retrieval_mut(), &item.record_ref);
                        (item.record_ref, item.note, record)
                    })
                    .collect::<Vec<_>>();
                Ok((target, resolved, session.reference_revision()?))
            },
        )?;
        self.with_write(move |session| {
            session.require_reference_revision(revision)?;
            let store = session.local_state()?;
            let list = match target {
                ListTarget::Create(request) => create_list(&store.saved_lists(), request)?,
                ListTarget::Existing(key) => store
                    .saved_lists()
                    .get(&key)?
                    .filter(|list| list.list_key == key)
                    .ok_or_else(|| saved_list_not_found(&key))?,
            };
            apply_list_add_batch(&store.saved_lists(), list, resolved)
        })
    }

    pub fn remove_saved_list_item(
        &self,
        list_ref: &str,
        request: RemoveSavedListItemRequest,
    ) -> AppServiceResult<SavedListItemMutationView> {
        let (record_key, record_name, revision, canonical_list) =
            if let Ok(key) = RecordKey::parse(&request.record_ref) {
                (key, None, None, None)
            } else {
                let record_ref = request.record_ref.clone();
                let list_ref = list_ref.to_owned();
                self.with_workspace(
                    &crate::ReadExecutionContext::uncancellable(),
                    move |session| {
                        let list = session
                            .local_state()?
                            .saved_lists()
                            .get(&list_ref)?
                            .ok_or_else(|| saved_list_not_found(&list_ref))?;
                        let record = resolve_record_ref(session.retrieval_mut(), &record_ref)?;
                        Ok((
                            record.key,
                            record.name.as_value().cloned(),
                            Some(session.reference_revision()?),
                            Some(list.list_key),
                        ))
                    },
                )?
            };
        self.with_write(move |session| {
            if let Some(revision) = revision {
                session.require_reference_revision(revision)?;
            }
            let lists = session.local_state()?.saved_lists();
            let list_ref = canonical_list.as_deref().unwrap_or(list_ref);
            let list = lists
                .get(list_ref)?
                .ok_or_else(|| saved_list_not_found(list_ref))?;
            let removed = lists.remove_item(&list.list_key, &record_key.to_string())?;
            Ok(SavedListItemMutationView {
                list_key: list.list_key,
                slug: list.slug,
                record_key: record_key.to_string(),
                record_name,
                outcome: if removed {
                    SavedListItemMutationOutcomeView::Removed
                } else {
                    SavedListItemMutationOutcomeView::NotPresent
                },
            })
        })
    }

    pub fn reorder_saved_list_item(
        &self,
        list_ref: &str,
        request: ReorderSavedListItemRequest,
    ) -> AppServiceResult<SavedListItemMutationView> {
        self.with_write(move |session| {
            let lists = session.local_state()?.saved_lists();
            let list = lists
                .get(list_ref)?
                .ok_or_else(|| saved_list_not_found(list_ref))?;
            let moved = lists.reorder_item(
                &list.list_key,
                ReorderSavedListItem {
                    record_key: request.record_ref.clone(),
                    target_record_key: request.target_record_ref,
                    placement: request.placement,
                },
            )?;
            if !moved {
                return Err(AppServiceError::invalid_request(
                    "saved-list item or reorder target was not found",
                ));
            }
            Ok(SavedListItemMutationView {
                list_key: list.list_key,
                slug: list.slug,
                record_key: request.record_ref,
                record_name: None,
                outcome: SavedListItemMutationOutcomeView::Reordered,
            })
        })
    }

    pub fn delete_saved_list(&self, list_key: &str) -> AppServiceResult<DeleteSavedListView> {
        self.with_write(|session| {
            let slug = session
                .local_state()?
                .saved_lists()
                .delete(list_key)?
                .ok_or_else(|| saved_list_not_found(list_key))?;
            Ok(DeleteSavedListView {
                list_key: list_key.to_owned(),
                slug,
                deleted: true,
            })
        })
    }

    pub fn export_saved_list(
        &self,
        list_ref: &str,
    ) -> AppServiceResult<SavedListExportDocumentView> {
        self.with_state(|session| {
            let saved = session
                .local_state()?
                .saved_lists()
                .get_with_items(list_ref)?
                .ok_or_else(|| saved_list_not_found(list_ref))?;
            Ok(SavedListExportDocumentView {
                format: SavedListExportDocumentView::FORMAT.to_string(),
                version: SavedListExportDocumentView::VERSION,
                exported_at: OffsetDateTime::now_utc()
                    .format(&Rfc3339)
                    .map_err(|error| {
                        AppServiceError::new(AppErrorCode::InternalError, error.to_string())
                    })?,
                list: SavedListExportListView {
                    id: saved.list.slug,
                    name: saved.list.name,
                    description: saved.list.description,
                    tags: saved.list.tags,
                },
                items: saved
                    .items
                    .into_iter()
                    .map(|item| SavedListExportItemView {
                        record_key: item.record_key,
                        note: item.note,
                        snapshot: SavedListItemSnapshotView {
                            title: item.record_title_snapshot,
                            kind: item.record_kind_snapshot,
                        },
                    })
                    .collect(),
            })
        })
    }

    pub fn import_saved_list(
        &self,
        request: ImportSavedListRequest,
    ) -> AppServiceResult<ImportSavedListView> {
        request.document.validate_format()?;
        require_name(&request.document.list.name, "List")?;
        let id = request.id.unwrap_or(request.document.list.id);
        let imported = request
            .document
            .items
            .into_iter()
            .map(|item| ImportSavedListItem {
                record_key: item.record_key,
                note: item.note,
                record_title_snapshot: item.snapshot.title,
                record_kind_snapshot: item.snapshot.kind,
            })
            .collect::<Vec<_>>();
        self.with_write(move |session| {
            let store = session.local_state()?;
            let replaced = store.saved_lists().get(&id)?.is_some() && request.replace;
            let imported = store.saved_lists().import(ImportSavedList {
                slug: id,
                name: request.document.list.name,
                description: request.document.list.description,
                tags: request.document.list.tags,
                items: imported,
                replace: request.replace,
            })?;
            let keys = imported
                .items
                .iter()
                .filter_map(|item| RecordKey::parse(&item.record_key).ok())
                .collect::<Vec<_>>();
            let resolution = match session.resolved_record_count(&keys)? {
                Some(active) => ImportedListResolutionView::Checked {
                    active_count: active as u64,
                    unresolved_count: (imported.items.len() - active) as u64,
                },
                None => ImportedListResolutionView::Unchecked,
            };
            Ok(ImportSavedListView {
                list: saved_list_summary(imported.list),
                replaced,
                resolution,
            })
        })
    }

    fn saved_list_with_filter(
        &self,
        list_ref: &str,
        filter: Option<&atlas_domain::QueryPredicate>,
        query: Option<&str>,
        sort: atlas_domain::ResultSort,
        include_records: bool,
        execution: &crate::ReadExecutionContext,
    ) -> AppServiceResult<SavedListDetailView> {
        let has_match_scope = filter.is_some() || query.is_some();
        let list_ref = list_ref.to_owned();
        let filter = filter.cloned();
        let query = query.map(str::to_owned);
        let check = execution.clone();
        self.with_saved_detail(
            execution,
            atlas_runtime::AtlasRuntime::reference_read,
            move |state| {
                let list = state
                    .local_state()?
                    .saved_lists()
                    .get_with_items(&list_ref)?
                    .ok_or_else(|| saved_list_not_found(&list_ref))?;
                let linked = list
                    .items
                    .iter()
                    .any(|item| RecordKey::parse(&item.record_key).is_ok());
                Ok((list, linked))
            },
            move |list, reference| {
                let session = match reference {
                    Ok(Some(session)) => session,
                    Ok(None) => {
                        return Ok(saved_list_without_reference(
                            list,
                            sort,
                            has_match_scope,
                            false,
                            None,
                        ));
                    }
                    Err(error) => return Err(error.into()),
                };
                if !include_records {
                    let keys = list
                        .items
                        .iter()
                        .filter_map(|item| RecordKey::parse(&item.record_key).ok())
                        .collect::<Vec<_>>();
                    let ordered = session
                        .retrieval()
                        .order_available_record_keys(&keys, sort.clone())?;
                    let mut view = saved_list_without_reference(list, sort, false, false, None);
                    view.items = ordered_saved_items(view.items, ordered)?;
                    return Ok(view);
                }
                check.check()?;
                let mut records_by_key = if has_match_scope {
                    let membership = session
                        .local_state()?
                        .saved_lists()
                        .bind_record_membership(&list.list.list_key)
                        .map_err(atlas_runtime::RuntimeError::from)?;
                    let retrieval = session.retrieval();
                    let records = match retrieval.matching_member_records(
                        &membership,
                        filter.as_ref(),
                        query.as_deref(),
                    ) {
                        Ok(records) => records,
                        Err(error)
                            if error.kind() == SearchErrorKind::ProgressionFromUnavailable =>
                        {
                            return Ok(saved_list_without_reference(
                                list,
                                sort,
                                true,
                                false,
                                Some(AppServiceError::from(error).into_app_error()),
                            ));
                        }
                        Err(error) => return Err(error.into()),
                    };
                    records
                        .into_iter()
                        .map(|record| {
                            (
                                record.key.to_string(),
                                HydratedListRecord {
                                    view: crate::projection::localized_summary_view(
                                        &record, retrieval,
                                    ),
                                    summary: record,
                                },
                            )
                        })
                        .collect()
                } else {
                    hydrate_saved_list_records(session.retrieval_mut(), &list.items, &check)?
                };
                if sort.is_unit_price() {
                    let mut views = records_by_key
                        .values()
                        .map(|r| r.view.clone())
                        .collect::<Vec<_>>();
                    crate::result_order::price_labels(session.retrieval_mut(), &mut views)?;
                    for view in views {
                        if let Some(record) = records_by_key.get_mut(&view.record_key) {
                            record.view = view;
                        }
                    }
                }
                let mut items = list
                    .items
                    .into_iter()
                    .filter(|item| {
                        !has_match_scope || records_by_key.contains_key(&item.record_key)
                    })
                    .map(|item| saved_list_item_view(item, &records_by_key))
                    .collect::<Vec<_>>();
                if sort.is_record_order() {
                    let keys = items
                        .iter()
                        .filter(|item| records_by_key.contains_key(&item.record_key))
                        .map(|item| {
                            RecordKey::parse(&item.record_key).map_err(|_| {
                                AppServiceError::invalid_request("The saved record is unavailable")
                            })
                        })
                        .collect::<AppServiceResult<Vec<_>>>()?;
                    let ordered = session
                        .retrieval_mut()
                        .order_record_keys(&keys, sort.clone())?;
                    items = ordered_saved_items(items, ordered)?;
                }
                Ok(SavedListDetailView {
                    reference_error: None,
                    sort,
                    list: saved_list_summary(list.list),
                    items,
                })
            },
        )
    }
}

/// Indexed matches take their requested order; missing records retain their saved order.
fn ordered_saved_items(
    items: Vec<SavedListItemView>,
    order: Vec<RecordKey>,
) -> AppServiceResult<Vec<SavedListItemView>> {
    let mut ordered = vec![None; order.len()];
    let mut ranks = order
        .into_iter()
        .enumerate()
        .map(|(index, key)| (key.to_string(), index))
        .collect::<BTreeMap<_, _>>();
    let mut missing = Vec::new();
    for mut item in items {
        if let Some(rank) = ranks.remove(&item.record_key) {
            item.status = SavedListItemStatusView::Active;
            ordered[rank] = Some(item);
        } else {
            missing.push(item);
        }
    }
    let mut ordered = ordered
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| AppServiceError::invalid_request("The saved record is unavailable"))?;
    ordered.extend(missing);
    Ok(ordered)
}

fn saved_list_without_reference(
    list: atlas_local_state::SavedListWithItems,
    sort: atlas_domain::ResultSort,
    has_match_scope: bool,
    unchecked: bool,
    reference_error: Option<atlas_app_model::AppError>,
) -> SavedListDetailView {
    SavedListDetailView {
        reference_error,
        sort,
        list: saved_list_summary(list.list),
        items: list
            .items
            .into_iter()
            .filter(|_| !has_match_scope)
            .map(|item| {
                let is_unchecked = unchecked && RecordKey::parse(&item.record_key).is_ok();
                let mut item = saved_list_item_view(item, &BTreeMap::new());
                if is_unchecked {
                    item.status = SavedListItemStatusView::Unchecked;
                }
                item
            })
            .collect(),
    }
}

fn hydrate_saved_list_records(
    retrieval: &mut atlas_search::AtlasRetrievalService,
    items: &[SavedListItem],
    execution: &crate::ReadExecutionContext,
) -> AppServiceResult<BTreeMap<String, HydratedListRecord>> {
    let record_keys = items
        .iter()
        .filter_map(|item| RecordKey::parse(&item.record_key).ok())
        .collect::<Vec<_>>();
    let mut results = BTreeMap::new();
    for keys in record_keys.chunks(256) {
        execution.check()?;
        let records = retrieval.get_records(GetRecordsRequest { record_keys: keys })?;
        results.extend(records.records.into_iter().map(|record| {
            (
                record.key.to_string(),
                HydratedListRecord {
                    view: crate::projection::localized_summary_view(&record, retrieval),
                    summary: record,
                },
            )
        }));
    }
    Ok(results)
}

fn exact_add_record(
    session: &atlas_runtime::WorkspaceWrite,
    key: &RecordKey,
    input: &str,
) -> AppServiceResult<atlas_domain::SourceRecordSummary> {
    session
        .exact_record(key)?
        .ok_or_else(|| record_resolution_miss(input))
}

fn resolved_item(
    record: atlas_domain::SourceRecordSummary,
    title_snapshot: String,
    note: Option<String>,
) -> ResolvedSavedListItem {
    ResolvedSavedListItem {
        kind_snapshot: crate::kind_choices::record_selector(&record).map(str::to_owned),
        record_key: record.key,
        title_snapshot,
        note,
    }
}

fn add_resolved_list_record(
    lists: &atlas_local_state::SavedListsWrite<'_>,
    list: &SavedList,
    record: atlas_domain::SourceRecordSummary,
    note: Option<String>,
) -> AppServiceResult<SavedListItemMutationView> {
    let record_key = record.key.to_string();
    let record_name = record
        .name
        .as_value()
        .cloned()
        .unwrap_or_else(|| record_key.clone());
    let outcome = lists.add_resolved_item(
        &list.list_key,
        resolved_item(record, record_name.clone(), note),
    )?;
    Ok(SavedListItemMutationView {
        list_key: list.list_key.clone(),
        slug: list.slug.clone(),
        record_key,
        record_name: Some(record_name),
        outcome: match outcome {
            AddSavedListItemOutcome::Added => SavedListItemMutationOutcomeView::Added,
            AddSavedListItemOutcome::AlreadyPresent => {
                SavedListItemMutationOutcomeView::AlreadyPresent
            }
        },
    })
}

fn apply_list_add_batch(
    lists: &atlas_local_state::SavedListsWrite<'_>,
    list: SavedList,
    resolved: impl IntoIterator<
        Item = (
            String,
            Option<String>,
            AppServiceResult<atlas_domain::SourceRecordSummary>,
        ),
    >,
) -> AppServiceResult<BatchSavedListItemMutationView> {
    let mut items = Vec::new();
    let mut added_count = 0;
    let mut already_present_count = 0;
    let mut failed_count = 0;
    for (input, note, resolved) in resolved {
        let record = match resolved {
            Ok(record) => record,
            Err(error) => {
                let error = error.into_app_error();
                if !is_batch_item_error(error.code) {
                    return Err(error.into());
                }
                failed_count += 1;
                items.push(BatchSavedListItemResultView {
                    input,
                    outcome: BatchSavedListItemOutcomeView::Failed,
                    record_key: None,
                    record_name: None,
                    error: Some(error),
                });
                continue;
            }
        };
        let receipt = add_resolved_list_record(lists, &list, record, note)?;
        let outcome = if receipt.outcome == SavedListItemMutationOutcomeView::Added {
            added_count += 1;
            BatchSavedListItemOutcomeView::Added
        } else {
            already_present_count += 1;
            BatchSavedListItemOutcomeView::AlreadyPresent
        };
        items.push(BatchSavedListItemResultView {
            input,
            outcome,
            record_key: Some(receipt.record_key),
            record_name: receipt.record_name,
            error: None,
        });
    }
    Ok(BatchSavedListItemMutationView {
        list_key: list.list_key,
        slug: list.slug,
        requested_count: items.len() as u64,
        added_count,
        already_present_count,
        failed_count,
        items,
    })
}

fn record_resolution_miss(input: &str) -> AppServiceError {
    AppServiceError::new(
        AppErrorCode::RecordResolutionMiss,
        format!("record resolution miss: {input}"),
    )
}

fn is_batch_item_error(code: AppErrorCode) -> bool {
    matches!(
        code,
        AppErrorCode::InvalidRecordKey
            | AppErrorCode::RecordResolutionMiss
            | AppErrorCode::RecordResolutionAmbiguous
            | AppErrorCode::RecordNotFound
    )
}

fn resolve_record_ref(
    retrieval: &mut atlas_search::AtlasRetrievalService,
    record_ref: &str,
) -> AppServiceResult<atlas_domain::SourceRecordSummary> {
    let record_ref = record_ref.to_string();

    let resolution = retrieval.resolve_record_ref(ResolveRecordRefRequest {
        record_ref: &record_ref,
        filter: None,
    })?;
    let key = match resolution {
        RecordRefResolutionResult::Key(key) => key,
        RecordRefResolutionResult::Miss => {
            return Err(record_resolution_miss(&record_ref));
        }
        RecordRefResolutionResult::Ambiguous(matches) => {
            return Err(record_resolution_ambiguous_error(
                &record_ref,
                matches,
                retrieval,
            ));
        }
    };
    let records = retrieval.get_records(GetRecordsRequest {
        record_keys: std::slice::from_ref(&key),
    })?;
    records.records.into_iter().next().ok_or_else(|| {
        AppServiceError::new(
            AppErrorCode::RecordNotFound,
            format!("record not found: {key}"),
        )
    })
}

fn record_resolution_ambiguous_error(
    record_ref: &str,
    matches: Vec<atlas_search::RecordResolutionResult>,
    retrieval: &atlas_search::AtlasRetrievalService,
) -> AppServiceError {
    let details = RecordResolutionAmbiguousView {
        record_ref: record_ref.to_string(),
        matches: matches
            .into_iter()
            .map(|value| crate::projection::resolution_view(value, retrieval))
            .collect(),
    };
    let details = serde_json::to_value(details).unwrap_or_else(|_| {
        json!({
            "record_ref": record_ref,
            "matches": [],
        })
    });
    AppServiceError::from(
        atlas_app_model::AppError::new(
            AppErrorCode::RecordResolutionAmbiguous,
            format!("record resolution ambiguous: {record_ref}"),
        )
        .with_details(details),
    )
}

struct ListMetadataEdit {
    slug: Option<String>,
    name: Option<String>,
    description: Option<Option<String>>,
    tags: Option<Vec<String>>,
    archived: Option<bool>,
}

fn saved_list_note_view(
    lists: &atlas_local_state::SavedListsRead<'_>,
    list_ref: &str,
    record_key: &str,
) -> AppServiceResult<SavedListItemNoteView> {
    let item = lists.item_note(list_ref, record_key)?.ok_or_else(|| {
        AppServiceError::new(
            AppErrorCode::SavedListItemNotFound,
            "This record is no longer in the saved list.",
        )
    })?;
    Ok(SavedListItemNoteView {
        list_key: item.list_key,
        slug: item.slug,
        record_key: item.record_key,
        title: item.title,
        note: item.note,
    })
}

fn saved_list_not_found(list_ref: &str) -> AppServiceError {
    AppServiceError::new(
        AppErrorCode::SavedListNotFound,
        format!("saved list `{list_ref}` was not found"),
    )
}

fn saved_list_summary(list: SavedList) -> SavedListSummaryView {
    SavedListSummaryView {
        list_key: list.list_key,
        slug: list.slug,
        name: list.name,
        description: list.description,
        tags: list.tags,
        archived: list.archived,
        item_count: list.item_count,
        created_at: list.created_at,
        updated_at: list.updated_at,
    }
}

fn saved_list_item_view(
    item: SavedListItem,
    records_by_key: &BTreeMap<String, HydratedListRecord>,
) -> SavedListItemView {
    let record = records_by_key.get(&item.record_key);
    let hydrated = hydrate_saved_list_item(item, record.map(|r| &r.summary));
    saved_list_item_from_hydrated(hydrated, record.map(|r| r.view.clone()))
}

fn saved_list_item_from_hydrated(
    item: HydratedSavedListItem<&atlas_domain::SourceRecordSummary>,
    record: Option<atlas_app_model::RecordSummaryView>,
) -> SavedListItemView {
    SavedListItemView {
        record_key: item.record_key,
        note: item.note,
        status: saved_list_item_status(item.status),
        snapshot: SavedListItemSnapshotView {
            title: item.snapshot.title,
            kind: item.snapshot.kind,
        },
        record,
    }
}

struct HydratedListRecord {
    summary: atlas_domain::SourceRecordSummary,
    view: atlas_app_model::RecordSummaryView,
}

fn saved_list_item_status(status: SavedListItemStatus) -> SavedListItemStatusView {
    match status {
        SavedListItemStatus::Active => SavedListItemStatusView::Active,
        SavedListItemStatus::Unresolved => SavedListItemStatusView::Unresolved,
    }
}

fn create_list(
    lists: &atlas_local_state::SavedListsWrite<'_>,
    request: CreateSavedListRequest,
) -> AppServiceResult<SavedList> {
    require_name(&request.name, "List")?;
    let generate_slug = request.slug.is_none();
    let list = NewSavedList {
        slug: request.slug.unwrap_or_default(),
        name: request.name,
        description: request.description,
        tags: request.tags,
    };
    Ok(if generate_slug {
        lists.create_with_generated_slug(list)?
    } else {
        lists.create(list)?
    })
}
