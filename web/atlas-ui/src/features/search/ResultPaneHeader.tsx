import { Segmented, Select } from "antd";
import type { ReactNode } from "react";
import { PageNavigation } from "../../shared/search/PageNavigation";
import type { SearchWorkspaceState } from "./useSearchWorkspace";
import { ResultSortControl } from "../../shared/search/ResultSortControl";

export function searchResultsCaption(workspace: SearchWorkspaceState) {
  const { resultPage, earlyExactMatches } = workspace;
  const page = resultPage?.page;
  if (earlyExactMatches && earlyExactMatches.total > earlyExactMatches.matches.length)
    return `${earlyExactMatches.matches.length} of ${earlyExactMatches.total} exact matches`;
  if (!page) return "Results";
  if (resultPage.mode.kind === "similar_records") return "Top matches";
  if (resultPage.coverage?.exhaustive === false)
    return `Top ${page.total.toLocaleString()} matches`;
  return `${page.total.toLocaleString()} ${page.total === 1 ? "record" : "records"}`;
}

export function ResultPaneHeader({
  workspace,
  pendingLabel,
  onViewChange,
  children,
}: {
  workspace: SearchWorkspaceState;
  pendingLabel?: string;
  onViewChange?: (table: boolean) => void;
  children?: ReactNode;
}) {
  const page = workspace.resultPage?.page;
  const pagerPending =
    workspace.resultsPending === "page" ||
    workspace.resultsPending === "page-size" ||
    workspace.resultsPending === "sort";
  const pagerDisabled = workspace.resultsPaused || workspace.resultsRecovering;

  return (
    <div className="result-pane-header search-results-toolbar">
      <span className="search-results-toolbar__caption">
        {searchResultsCaption(workspace)}
      </span>
      {pendingLabel && (
        <span
          className="search-results-toolbar__status"
          data-retained-page={pagerPending || undefined}
          aria-hidden="true"
        >
          {pendingLabel}
        </span>
      )}
      {page && page.total > 0 && (
        <PageNavigation
          page={page}
          disabled={pagerDisabled}
          pending={pagerPending}
          onChange={workspace.setPageNumber}
        />
      )}
      <div className="pager pager--compact">
        <ResultSortControl
          search={workspace.search}
          setSearch={workspace.setSearch}
          disabled={workspace.resultsRecovering}
        />
        {workspace.resultTable && (
          <Segmented<"list" | "table">
            aria-label="Result view"
            data-results-view-toggle
            size="small"
            value={workspace.resultTable.showTable ? "table" : "list"}
            options={[
              { value: "list", label: "List" },
              { value: "table", label: "Table" },
            ]}
            onChange={(view) => {
              const table = view === "table";
              if (onViewChange) onViewChange(table);
              else workspace.resultTable?.setShowTable(table);
            }}
          />
        )}
        {page && page.total > 0 && (
          <Select
            aria-label="Records per page"
            aria-disabled={pagerPending || undefined}
            open={pagerPending ? false : undefined}
            size="small"
            style={{ width: 128 }}
            disabled={pagerDisabled}
            value={page.size}
            options={[10, 25, 50, 100].map((value) => ({
              value,
              label: value + " / page",
            }))}
            onChange={(pageSize) => {
              if (!pagerPending) workspace.setSearch({ ...workspace.search, pageSize });
            }}
          />
        )}
      </div>
      {children}
    </div>
  );
}
