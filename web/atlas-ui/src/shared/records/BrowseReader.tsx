import { useContextualBack } from "../../app/contextualBack";
import { useAtlasRouter } from "../../app/router";
import { isPrimaryActivation } from "../../app/navigation";
import { Button, Grid, Splitter } from "antd";
import { X } from "lucide-react";
import { PaneIconButton } from "../ui/actions/PaneAction";
import {
  useCallback,
  useLayoutEffect,
  useRef,
  useState,
  type ContextType,
  type ReactNode,
} from "react";
import { ReferenceReader, type ReaderFooter } from "./ReferenceReader";
import { useBrowsePositions, type BrowsePositions } from "./useBrowsePositions";
import { type ReferenceReading } from "./useReferenceReading";
import type { RecordSummaryView } from "../../generated/atlas";
import { BrowsePaneHeader } from "./BrowsePaneHeader";
import { ContextualRecordExploreLocation } from "./recordExploreLocation";
// The browse host owns layout, scroll and mobile return. Features own rows,
// queries, selection and mutation semantics; no search DTO is required here.
export function BrowseReader({
  children,
  resultsHeader,
  resultsStatus,
  resultsLayout,
  renderResultsPaneHeader,
  resultsLabel,
  resultsIdentity,
  resultsLoading,
  suspendResultsScroll = false,
  restoreResultsFocusOnRemoval = false,
  selectedRecordKey,
  selectedResultKey = selectedRecordKey,
  reading,
  recordActions,
  readerStatus,
  readerEmptyMessage,
  readerContext,
  onReaderClose,
  onClearSelection,
  clearSelectionDisabled,
  narrowClearPlacement,
  removedSelectionKey,
  readerFooter,
  positions,
  fullWidthUntilSelection = false,
  observeWidth = false,
  showRelated,
  exploreLocation,
  returnLabel,
  manageReaderHistory = true,
}: {
  children: ReactNode | ((rowAction: ReactNode) => ReactNode);
  resultsHeader?: ReactNode;
  resultsStatus?: ReactNode;
  resultsLayout?: "list" | "table";
  renderResultsPaneHeader?: (actions: ReactNode) => ReactNode;
  resultsLabel: string;
  resultsIdentity: unknown;
  resultsLoading: boolean;
  suspendResultsScroll?: boolean;
  restoreResultsFocusOnRemoval?: boolean;
  selectedRecordKey: string | null;
  selectedResultKey?: string | null;
  reading: ReferenceReading;
  readerContext?: ReactNode;
  recordActions?: (record: RecordSummaryView) => ReactNode;
  readerStatus?: ReactNode;
  readerEmptyMessage?: string | null;
  onReaderClose?: () => void;
  onClearSelection?: () => void;
  clearSelectionDisabled?: boolean;
  narrowClearPlacement?: "row" | "header";
  removedSelectionKey?: string;
  readerFooter?: ReaderFooter;
  positions?: BrowsePositions;
  fullWidthUntilSelection?: boolean;
  observeWidth?: boolean;
  showRelated?: boolean;
  exploreLocation?: ContextType<typeof ContextualRecordExploreLocation>;
  returnLabel?: string;
  manageReaderHistory?: boolean;
}) {
  const atlasRouter = useAtlasRouter();
  const tableLayout = resultsLayout === "table";
  const paneHeader = Boolean(renderResultsPaneHeader);
  const viewportNarrow = !Grid.useBreakpoint().lg;
  const browserRef = useRef<HTMLDivElement>(null);
  const [hostNarrow, setHostNarrow] = useState<boolean>();
  useLayoutEffect(() => {
    const host = browserRef.current;
    if (!observeWidth || !host) return;
    const measure = () => {
      if (host.clientWidth) setHostNarrow(host.clientWidth < 768);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(host);
    return () => observer.disconnect();
  }, [observeWidth]);
  const narrow = observeWidth ? (hostNarrow ?? viewportNarrow) : viewportNarrow;
  const [closedRequest, setClosedRequest] = useState<ReferenceReading["request"]>();
  const localPositions = useBrowsePositions();
  const saved = positions ?? localPositions;
  const listRef = useRef<HTMLDivElement>(null);
  const previousLayout = useRef(resultsLayout);
  const rowAnchor = useRef<ResultAnchor | undefined>(undefined);
  // Activity can keep this DOM while suspending its layout effects.
  const layoutActive = useRef(false);
  const navigationPending = useRef(false);
  useLayoutEffect(() => {
    layoutActive.current = true;
    navigationPending.current = false;
    return () => {
      layoutActive.current = false;
    };
  }, []);
  const beforePreview = useRef<HTMLElement | null>(null);
  const openingResult = useRef<{ key: string; index: number; href: string } | null>(
    null,
  );
  const focusedResult = useRef<HTMLElement | null>(null);
  const readerOpen =
    !tableLayout && reading.request !== null && closedRequest !== reading.request;
  const listOnly = fullWidthUntilSelection && !readerOpen;
  useLayoutEffect(() => {
    // Capture before route rendering removes scroll content. Native scroll events
    // may still be queued when the user immediately opens the full reference.
    const snapshot = () => {
      if (
        layoutActive.current &&
        !navigationPending.current &&
        !suspendResultsScroll &&
        listRef.current &&
        (!narrow || !readerOpen)
      )
        saved.saveList(listRef.current.scrollTop);
      navigationPending.current = true;
    };
    const before = atlasRouter.subscribe("onBeforeNavigate", snapshot);
    const resolved = atlasRouter.subscribe("onResolved", () => {
      navigationPending.current = false;
    });
    return () => {
      before();
      resolved();
    };
  }, [saved, narrow, readerOpen, atlasRouter, suspendResultsScroll]);
  useLayoutEffect(() => {
    const scroller = listRef.current;
    if (!scroller || suspendResultsScroll || (narrow && readerOpen)) return;
    const changed = previousLayout.current !== resultsLayout;
    previousLayout.current = resultsLayout;
    const anchor = changed ? rowAnchor.current : undefined;
    const row = anchor && resultRow(scroller, anchor.key);
    const savedTop = saved.readList();
    if (row && savedTop > 0) {
      scroller.scrollTop +=
        row.getBoundingClientRect().top - visibleResultsTop(scroller) - anchor.offset;
      saved.saveList(scroller.scrollTop);
    } else {
      scroller.scrollTop = savedTop;
    }
    if (resultsLayout) rowAnchor.current = firstVisibleResult(scroller);
  }, [resultsIdentity, resultsLayout, saved, narrow, readerOpen, suspendResultsScroll]);
  useLayoutEffect(() => {
    const focused = focusedResult.current;
    if (!focused || focused.isConnected) return;
    focusedResult.current = null;
    if ((!narrow || !readerOpen) && document.activeElement === document.body) {
      const scroller = listRef.current;
      const identity = resultIdentity(focused);
      const replacement =
        resultsLayout && identity ? resultLink(scroller, identity) : undefined;
      (replacement ?? scroller?.closest<HTMLElement>(".reference-results"))?.focus({
        preventScroll: true,
      });
    }
  }, [resultsIdentity, resultsLayout, narrow, readerOpen]);
  const restoreResultsFocus = useCallback(
    (removedKey?: string) => {
      requestAnimationFrame(() => {
        const original = beforePreview.current;
        const canFocus = (row: HTMLElement | null) =>
          row?.isConnected && (!removedKey || row.dataset.recordKey !== removedKey);
        const remaining =
          listRef.current?.querySelectorAll<HTMLElement>("[data-record-key]") ?? [];
        const selected = selectedResultKey
          ? resultLink(listRef.current, selectedResultKey)
          : undefined;
        const trigger = canFocus(original)
          ? original
          : ((selected && canFocus(selected) ? selected : undefined) ??
            Array.from(remaining).find(
              (row) => canFocus(row) && row.getAttribute("aria-current") === "true",
            ) ??
            Array.from(remaining).find(canFocus) ??
            listRef.current?.closest<HTMLElement>(".reference-results"));
        trigger?.focus({ preventScroll: true });
      });
    },
    [selectedResultKey],
  );
  function showResults() {
    onReaderClose?.();
    setClosedRequest(reading.request);
    restoreResultsFocus();
  }
  const paneBack = useContextualBack(
    (opened: ReferenceReading["request"]) => {
      if (opened) {
        if (!reading.request) reading.select(opened);
        setClosedRequest(undefined);
      } else {
        showResults();
      }
    },
    () => (readerOpen ? reading.request : null),
  );
  const enterReader = paneBack.enter;
  useLayoutEffect(() => {
    const pending = openingResult.current;
    if (!pending || !readerOpen || !narrow) return;
    const key = reading.request?.navigation.record_key;
    if (key !== pending.key) return;
    openingResult.current = null;
    const index = atlasRouter.history.location.state.__TSR_index;
    if (index === pending.index) enterReader(null, reading.request);
    else if (index === pending.index + 1) enterReader(null, reading.request, pending);
  }, [atlasRouter, enterReader, narrow, readerOpen, reading.request]);

  function rememberOpener(target: EventTarget) {
    const element =
      target instanceof Element
        ? target.closest<HTMLElement>("[data-record-key]")
        : null;
    if (element) {
      beforePreview.current = element;
      const key = element.dataset.recordKey;
      if (key && manageReaderHistory && narrow && !tableLayout && !readerOpen) {
        const { href, state } = atlasRouter.history.location;
        openingResult.current = { href, key, index: state.__TSR_index };
      }
    }
  }
  function closeReader() {
    if (paneBack.returnToBase()) return;
    showResults();
  }
  const handledRemoval = useRef<string | undefined>(undefined);
  useLayoutEffect(() => {
    if (!removedSelectionKey) handledRemoval.current = undefined;
    else if (
      !selectedRecordKey &&
      !readerOpen &&
      handledRemoval.current !== removedSelectionKey
    ) {
      handledRemoval.current = removedSelectionKey;
      restoreResultsFocus(removedSelectionKey);
    }
  }, [readerOpen, removedSelectionKey, restoreResultsFocus, selectedRecordKey]);
  const selectionActionsInIdentity = paneHeader && !narrow;
  function clearSelectionAction(labeled = false) {
    if (
      !onClearSelection ||
      !(selectedRecordKey || reading.request) ||
      (narrow && returnLabel)
    )
      return undefined;
    const clear = () => {
      onClearSelection();
      restoreResultsFocus();
    };
    if (labeled) {
      return (
        <Button size="small" disabled={clearSelectionDisabled} onClick={clear}>
          Clear selection
        </Button>
      );
    }
    return (
      <PaneIconButton
        outlined={selectionActionsInIdentity}
        label="Clear selection"
        icon={<X size={16} aria-hidden="true" />}
        disabled={clearSelectionDisabled}
        onClick={clear}
      />
    );
  }
  function toolbar(actions: ReactNode) {
    return (
      <BrowsePaneHeader
        className={
          narrow || tableLayout
            ? "reference-browser__toolbar reference-results__header"
            : "reference-browser__toolbar"
        }
      >
        {resultsHeader}
        <div className="reference-browser__reader-actions">{actions}</div>
      </BrowsePaneHeader>
    );
  }
  const resultsOnlyClear = !tableLayout && narrow && Boolean(narrowClearPlacement);
  const rowClear = resultsOnlyClear && narrowClearPlacement === "row";
  const resultsAction =
    tableLayout || rowClear ? null : clearSelectionAction(resultsOnlyClear);
  const rows =
    typeof children === "function"
      ? children(rowClear ? clearSelectionAction(true) : null)
      : children;
  const results = (
    <section
      className="reference-results"
      tabIndex={-1}
      aria-label={resultsLabel}
      onFocusCapture={
        restoreResultsFocusOnRemoval
          ? (event) => {
              focusedResult.current =
                event.target.closest<HTMLElement>("[data-record-key]") ?? null;
            }
          : undefined
      }
      onBlurCapture={
        restoreResultsFocusOnRemoval
          ? (event) => {
              if (event.relatedTarget) focusedResult.current = null;
            }
          : undefined
      }
      onClickCapture={(event) => {
        if (isPrimaryActivation(event)) rememberOpener(event.target);
      }}
      onKeyDownCapture={(event) => {
        if ((event.key === " " || event.key === "Enter") && isPrimaryActivation(event))
          rememberOpener(event.target);
      }}
    >
      {!renderResultsPaneHeader &&
        (narrow || tableLayout) &&
        (resultsHeader || resultsAction) &&
        toolbar(resultsAction)}
      {resultsStatus}
      <div
        className="reference-results__scroll"
        ref={listRef}
        aria-busy={paneHeader ? undefined : resultsLoading}
        onScroll={(event) => {
          if (
            layoutActive.current &&
            !navigationPending.current &&
            !suspendResultsScroll &&
            (!narrow || !readerOpen)
          )
            saved.saveList(event.currentTarget.scrollTop);
          if (resultsLayout)
            rowAnchor.current = firstVisibleResult(event.currentTarget);
        }}
      >
        {renderResultsPaneHeader ? (
          <>
            <div
              className="reference-results__controls"
              data-narrow={narrow || undefined}
            >
              {renderResultsPaneHeader(narrow ? resultsAction : null)}
            </div>
            <div aria-busy={resultsLoading}>{rows}</div>
          </>
        ) : (
          rows
        )}
      </div>
    </section>
  );
  const referenceReader = (
    <ReferenceReader
      emptyMessage={readerEmptyMessage}
      reading={reading}
      selectedRecordKey={selectedRecordKey}
      recordActions={recordActions}
      readerContext={readerContext}
      status={readerStatus}
      readerFooter={readerFooter}
      positions={saved}
      onResults={narrow ? closeReader : undefined}
      resultsReturnLabel={returnLabel}
      showRelated={showRelated}
      active={(!narrow || readerOpen) && !listOnly}
      selectionActions={resultsOnlyClear ? undefined : clearSelectionAction()}
      selectionActionsInIdentity={selectionActionsInIdentity}
      renderLayout={
        narrow && !paneHeader
          ? undefined
          : (actions, content, hasReaderActions) => (
              <>
                {!paneHeader && toolbar(actions)}
                <Splitter
                  styles={{
                    root: {
                      flex: 1,
                      minHeight: 0,
                      overflow: "clip",
                      display: narrow ? "block" : undefined,
                    },
                    panel: { overflow: "clip" },
                  }}
                >
                  <Splitter.Panel
                    defaultSize="35%"
                    min="25%"
                    max="55%"
                    resizable={!narrow && !listOnly}
                    style={
                      narrow
                        ? { height: "100%", display: readerOpen ? "none" : "block" }
                        : listOnly
                          ? { flexBasis: "100%" }
                          : undefined
                    }
                  >
                    {results}
                  </Splitter.Panel>
                  <Splitter.Panel
                    min="40%"
                    resizable={!narrow && !listOnly}
                    style={
                      narrow
                        ? { height: "100%", display: readerOpen ? "block" : "none" }
                        : listOnly
                          ? { display: "none" }
                          : undefined
                    }
                  >
                    {paneHeader ? (
                      <div className="reference-reader-column">
                        {hasReaderActions && (
                          <BrowsePaneHeader className="reference-reader__header">
                            {actions}
                          </BrowsePaneHeader>
                        )}
                        {content}
                      </div>
                    ) : (
                      content
                    )}
                  </Splitter.Panel>
                </Splitter>
              </>
            )
      }
    />
  );
  const reader = exploreLocation ? (
    <ContextualRecordExploreLocation value={exploreLocation}>
      {referenceReader}
    </ContextualRecordExploreLocation>
  ) : (
    referenceReader
  );
  return (
    <div
      ref={browserRef}
      className="reference-browser"
      data-list-only={listOnly || undefined}
      data-results-layout={tableLayout ? "table" : undefined}
      data-reading={narrow && readerOpen ? "true" : undefined}
    >
      {tableLayout ? (
        results
      ) : narrow && !paneHeader ? (
        <>
          <div className="reference-browser__pane" hidden={readerOpen}>
            {results}
          </div>
          <div className="reference-browser__pane" hidden={!readerOpen}>
            {reader}
          </div>
        </>
      ) : (
        reader
      )}
    </div>
  );
}

type ResultAnchor = { key: string; offset: number };

function resultIdentity(link: HTMLElement) {
  return link.dataset.resultKey ?? link.dataset.recordKey;
}

function resultLink(scroller: HTMLElement | null, key: string) {
  return Array.from(
    scroller?.querySelectorAll<HTMLElement>("[data-record-key]") ?? [],
  ).find((link) => resultIdentity(link) === key);
}

function resultRow(scroller: HTMLElement, key: string) {
  return resultLink(scroller, key)?.closest("tr, .reference-result");
}

function visibleResultsTop(scroller: HTMLElement) {
  const top = scroller.getBoundingClientRect().top;
  const header = scroller.querySelector("[data-results-sticky-header]");
  return header ? Math.max(top, header.getBoundingClientRect().bottom) : top;
}

function firstVisibleResult(scroller: HTMLElement): ResultAnchor | undefined {
  const links = scroller.querySelectorAll<HTMLElement>("[data-record-key]");
  if (!links.length) return undefined;
  const top = visibleResultsTop(scroller);
  let low = 0;
  let high = links.length;
  while (low < high) {
    const middle = (low + high) >>> 1;
    const row = links[middle].closest("tr, .reference-result");
    // Scroll rounding can leave a subpixel sliver of the preceding row exposed.
    if (row && row.getBoundingClientRect().bottom <= top + 1) low = middle + 1;
    else high = middle;
  }
  const link = links[low];
  const row = link?.closest("tr, .reference-result");
  const key = link && resultIdentity(link);
  if (!key || !row) return undefined;
  // A partially clipped card can be taller than its entire table row.
  return {
    key,
    offset: Math.max(0, row.getBoundingClientRect().top - top),
  };
}
