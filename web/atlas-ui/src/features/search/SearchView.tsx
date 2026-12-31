import { SpellMatches, SpellSearchScopeChip } from "../../shared/search/SpellSearch";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { useRouter, type HistoryState } from "@tanstack/react-router";
import {
  FILTER_URL_RESET_NOTICE,
  useFilterUrlRecovery,
} from "../../shared/filters/useFilterUrlRecovery";
import { usePageTitle } from "../../shared/browser/usePageTitle";
import { Alert, Button, Spin, type InputRef } from "antd";
import { AddToRecordButton } from "../record-actions/AddToRecordButton";
import {
  FilterControls,
  type AdvancedFiltersHandle,
} from "../../shared/filters/FilterPanel";
import { ReferenceBrowser } from "../../shared/records/ReferenceBrowser";
import { ResultPaneHeader, searchResultsCaption } from "./ResultPaneHeader";
import { LoadingStatus, useDelayedLoading } from "../../shared/ui/LoadingStatus";
import type { SearchResultRow } from "../../generated/atlas";
import type { SearchWorkspaceState } from "./useSearchWorkspace";
import { appError } from "../../shared/feedback/errorMessages";
import {
  SimilarityFailure,
  type ComparisonControl,
} from "../../shared/search/SimilarityFailure";
import { searchSeed, sameSimilaritySeed } from "../../shared/search/similaritySource";
import {
  SearchSettings,
  type SearchSettingsHandle,
} from "../../shared/search/SearchSettings";
import { SearchProfileNotice } from "../../shared/search/SearchProfileNotice";
import { effectiveMatchDisplay } from "../../shared/search/searchPreferences";
import { useSearchProfile } from "../../shared/search/SearchProfileContext";
import {
  encodeOffer,
  hasExecutableSearch,
  INVALID_SIMILARITY_SOURCE,
} from "../../shared/filters/searchState";
import { ReferenceHelpHost } from "../../shared/records/ReferenceHelpHost";
import { SearchResultsTable } from "./SearchResultsTable";
import { useSearchTablePreview } from "./useSearchTablePreview";
import { SearchMatchContext } from "../../shared/records/SearchMatchContext";
import { searchResultKey } from "../../shared/records/searchResultIdentity";
import { ReaderMatchNavigation } from "../../shared/records/ReaderMatchNavigation";

export function SearchView({
  workspace,
  historyState = {},
}: {
  workspace: SearchWorkspaceState;
  historyState?: Pick<
    HistoryState,
    "atlasSearchReset" | "atlasFilterResetNotice" | "atlasComparisonControl"
  >;
}) {
  const atlasRouter = useRouter();
  const selected = workspace.reading.detail?.record;
  const tabTitle =
    selected?.record_key === workspace.selectedRecordKey ? selected?.title : undefined;
  usePageTitle("Search", tabTitle);
  useFilterUrlRecovery(workspace.search, workspace.recoverFilterUrl);
  const reset = {
    token: historyState.atlasSearchReset,
    notice: historyState.atlasFilterResetNotice,
  };
  const profile = useSearchProfile();
  const hasCriteria = hasExecutableSearch(workspace.search);
  const failed = Boolean(
    workspace.resultsFailed ||
    workspace.errorMessage ||
    workspace.search.filterError ||
    profile.error,
  );
  const pending = failed
    ? undefined
    : (workspace.resultsPending ??
      (hasCriteria && profile.loading ? "search" : undefined));
  const showProgress = useDelayedLoading(Boolean(pending));
  const seed = useMemo(
    () =>
      workspace.search.filterError === INVALID_SIMILARITY_SOURCE
        ? null
        : searchSeed(workspace.search),
    [workspace.search],
  );
  const settings = useRef<SearchSettingsHandle>(null);
  const filters = useRef<AdvancedFiltersHandle>(null);
  const searchInput = useRef<InputRef>(null);
  const [draftCurrent, setDraftCurrent] = useState(true);
  const recovery = draftCurrent && !failed ? workspace.recoveryAction : undefined;
  function applyRecovery(query?: string) {
    if (!recovery) return;
    if (query === undefined) filters.current?.clearAllForRecovery();
    else workspace.setSearch({ ...workspace.search, query }, "recover");
    searchInput.current?.focus({ preventScroll: true });
  }
  function openControl(control: ComparisonControl, recordHistory = true) {
    if (control === "filters") filters.current?.open();
    else settings.current?.open(control, recordHistory);
  }
  const request = historyState.atlasComparisonControl;
  useEffect(() => {
    if (!request || !sameSimilaritySeed(request.seed, seed)) return;
    openControl(request.open, false);
    void atlasRouter.navigate({
      to: ".",
      search: true,
      replace: true,
      resetScroll: false,
      state: (state) => ({ ...state, atlasComparisonControl: undefined }),
    });
  }, [request, seed, atlasRouter]);
  const page = workspace.resultPage;
  const scope = workspace.search.spellOffer;
  const choice = page?.spell_offer?.source.choice;
  const checkedOffer =
    scope &&
    page?.artifact_generation === scope.artifact_generation &&
    choice?.visit_scope === scope.visit_scope &&
    choice.subject.kind === "requirement" &&
    choice.subject.key === scope.key
      ? page.spell_offer
      : undefined;
  const early = workspace.earlyExactMatches;
  const table = workspace.resultTable;
  const tableRows = table?.rows;
  const tableLayout = table?.tableLayout ?? false;
  const workspaceElement = useRef<HTMLElement>(null);
  const pendingViewFocus = useRef<{ table: boolean; opener: HTMLElement } | undefined>(
    undefined,
  );
  function changeResultView(nextTable: boolean) {
    const toggle = workspaceElement.current?.querySelector<HTMLElement>(
      "[data-results-view-toggle]",
    );
    const active = toggle?.ownerDocument.activeElement;
    if (
      toggle &&
      active instanceof HTMLElement &&
      (active === toggle.ownerDocument.body || toggle.contains(active))
    )
      pendingViewFocus.current = { table: nextTable, opener: active };
    else pendingViewFocus.current = undefined;
    table?.setShowTable(nextTable);
  }
  useLayoutEffect(() => {
    const pending = pendingViewFocus.current;
    if (!pending) return;
    if (pending.table !== Boolean(table?.showTable)) {
      pendingViewFocus.current = undefined;
      return;
    }
    if (pending.table !== tableLayout) return;
    pendingViewFocus.current = undefined;
    const { activeElement, body } = pending.opener.ownerDocument;
    if (activeElement === body || activeElement === pending.opener)
      workspaceElement.current
        ?.querySelector<HTMLInputElement>("[data-results-view-toggle] input:checked")
        ?.focus({ preventScroll: true });
  }, [table?.showTable, tableLayout]);
  const generation = page?.artifact_generation ?? early?.artifact_generation;
  const tablePreview = useSearchTablePreview({
    tableLayout,
    active: Boolean(
      table?.active && !workspace.resultsRecovering && !workspace.resultsPaused,
    ),
    generation: generation ?? workspace.referenceGeneration ?? undefined,
    selectedRecordKey: workspace.selectedRecordKey,
    reading: workspace.reading,
    workspaceElement,
  });
  const tableStatus = table?.error ? (
    <ErrorNotice
      className="search-results-table__failure"
      compact
      error={table.error}
      title="Unable to load table"
      action={
        <Button size="small" onClick={table.retry}>
          Retry
        </Button>
      }
    />
  ) : table?.loading ? (
    <LoadingStatus label="Loading table…" className="search-results-table__loading" />
  ) : undefined;
  const rows = useMemo<SearchResultRow[]>(
    () =>
      page?.rows ??
      early?.matches.map(({ record }) => ({
        record,
        matches: [],
        relationship_evidence: [],
      })) ??
      [],
    [page, early],
  );
  const pendingLabel = showProgress
    ? searchProgressLabel(pending, workspace)
    : undefined;
  const settledAnnouncement =
    !failed && page
      ? page.page.total === 0
        ? "0 results"
        : `Page ${page.page.number}, ${searchResultsCaption(workspace)}`
      : undefined;
  const mode = page?.mode;
  const matchDisplay = effectiveMatchDisplay(
    profile.preferences.matchDisplay,
    mode?.kind === "similar_records",
  );
  const query = mode?.kind === "text_search" ? mode.query : undefined;
  const drawerDetail = tablePreview.preview.detail;
  const evidenceRow =
    tablePreview.rootKey &&
    drawerDetail?.record.record_key === tablePreview.rootKey &&
    drawerDetail?.artifact_generation === page?.artifact_generation &&
    !drawerDetail?.selected.embedded_path.length &&
    !drawerDetail?.selected.field &&
    !drawerDetail?.selected.passage &&
    !tablePreview.preview.readingHistory.canGoBack
      ? page?.rows.find((row) => row.record.record_key === tablePreview.rootKey)
      : undefined;
  const readingContext =
    evidenceRow && !workspace.evidencePending ? (
      <ReaderMatchNavigation.Provider
        value={(navigation, anchor) =>
          tablePreview.preview.open(navigation.record_key, anchor, navigation)
        }
      >
        <SearchMatchContext
          row={evidenceRow}
          matchDisplay={matchDisplay}
          showSmallerWeights={profile.preferences.showSmallerWeights}
          query={query}
          clauses={page?.relationship_clauses}
          filter={workspace.resultFilter}
          generation={page?.artifact_generation}
          onRefresh={workspace.refreshResults}
        />
      </ReaderMatchNavigation.Provider>
    ) : undefined;
  const acknowledged =
    page &&
    mode?.kind === "similar_records" &&
    sameSimilaritySeed(
      mode.source?.seed ?? { kind: "record", record_key: mode.seed.record_key },
      seed,
    )
      ? {
          title: mode.source?.title ?? mode.seed.title,
          parentTitle: mode.seed.title,
        }
      : undefined;
  const rankingCode = appError(workspace.resultsError)?.code;
  const source = workspace.similaritySource;
  const identityCode = appError(source?.error)?.code;
  const missing =
    identityCode === "record_not_found" || rankingCode === "record_not_found";
  const stale =
    identityCode === "similarity_source_stale" ||
    rankingCode === "similarity_source_stale";
  const seedTitle =
    !missing && !stale
      ? (source?.data?.source.title ?? acknowledged?.title)
      : undefined;
  const similarTitle =
    seedTitle ??
    (missing
      ? "Record unavailable"
      : stale
        ? "Source changed"
        : source?.error
          ? "Couldn’t load source name"
          : "Loading record…");
  const resultsFailure = workspace.errorMessage && (
    <ErrorNotice
      error={workspace.resultsError ?? workspace.errorMessage}
      title="Unable to update results"
      description={workspace.errorMessage}
      action={
        <Button
          loading={workspace.resultsRecovering}
          onClick={() =>
            workspace.resultsPaused
              ? void workspace.refreshResults()
              : workspace.refresh()
          }
        >
          {workspace.resultsPaused ? "Refresh results" : "Retry"}
        </Button>
      }
    />
  );
  return (
    <ReferenceHelpHost generation={workspace.filterEditor?.artifact_generation}>
      <main className="search-workspace" ref={workspaceElement}>
        <div role="status" className="sr-only" aria-label={pendingLabel}>
          {pendingLabel ?? settledAnnouncement}
        </div>
        {reset.notice && (
          <Alert
            type="info"
            showIcon
            title={FILTER_URL_RESET_NOTICE}
            closable={{
              onClose: () =>
                void atlasRouter.navigate({
                  to: ".",
                  search: true,
                  replace: true,
                  resetScroll: false,
                  state: (state) => ({ ...state, atlasFilterResetNotice: false }),
                }),
            }}
          />
        )}
        <FilterControls
          searchScope={
            scope && (
              <SpellSearchScopeChip
                key={encodeOffer(scope)}
                scope={scope}
                search={workspace.search}
                offer={checkedOffer}
                unavailable={
                  workspace.resultsFailed ||
                  (!!page && !checkedOffer) ||
                  (!!workspace.referenceGeneration &&
                    scope.artifact_generation !== workspace.referenceGeneration)
                }
                profile={profile.id ?? profile.pendingUrlProfile}
                onRemove={() => searchInput.current?.focus({ preventScroll: true })}
              />
            )
          }
          allowProgressionFrom
          key={reset.token ?? "search"}
          ref={filters}
          filterState={workspace}
          searchInputError={workspace.searchInputError}
          nameSuggestions={workspace.nameSuggestions}
          searchInputRef={searchInput}
          onSearchDraftCurrentChange={setDraftCurrent}
          layout="toolbar"
          collapseToolbar
          scopedToolbar
          similarSearch={
            seed
              ? {
                  title: similarTitle,
                  seed,
                  onSearch: workspace.refresh,
                  onClear: () =>
                    workspace.setSearch({
                      ...workspace.search,
                      query: "",
                      similarSeed: null,
                      similarLocation: undefined,
                      mode: "browse",
                    }),
                }
              : undefined
          }
          searchRowEnd={
            <SearchSettings
              ref={settings}
              search={workspace.search}
              seedTitle={seedTitle}
              seed={seed}
              generation={
                workspace.referenceGeneration ??
                workspace.resultPage?.artifact_generation
              }
              disabled={profile.keywordSearch && Boolean(workspace.search.similarSeed)}
              onApply={(next, model) =>
                workspace.applySettings
                  ? workspace.applySettings(next, model)
                  : workspace.setSearch(next)
              }
            />
          }
        />
        <div className="search-workspace__profile">
          <SearchProfileNotice
            similar={Boolean(workspace.search.similarSeed)}
            showKeyword
            rerunSemantic={workspace.rerunSemantic}
          />
        </div>
        {seed && source?.error && !seedTitle && !missing && !stale && (
          <ErrorNotice
            error={source.error}
            title="Unable to load comparison source"
            action={
              <Button onClick={() => void source.refetch()}>Retry source lookup</Button>
            }
          />
        )}
        {seed && (workspace.resultsError || ((missing || stale) && source?.error)) ? (
          <SimilarityFailure
            seed={seed}
            search={workspace.search}
            error={
              identityCode === "record_not_found" ||
              identityCode === "similarity_source_stale"
                ? source?.error
                : workspace.resultsError
            }
            generation={
              workspace.referenceGeneration ?? source?.data?.artifact_generation
            }
            parentTitle={source?.data?.source.parent_title ?? acknowledged?.parentTitle}
            onRecover={(next, open) => {
              if (open) openControl(open);
              else workspace.setSearch(next);
            }}
            fallback={resultsFailure}
          />
        ) : (
          resultsFailure
        )}
        <SpellMatches.Provider value={checkedOffer}>
          <ReferenceBrowser
            clearBesideSelection
            searchCards
            previewOnEnter
            showReaderPrompt={rows.length > 0}
            emptyMessage={
              failed
                ? null
                : hasCriteria
                  ? workspace.resultPage
                    ? workspace.resultPage.page.total === 0
                      ? "No matching records."
                      : null
                    : null
                  : "Search or choose filters."
            }
            rows={rows}
            resultsLayout={tableLayout ? "table" : "list"}
            resultsStatus={tableStatus}
            renderResults={
              tableLayout
                ? (rowAction, onPreview) =>
                    tableRows && (
                      <SearchResultsTable
                        rows={rows}
                        factsByKey={tableRows}
                        selectedRecordKey={tablePreview.rootKey ?? null}
                        rowAction={rowAction}
                        onPreview={onPreview}
                      />
                    )
                : undefined
            }
            recordPreview={{
              preview: tablePreview.preview,
              readingContext,
              fallbackFocus: tablePreview.rootKey
                ? () => tablePreview.fallbackFocus(tablePreview.rootKey!)
                : undefined,
            }}
            showMatchContext={!workspace.evidencePending}
            matchDisplay={matchDisplay}
            showSmallerWeights={profile.preferences.showSmallerWeights}
            query={query}
            relationshipClauses={workspace.resultPage?.relationship_clauses}
            filter={workspace.resultFilter}
            generation={generation}
            onRefreshResults={workspace.refreshResults}
            resultsBusy={Boolean(pending && !early && pending !== "evidence")}
            suspendResultsScroll={pending === "search"}
            restoreResultsFocusOnRemoval
            resultsFooter={
              pending === "search" && (
                <div
                  className={early ? "reference-loading-more" : "reference-loading"}
                  aria-hidden="true"
                  style={{ visibility: showProgress ? undefined : "hidden" }}
                >
                  <Spin size="small" /> {early ? "Loading more results…" : "Searching…"}
                </div>
              )
            }
            readerStatus={pending === "evidence" ? pendingLabel : undefined}
            selectedRecordKey={tableLayout ? null : workspace.selectedRecordKey}
            selectedResultKey={tableLayout ? null : workspace.selectedResultKey}
            onSelect={(row, request, anchor) => {
              if (tableLayout)
                tablePreview.open(row.record.record_key, anchor, request.navigation);
              else
                workspace.selectRecord(
                  row.record.record_key,
                  request,
                  early?.artifact_generation,
                  searchResultKey(row),
                );
            }}
            onClearSelection={
              tableLayout ? undefined : () => workspace.selectRecord(null)
            }
            reading={workspace.reading}
            positions={workspace.positions}
            resultsHeader={
              <ResultPaneHeader
                workspace={workspace}
                onViewChange={changeResultView}
                pendingLabel={
                  pending === "search" || pending === "evidence"
                    ? undefined
                    : pendingLabel
                }
              >
                {recovery && (
                  <div
                    className="search-recovery"
                    role="group"
                    aria-label="Search suggestions"
                  >
                    <span role="status">
                      {recovery.kind === "clear_filters"
                        ? "An exact match is outside your filters."
                        : "Did you mean?"}
                    </span>
                    <div className="search-recovery__actions">
                      {recovery.kind === "clear_filters" ? (
                        <Button type="link" onClick={() => applyRecovery()}>
                          Clear filters
                        </Button>
                      ) : (
                        recovery.queries.map((query) => (
                          <Button
                            key={query}
                            type="link"
                            onClick={() => applyRecovery(query)}
                          >
                            {query}
                          </Button>
                        ))
                      )}
                      {workspace.dismissRecovery && (
                        <Button
                          type="text"
                          size="small"
                          aria-label="Dismiss search suggestion"
                          onClick={() => {
                            workspace.dismissRecovery?.();
                            searchInput.current?.focus({ preventScroll: true });
                          }}
                        >
                          Dismiss
                        </Button>
                      )}
                    </div>
                  </div>
                )}
              </ResultPaneHeader>
            }
            recordActions={(record) => (
              <AddToRecordButton
                key={record.record_key}
                recordKey={record.record_key}
                record={record}
              />
            )}
          />
        </SpellMatches.Provider>
      </main>
    </ReferenceHelpHost>
  );
}

function searchProgressLabel(
  pending: SearchWorkspaceState["resultsPending"],
  workspace: SearchWorkspaceState,
) {
  switch (pending) {
    case "search":
      return workspace.earlyExactMatches ? "Loading more results…" : "Searching…";
    case "page":
      return `Loading page ${workspace.pageNumber}…`;
    case "page-size":
      return `Changing to ${workspace.search.pageSize} per page…`;
    case "sort":
      return "Sorting results…";
    case "refresh":
      return "Updating results…";
    case "evidence":
      return "Loading match explanations…";
  }
}
