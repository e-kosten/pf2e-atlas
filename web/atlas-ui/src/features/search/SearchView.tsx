import { useEffect, useMemo, useRef } from "react";
import { useAtlasRouter } from "../../app/router";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { type HistoryState } from "@tanstack/react-router";
import {
  FILTER_URL_RESET_NOTICE,
  useFilterUrlRecovery,
} from "../../shared/filters/useFilterUrlRecovery";
import { usePageTitle } from "../../shared/browser/usePageTitle";
import { Alert, Button, Spin } from "antd";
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
  hasExecutableSearch,
  INVALID_SIMILARITY_SOURCE,
} from "../../shared/filters/searchState";
import { ReferenceHelpHost } from "../../shared/records/ReferenceHelpHost";
import { SearchResultsTable } from "./SearchResultsTable";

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
  const atlasRouter = useAtlasRouter();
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
  function openControl(control: ComparisonControl) {
    if (control === "filters") filters.current?.open();
    else settings.current?.open(control);
  }
  const request = historyState.atlasComparisonControl;
  useEffect(() => {
    if (!request || !sameSimilaritySeed(request.seed, seed)) return;
    openControl(request.open);
    void atlasRouter.navigate({
      to: ".",
      search: true,
      replace: true,
      resetScroll: false,
      state: (state) => ({ ...state, atlasComparisonControl: undefined }),
    });
  }, [request, seed, atlasRouter]);
  const page = workspace.resultPage;
  const early = workspace.earlyExactMatches;
  const table = workspace.resultTable;
  const tableRows = table?.rows;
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
      <main className="search-workspace">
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
          key={reset.token ?? "search"}
          ref={filters}
          filterState={workspace}
          searchInputError={workspace.searchInputError}
          nameSuggestions={workspace.nameSuggestions}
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
          resultsLayout={tableRows ? "table" : "list"}
          resultsStatus={tableStatus}
          renderResults={
            tableRows
              ? (rowAction, onPreview) => (
                  <SearchResultsTable
                    rows={rows}
                    factsByKey={tableRows}
                    selectedRecordKey={workspace.selectedRecordKey}
                    rowAction={rowAction}
                    onPreview={onPreview}
                  />
                )
              : undefined
          }
          showMatchContext={!workspace.evidencePending}
          matchDisplay={effectiveMatchDisplay(
            profile.preferences.matchDisplay,
            mode?.kind === "similar_records",
          )}
          showSmallerWeights={profile.preferences.showSmallerWeights}
          query={
            workspace.resultPage?.mode.kind === "text_search"
              ? workspace.resultPage.mode.query
              : undefined
          }
          relationshipClauses={workspace.resultPage?.relationship_clauses}
          filter={workspace.resultFilter}
          generation={page?.artifact_generation ?? early?.artifact_generation}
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
          selectedRecordKey={workspace.selectedRecordKey}
          onSelect={(row, request) =>
            workspace.selectRecord(
              row.record.record_key,
              request,
              early?.artifact_generation,
            )
          }
          onClearSelection={() => workspace.selectRecord(null)}
          reading={workspace.reading}
          positions={workspace.positions}
          resultsHeader={
            <ResultPaneHeader
              workspace={workspace}
              pendingLabel={
                pending === "search" || pending === "evidence"
                  ? undefined
                  : pendingLabel
              }
            />
          }
          recordActions={(record) => (
            <AddToRecordButton
              key={record.record_key}
              recordKey={record.record_key}
              record={record}
            />
          )}
        />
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
