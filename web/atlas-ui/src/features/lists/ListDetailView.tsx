import { useRouter } from "@tanstack/react-router";
import { rememberReturnOrigin } from "../../app/contextualBack";
import { useSavedWritesPaused } from "../../shared/feedback/SavedWritesPaused";
import { AddToRecordButton } from "../record-actions/AddToRecordButton";
import { FilterControls } from "../../shared/filters/FilterPanel";
import type {
  FilterPanelState,
  SearchSubmission,
} from "../../shared/filters/filterControls";
import type { ReorderPlacement, SavedListSummaryView } from "../../generated/atlas";
import { ReferenceHelpHost } from "../../shared/records/ReferenceHelpHost";
import { Alert, Grid } from "antd";
import type { ListPageInput } from "../../app/destinations";
import { navigateDestination, destinationHref } from "../../app/navigation";
import { listDestination, listsDestination } from "../../app/destinations";
import { usePageTitle } from "../../shared/browser/usePageTitle";
import { usePreparedReferenceSelection } from "../../shared/records/usePreparedReferenceSelection";
import {
  ReferenceSelectionStatus,
  hasReferenceSelectionStatus,
} from "../../shared/records/ReferenceSelectionStatus";
import { ListEntryNoteEditor, useListEntryNote } from "./ListEntryNote";
import { EditListModal } from "./EditListModal";
import { useListSettingsOpening } from "./useListSettingsOpening";
import { SettingsOpeningError } from "../../shared/ui/overlays/SettingsOpeningError";
import { ListRecordPicker } from "./ListRecordPicker";
import {
  hashKey,
  keepPreviousData,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import {
  filterSavedList,
  removeSavedListItem,
  reorderSavedListItem,
} from "../../api/atlasApi";
import {
  buildFilter,
  decodeSearchStateFromParams,
  effectiveResultSort,
  searchStateQueryString,
  type SearchFormState,
} from "../../shared/filters/searchState";
import { BrowseReader } from "../../shared/records/BrowseReader";
import { useFilterUrlRecovery } from "../../shared/filters/useFilterUrlRecovery";
import {
  rootNavigation,
  useReferenceReading,
  type ReadingRequest,
} from "../../shared/records/useReferenceReading";
import { ListBrowseHeader } from "./ListBrowseHeader";
import { ListItemsPane } from "./ListItemsPane";
import { useArchiveAction } from "../directory/archiveAction";
import { restoreOverlayFocus } from "../../shared/ui/overlays/restoreOverlayFocus";
import {
  invalidateSavedListQueries,
  refreshList,
  toggleListArchive,
} from "./savedListQueries";
import { sameResultSort } from "../../shared/search/searchIdentity";
import { ResultSortControl } from "../../shared/search/ResultSortControl";
import {
  savedListFilterRequest,
  useDebouncedSearchFilters,
  useSavedListFilterDiscovery,
} from "./useSavedListFilters";
type ListDetailViewProps = {
  route: ListPageInput;
  onCloseDirectEditor?: (slug: string) => void;
};
export function ListDetailView({ route, onCloseDirectEditor }: ListDetailViewProps) {
  const atlasRouter = useRouter();
  const queryClient = useQueryClient();
  const narrow = !Grid.useBreakpoint().lg;
  const [addOpen, setAddOpen] = useState(false);
  const [removedSelectionKey, setRemovedSelectionKey] = useState<string>();
  const paused = useSavedWritesPaused();
  const editing = useListSettingsOpening(onCloseDirectEditor ? route.slug : undefined);
  const [resolvedListKey, setResolvedListKey] = useState<string>();
  const listRef = resolvedListKey ?? route.slug;
  const [{ filters, acceptedSearchSubmission }, setCriteria] = useState<{
    filters: SearchFormState;
    acceptedSearchSubmission?: SearchSubmission;
  }>(() => ({
    filters: decodeSearchStateFromParams(
      new URLSearchParams(route.query),
      "saved_list",
    ),
  }));
  const previousQuery = useRef(route.query);
  useEffect(() => {
    if (previousQuery.current === route.query) return;
    previousQuery.current = route.query;
    setCriteria({
      filters: decodeSearchStateFromParams(
        new URLSearchParams(route.query),
        "saved_list",
      ),
    });
  }, [route.query]);
  useFilterUrlRecovery(filters);
  const changeFilters: FilterPanelState["setSearch"] = (next, _intent, submission) => {
    const query = searchStateQueryString(next);
    previousQuery.current = query || undefined;
    setCriteria((current) => ({
      filters: next,
      acceptedSearchSubmission: submission ?? current.acceptedSearchSubmission,
    }));
    navigateDestination(listDestination({ ...route, query }), undefined, atlasRouter);
  };
  const listQuery = searchStateQueryString(filters);
  const reading = useReferenceReading(null, !filters.filterWasReset);
  const selection = usePreparedReferenceSelection(
    reading,
    !filters.filterWasReset,
    JSON.stringify([
      route.slug,
      route.selectedRecordKey,
      route.selection,
      route.landing,
      listQuery,
    ]),
    null,
  );
  const readingNavigation = useRef(false);
  const activeFilters = useDebouncedSearchFilters(filters);
  const pendingRequest = savedListFilterRequest(filters);
  const activeRequest = savedListFilterRequest(activeFilters);
  const filterDiscovery = useSavedListFilterDiscovery(
    listRef,
    filters,
    !!resolvedListKey,
  );
  const list = useQuery({
    queryKey: ["saved-list", listRef, activeRequest],
    placeholderData: keepPreviousData,
    refetchOnMount: resolvedListKey ? undefined : "always",
    enabled:
      !filters.filterWasReset &&
      !activeFilters.filterWasReset &&
      !activeFilters.filterError,
    queryFn: async ({ signal }) => {
      const view = await filterSavedList(listRef, activeRequest, signal);
      if (!sameResultSort(view.sort, effectiveResultSort(activeFilters, "saved_list")))
        throw new Error("The saved records used a different order. Retry the list.");
      return view;
    },
  });
  if (
    !resolvedListKey &&
    list.isFetchedAfterMount &&
    list.isSuccess &&
    !list.isPlaceholderData
  ) {
    setResolvedListKey(list.data.list.list_key);
  }
  const listView = resolvedListKey ? list.data : undefined;
  const listIdentity = listView?.list;
  const archiveOpener = useRef<HTMLElement | null>(null);
  const archive = useArchiveAction({
    save: (row: SavedListSummaryView) => toggleListArchive(queryClient, row),
    refresh: (row) => refreshList(queryClient, row),
    readError: () =>
      queryClient.getQueryState(["saved-list", listRef, activeRequest])?.error,
    observed: (row) =>
      row.list_key === listIdentity?.list_key ? listIdentity.archived : undefined,
    afterAction: () => restoreOverlayFocus(archiveOpener.current, undefined),
  });
  const refreshOutcome = archive.outcome;
  const selectedItem = listView?.items.find(
    (item) => item.record_key === route.selectedRecordKey,
  );
  const listLoading = list.isLoading || (!resolvedListKey && list.isFetching);
  const selectedRecordKey = route.selectedRecordKey;
  const noteHidden =
    !!route.selection && route.selection.record_key !== selectedRecordKey;
  const entryNote = useListEntryNote({
    selected:
      selectedRecordKey && listIdentity && listIdentity.list_key === resolvedListKey
        ? {
            listRef: listIdentity.list_key,
            recordKey: selectedRecordKey,
            initialNote: selectedItem
              ? {
                  list_key: listIdentity.list_key,
                  slug: listIdentity.slug,
                  record_key: selectedItem.record_key,
                  title: selectedItem.snapshot.title,
                  note: selectedItem.note ?? null,
                }
              : undefined,
            initialNoteUpdatedAt: list.dataUpdatedAt,
          }
        : undefined,
    selectedRecordKey,
    listRouteRef: route.slug,
  });
  usePageTitle(listIdentity?.name ?? "List");
  const inspectSelection = reading.select;
  const selectedRoute = useRef<
    | {
        member: string;
        address: string;
        blocked: boolean;
      }
    | undefined
  >(undefined);
  useEffect(() => {
    const member = JSON.stringify([route.slug, route.selectedRecordKey]);
    const address = JSON.stringify([route.selection, route.landing]);
    const previous = selectedRoute.current;
    const changed = previous?.member !== member;
    const addressChanged = previous?.address !== address;
    const unavailable =
      selectedItem?.status === "unresolved" || selectedItem?.status === "unchecked";
    const recovered = !changed && previous.blocked && selectedItem?.status === "active";
    const blocked = unavailable || (!changed && previous.blocked && !recovered);
    selectedRoute.current = {
      member,
      address,
      // An omitted filtered member supplies no new availability information.
      blocked,
    };
    if (!changed && !addressChanged && !unavailable && !recovered) return;
    const request =
      !filters.filterWasReset && route.selectedRecordKey && !blocked
        ? {
            navigation: route.selection ?? rootNavigation(route.selectedRecordKey),
            landing: route.landing,
          }
        : null;
    if (JSON.stringify(reading.request) !== JSON.stringify(request))
      inspectSelection(request);
  }, [
    filters.filterWasReset,
    route.slug,
    route.selectedRecordKey,
    route.selection,
    route.landing,
    selectedItem?.status,
    inspectSelection,
    reading.request,
  ]);
  useEffect(() => {
    if (!readingNavigation.current) return;
    readingNavigation.current = false;
    void atlasRouter.navigate({
      ...listDestination({
        ...route,
        selectedRecordKey: reading.request ? route.selectedRecordKey : null,
        query: listQuery,
        selection: reading.request?.navigation,
        landing: reading.request?.landing,
      }),
      replace: true,
      resetScroll: false,
      state: true,
    });
  }, [reading.request, route, listQuery, atlasRouter]);
  const addressableReading = {
    ...reading,
    select: (request: ReadingRequest | null) => {
      readingNavigation.current = true;
      reading.select(request);
    },
    inspect: (request: ReadingRequest | null) => {
      readingNavigation.current = true;
      reading.inspect(request);
    },
    back: () => {
      readingNavigation.current = true;
      reading.back();
    },
    changeRank: (navigation: ReadingRequest["navigation"]) => {
      readingNavigation.current = true;
      reading.changeRank(navigation);
    },
  };
  function clearRemovedSelection() {
    navigateDestination(
      listDestination({
        slug: route.slug,
        selectedRecordKey: null,
        query: listQuery,
      }),
      undefined,
      atlasRouter,
    );
  }
  const leaveRemotelyRemovedRecord = useEffectEvent(clearRemovedSelection);
  if (
    entryNote.removedWhileReading &&
    selectedRecordKey &&
    removedSelectionKey !== selectedRecordKey
  )
    setRemovedSelectionKey(selectedRecordKey);
  useEffect(() => {
    if (entryNote.removedWhileReading) leaveRemotelyRemovedRecord();
  }, [entryNote.removedWhileReading]);

  const removeItem = useMutation({
    mutationFn: (recordKey: string) =>
      removeSavedListItem(listRef, { record_ref: recordKey }),
    onSuccess: async (view, recordKey) => {
      if (recordKey === route.selectedRecordKey) {
        if (entryNote.draft) entryNote.retainAfterRemoval(recordKey);
        else if (entryNote.expanded) setRemovedSelectionKey(recordKey);
        selection.cancel();
        reading.select(null);
        clearRemovedSelection();
      }
      await invalidateSavedListQueries(queryClient, [
        route.slug,
        view.slug,
        view.list_key,
      ]);
    },
  });
  const reorderItem = useMutation({
    mutationFn: (input: {
      recordKey: string;
      targetRecordKey: string;
      placement: ReorderPlacement;
    }) =>
      reorderSavedListItem(listRef, {
        record_ref: input.recordKey,
        target_record_ref: input.targetRecordKey,
        placement: input.placement,
      }),
    onSuccess: async (view) =>
      invalidateSavedListQueries(queryClient, [route.slug, view.slug, view.list_key]),
  });
  const narrowed = Boolean(pendingRequest.query || pendingRequest.filter);
  const pendingCount =
    hashKey([activeRequest]) !== hashKey([pendingRequest]) ||
    list.isFetching ||
    list.isPlaceholderData;
  const resultCount =
    filters.filterError || list.error || listView?.reference_error
      ? "Count unavailable"
      : pendingCount || !listView
        ? "Updating records…"
        : narrowed
          ? `${listView.items.length.toLocaleString()} of ${listView.list.item_count.toLocaleString()} records`
          : listView.list.item_count === 1
            ? "1 record"
            : `${listView.list.item_count.toLocaleString()} records`;
  const canReorder =
    effectiveResultSort(filters, "saved_list").kind === "saved_order" &&
    effectiveResultSort(activeFilters, "saved_list").kind === "saved_order" &&
    listView?.sort.kind === "saved_order" &&
    !filters.filterError &&
    !activeFilters.filterError &&
    !filters.query.trim() &&
    !activeFilters.query.trim() &&
    !buildFilter(filters) &&
    !buildFilter(activeFilters);
  return (
    <ReferenceHelpHost generation={reading.detail?.artifact_generation}>
      <main className="list-workspace">
        <ListBrowseHeader
          error={list.error}
          onRetry={() => void list.refetch()}
          list={listView?.list}
          loading={listLoading}
          onAddRecords={() => setAddOpen(true)}
          archivePending={archive.pending}
          onArchive={
            listIdentity &&
            !list.isPlaceholderData &&
            !removeItem.isPending &&
            !reorderItem.isPending
              ? (opener) => {
                  archiveOpener.current = opener;
                  archive.run(listIdentity);
                }
              : undefined
          }
          refreshOutcome={refreshOutcome}
          editPreparing={editing.preparing}
          editing={editing.open || Boolean(onCloseDirectEditor)}
          onEdit={(opener) => {
            if (listIdentity) editing.begin(listIdentity.list_key, opener);
          }}
        />
        {!refreshOutcome && archive.notice}
        {listView?.reference_error && (
          <Alert type="warning" title="Reference details could not be checked" />
        )}
        <SettingsOpeningError
          error={editing.error}
          title="List settings could not load"
          onRetry={() => {
            editing.opener?.focus({ preventScroll: true });
            editing.retry();
          }}
        />
        {editing.data && editing.ref && (
          <EditListModal
            listRef={editing.ref}
            initialList={editing.data}
            open={editing.open}
            onClose={(slug) => {
              editing.close();
              onCloseDirectEditor?.(slug ?? route.slug);
            }}
            afterClose={editing.clear}
            onDeleted={() =>
              navigateDestination(listsDestination(), undefined, atlasRouter)
            }
          />
        )}
        <ListRecordPicker
          key={route.slug}
          list={listView?.list}
          open={addOpen}
          onClose={() => setAddOpen(false)}
        />
        {narrow && entryNote.detached && <ListEntryNoteEditor state={entryNote} />}
        <BrowseReader
          reading={addressableReading}
          readerEmptyMessage={
            listView?.items.some((item) => item.status !== "unresolved" && item.record)
              ? undefined
              : null
          }
          recordActions={(record) =>
            record.record_key === route.selectedRecordKey &&
            record.kind === "creature" ? (
              <AddToRecordButton
                key={record.record_key}
                recordKey={record.record_key}
                record={record}
                encounterOnly
              />
            ) : null
          }
          onClearSelection={() => {
            entryNote.finish();
            selection.cancel();
            reading.select(null);
            void atlasRouter.navigate({
              ...listDestination({
                slug: route.slug,
                selectedRecordKey: null,
                query: listQuery,
              }),
              replace: true,
              resetScroll: false,
              state: true,
            });
          }}
          readerStatus={
            !narrow && hasReferenceSelectionStatus(selection.current) ? (
              <ReferenceSelectionStatus selection={selection} />
            ) : undefined
          }
          selectedRecordKey={route.selectedRecordKey}
          removedSelectionKey={removedSelectionKey}
          readerFooter={
            entryNote.entry && !(narrow && entryNote.detached)
              ? {
                  expanded: entryNote.expanded && !noteHidden,
                  content: (
                    <ListEntryNoteEditor state={entryNote} hidden={noteHidden} />
                  ),
                }
              : undefined
          }
          resultsLabel="Saved records"
          resultsIdentity={listView?.items}
          resultsLoading={listLoading || list.isFetching}
          renderResultsPaneHeader={(actions) =>
            listView && (
              <FilterControls
                allowProgressionFrom
                filterState={{
                  search: filters,
                  acceptedSearchSubmission,
                  setSearch: changeFilters,
                  filterEditor: filterDiscovery.filterEditor,
                  refreshFilterInformation: filterDiscovery.refreshFilterInformation,
                  filterApplicabilityCurrent:
                    filterDiscovery.filterApplicabilityCurrent,
                  filterCountsEnabled: filterDiscovery.filterCountsEnabled,
                  filterCountQueryKey: filterDiscovery.filterCountQueryKey,
                  filterDiscoveryContext: filterDiscovery.filterDiscoveryContext,
                  vocabularyScope: filterDiscovery.vocabularyScope,
                  filterDiscoveryLoading: filterDiscovery.loading,
                  filterDiscoveryError: filterDiscovery.errorMessage,
                }}
                pane={{
                  narrow,
                  summary: (
                    <div className="list-results-summary">
                      {narrow && hasReferenceSelectionStatus(selection.current) ? (
                        <ReferenceSelectionStatus selection={selection} />
                      ) : (
                        <span className="list-results-count" role="status">
                          {resultCount}
                        </span>
                      )}
                      <ResultSortControl
                        compact
                        search={filters}
                        surface="saved_list"
                        setSearch={changeFilters}
                      />
                      {actions}
                    </div>
                  ),
                }}
              />
            )
          }
        >
          <ListItemsPane
            error={removeItem.error}
            reorderError={reorderItem.error}
            mutating={
              paused ||
              archive.pending ||
              reorderItem.isPending ||
              removeItem.isPending ||
              list.isPlaceholderData ||
              Boolean(list.error)
            }
            items={listView?.items ?? []}
            loading={listLoading || list.isFetching}
            unavailable={Boolean(list.error && !listView)}
            filtered={narrowed}
            removingKey={removeItem.isPending ? removeItem.variables : null}
            selectedRecordKey={route.selectedRecordKey}
            itemHref={(recordKey) =>
              destinationHref(
                listDestination({
                  slug: route.slug,
                  selectedRecordKey: recordKey,
                  query: listQuery,
                }),
                atlasRouter,
              )
            }
            onRemove={(key) => removeItem.mutateAsync(key)}
            onReorder={
              canReorder
                ? async (recordKey, targetRecordKey, placement) => {
                    await reorderItem.mutateAsync({
                      recordKey,
                      targetRecordKey,
                      placement,
                    });
                    return true;
                  }
                : undefined
            }
            onSelect={(recordKey) => {
              setRemovedSelectionKey(undefined);
              const item = listView?.items.find(
                (item) => item.record_key === recordKey,
              );
              void selection.select({
                request: { navigation: rootNavigation(recordKey) },
                name: item?.record?.title ?? item?.snapshot.title ?? "record",
                generation: null,
                commit: () =>
                  atlasRouter.navigate({
                    ...listDestination({
                      slug: route.slug,
                      selectedRecordKey: recordKey,
                      query: listQuery,
                    }),
                    resetScroll: false,
                    state: rememberReturnOrigin(atlasRouter),
                  }),
              });
            }}
          />
        </BrowseReader>
      </main>
    </ReferenceHelpHost>
  );
}
