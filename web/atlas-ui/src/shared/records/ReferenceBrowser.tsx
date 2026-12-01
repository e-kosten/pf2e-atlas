import { ReferenceHelpHost, type ReferencePreviewOptions } from "./ReferenceHelpHost";
import { DEFAULT_MATCH_DISPLAY, type MatchDisplay } from "../search/searchPreferences";
import { Empty } from "antd";
import { LoadingStatus } from "../ui/LoadingStatus";
import type { ReactNode } from "react";
import type {
  RelationshipClauseSummaryView,
  RecordSummaryView,
  SearchResultRow,
} from "../../generated/atlas";
import { type BrowsePositions } from "./useBrowsePositions";
import {
  rootNavigation,
  type ReadingRequest,
  type ReferenceReading,
} from "./useReferenceReading";
import { BrowseReader } from "./BrowseReader";
import type { ReaderFooter } from "./ReferenceReader";
import { ReferenceResult } from "./ReferenceResult";
import { SearchMatchContext } from "./SearchMatchContext";
import { searchResultKey } from "./searchResultIdentity";
export function ReferenceBrowser({
  rows,
  loading = false,
  resultsBusy = loading,
  suspendResultsScroll = false,
  restoreResultsFocusOnRemoval = false,
  selectedRecordKey,
  selectedResultKey = selectedRecordKey,
  onSelect,
  reading,
  resultsHeader,
  clearBesideSelection = false,
  recordActions,
  readerStatus,
  onReaderClose,
  onClearSelection,
  emptyMessage = "No matching records",
  positions,
  disabled = false,
  relationshipClauses,
  filter,
  generation,
  onRefreshResults,
  query,
  matchDisplay = DEFAULT_MATCH_DISPLAY,
  showSmallerWeights = false,
  searchCards = false,
  observeWidth,
  showRelated,
  showReaderPrompt = true,
  previewOnEnter,
  readerFooter,
  showMatchContext = true,
  loadingLabel = "Searching…",
  resultsFooter,
  resultsStatus,
  resultsLayout,
  renderResults,
  recordPreview,
}: {
  rows: SearchResultRow[];
  query?: string;
  matchDisplay?: MatchDisplay;
  showSmallerWeights?: boolean;
  searchCards?: boolean;
  loading?: boolean;
  resultsBusy?: boolean;
  suspendResultsScroll?: boolean;
  restoreResultsFocusOnRemoval?: boolean;
  selectedRecordKey: string | null;
  selectedResultKey?: string | null;
  onSelect: (
    row: SearchResultRow,
    request: ReadingRequest,
    anchor?: HTMLElement,
  ) => void;
  reading: ReferenceReading;
  resultsHeader?: ReactNode;
  clearBesideSelection?: boolean;
  recordActions?: (record: RecordSummaryView) => ReactNode;
  readerStatus?: ReactNode;
  onReaderClose?: () => void;
  onClearSelection?: () => void;
  emptyMessage?: string | null;
  positions?: BrowsePositions;
  disabled?: boolean;
  relationshipClauses?: RelationshipClauseSummaryView[];
  filter?: import("../../generated/atlas").QueryPredicate | null;
  generation?: string;
  onRefreshResults?: () => Promise<void>;
  observeWidth?: boolean;
  showRelated?: boolean;
  showReaderPrompt?: boolean;
  previewOnEnter?: boolean;
  readerFooter?: ReaderFooter;
  showMatchContext?: boolean;
  loadingLabel?: string;
  resultsFooter?: ReactNode;
  resultsStatus?: ReactNode;
  resultsLayout?: "list" | "table";
  renderResults?: (
    rowAction: ReactNode,
    onPreview: (row: SearchResultRow, anchor: HTMLElement) => void,
  ) => ReactNode;
  recordPreview?: ReferencePreviewOptions;
}) {
  const selected = rows.find((row) => searchResultKey(row) === selectedResultKey);
  const detail = reading.detail;
  function previewRow(row: SearchResultRow, anchor: HTMLElement) {
    onSelect(
      row,
      {
        navigation:
          row.journal_page?.navigation ?? rootNavigation(row.record.record_key),
      },
      anchor,
    );
  }
  const showContext =
    showMatchContext &&
    selected &&
    detail &&
    detail.record.record_key === selected.record.record_key &&
    detail.artifact_generation === generation &&
    !detail.selected.embedded_path.length &&
    !detail.selected.field &&
    !detail.selected.passage;
  return (
    <ReferenceHelpHost
      generation={generation}
      recordActions={recordActions}
      recordPreview={recordPreview}
    >
      <BrowseReader
        reading={reading}
        selectedRecordKey={selectedRecordKey}
        selectedResultKey={selectedResultKey}
        resultsHeader={resultsHeader}
        resultsStatus={resultsStatus}
        resultsLayout={resultsLayout}
        resultsLabel="Search results"
        resultsIdentity={rows}
        resultsLoading={resultsBusy}
        suspendResultsScroll={suspendResultsScroll}
        restoreResultsFocusOnRemoval={restoreResultsFocusOnRemoval}
        recordActions={recordActions}
        readerStatus={readerStatus}
        onReaderClose={onReaderClose}
        onClearSelection={onClearSelection}
        clearSelectionDisabled={disabled}
        narrowClearPlacement={
          clearBesideSelection ? (selected ? "row" : "header") : undefined
        }
        positions={positions}
        observeWidth={observeWidth}
        showRelated={showRelated}
        readerEmptyMessage={showReaderPrompt ? undefined : null}
        readerFooter={readerFooter}
        readerContext={
          showContext ? (
            <SearchMatchContext
              row={selected}
              matchDisplay={matchDisplay}
              showSmallerWeights={showSmallerWeights}
              query={query}
              clauses={relationshipClauses}
              filter={filter}
              generation={generation}
              onRefresh={onRefreshResults}
            />
          ) : undefined
        }
      >
        {(rowAction) => (
          <>
            {loading && !rows.length ? (
              <LoadingStatus className="reference-loading" label={loadingLabel} />
            ) : !rows.length && emptyMessage ? (
              <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description={emptyMessage} />
            ) : null}
            {renderResults
              ? renderResults(rowAction, previewRow)
              : rows.map((row) => (
                  <ReferenceResult
                    key={searchResultKey(row)}
                    row={row}
                    actions={selected === row ? rowAction : null}
                    searchCard={searchCards}
                    relationshipClauses={relationshipClauses}
                    filter={filter}
                    generation={generation}
                    onRefreshResults={onRefreshResults}
                    selected={row === selected}
                    disabled={disabled}
                    previewOnEnter={previewOnEnter}
                    onOpenPage={
                      query ? (navigation) => onSelect(row, { navigation }) : undefined
                    }
                    onPreview={(anchor) => previewRow(row, anchor)}
                  />
                ))}
            {resultsFooter}
          </>
        )}
      </BrowseReader>
    </ReferenceHelpHost>
  );
}
