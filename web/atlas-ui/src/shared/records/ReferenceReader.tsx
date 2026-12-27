import { useAtlasRouter } from "../../app/router";
import { useRouterState } from "@tanstack/react-router";
import { CopyEntityLink } from "../../app/CopyEntityLink";
import { ReferenceHelpProvider, type ReferenceHelpHandler } from "./ReferenceHelp";
import type { RecordReferenceHandler } from "./PreparedContent";
import { PaneIconLink } from "../ui/actions/PaneAction";
import { ReaderMatchNavigation } from "./ReaderMatchNavigation";
import type { RecordNavigationView, RecordSummaryView } from "../../generated/atlas";
import {
  destinationHref,
  isPrimaryActivation,
  navigateDestination,
} from "../../app/navigation";
import { recordDestination } from "../../app/destinations";
import { recordLayout } from "./recordLayout";
import { recordReadingIdentity } from "./useRetainedRecord";
import { App, Button, Space, Typography } from "antd";
import { ArrowLeft, ExternalLink } from "lucide-react";
import {
  useCallback,
  useEffect,
  useEffectEvent,
  useLayoutEffect,
  useRef,
  type ReactNode,
} from "react";
import { useRecordPreview } from "./useRecordPreview";
import { RecordPreviewDrawer } from "./RecordPreviewDrawer";
import { RecordDetailPane } from "./RecordDetailPane";
import { useBrowsePositions, type BrowsePositions } from "./useBrowsePositions";
import { activityAnchor } from "./embeddedNavigation";
import { rootNavigation, type ReferenceReading } from "./useReferenceReading";
import { usePreviewContentFocus } from "./usePreviewContentFocus";
import { landReadingTarget } from "./landReadingTarget";
import { BrowsePaneHeader } from "./BrowsePaneHeader";
import { ReaderFooterContext } from "./ReaderFooterContext";
import { useRecordExploreLocation } from "./recordExploreLocation";
import { journalPageNavigation, readingNavigationForUrl } from "./readingUrlNavigation";
// Direct progression matches leave the reader via a native link. Use the
// same bookmark as matches that open an exact passage in this reader.
const progressionMatch = ".reader-match-context a[data-progression-subject]";

export type ReaderFooter = {
  expanded: boolean;
  content: ReactNode;
};

type ReferenceReaderProps = {
  reading: ReferenceReading;
  selectedRecordKey?: string | null;
  selectedDocument?: RecordNavigationView;
  readerContext?: ReactNode;
  recordActions?: (record: RecordSummaryView) => ReactNode;
  status?: ReactNode;
  emptyMessage?: string | null;
  readerFooter?: ReaderFooter;
  positions?: BrowsePositions;
  onResults?: () => void;
  resultsReturnLabel?: string;
  active?: boolean;
  label?: string;
  returnToSelectionLabel?: string;
  showRelated?: boolean;
  retryLabel?: string;
  renderLayout?: (
    actions: ReactNode,
    reader: ReactNode,
    hasActions: boolean,
  ) => ReactNode;
  selectionActions?: ReactNode;
  selectionActionsInIdentity?: boolean;
};

export function ReferenceReader({
  reading,
  selectedRecordKey = null,
  selectedDocument,
  recordActions,
  readerContext,
  status,
  emptyMessage,
  readerFooter,
  positions,
  onResults,
  resultsReturnLabel = "Results",
  active = true,
  label = "Preview",
  returnToSelectionLabel = "Return to selection",
  showRelated = true,
  retryLabel,
  renderLayout,
  selectionActions,
  selectionActionsInIdentity = false,
}: ReferenceReaderProps) {
  const atlasRouter = useAtlasRouter();
  const { message } = App.useApp();
  const entityRoute = useRouterState({
    router: atlasRouter,
    select: ({ matches }) => matches[matches.length - 1]?.routeId,
  });
  const detail = reading.detail;
  const preview = useRecordPreview(undefined, detail?.artifact_generation);
  const owner = useRef(selectedRecordKey);
  const closePreview = preview.closeForNavigation;
  const previewOpen = preview.destination !== null;
  const hasRequest = reading.request !== null;
  useLayoutEffect(() => {
    const changed = owner.current !== selectedRecordKey;
    owner.current = selectedRecordKey;
    if (previewOpen && (changed || !active || !hasRequest)) closePreview();
  }, [active, closePreview, hasRequest, previewOpen, selectedRecordKey]);
  const { mode, tab, contextual } = useRecordExploreLocation();
  const registerNested = contextual?.registerNested;
  useLayoutEffect(
    () => registerNested?.(preview.ownsTraversal),
    [registerNested, preview.ownsTraversal],
  );

  const localPositions = useBrowsePositions();
  const saved = positions ?? localPositions;
  const readerRef = useRef<HTMLElement>(null);
  const footerExpanded = readerFooter?.expanded ?? false;
  const recordActive = active && !footerExpanded;
  const contentFocus = usePreviewContentFocus(recordActive, readerRef);
  const backRef = useRef<HTMLButtonElement>(null);
  const matchOpener = useRef<HTMLElement | null>(null);
  const focusMatchTarget = useCallback((target: HTMLElement) => {
    const opener = matchOpener.current;
    const container = readerRef.current;
    if (!opener || !container) return;
    const focused = container.ownerDocument.activeElement;
    if (
      focused === opener ||
      focused === container ||
      focused === container.ownerDocument.body
    ) {
      target.tabIndex = -1;
      target.focus({ preventScroll: true });
    }
    matchOpener.current = null;
  }, []);
  const address = JSON.stringify([
    recordReadingIdentity(
      reading.request?.navigation.record_key ?? null,
      reading.request?.navigation,
    ),
    reading.request?.match,
    reading.request?.landing,
  ]);
  const activeRef = useRef(recordActive);
  const coveredAddress = useRef<string | undefined>(undefined);
  const navigationPending = useRef(false);
  const readyLanding = useRef<ReferenceReading["request"] | undefined>(undefined);
  const highlightedRequest = useRef<ReferenceReading["request"] | undefined>(undefined);
  const previousVisit = useRef<
    | {
        request: ReferenceReading["request"];
        restoringHistory: boolean;
      }
    | undefined
  >(undefined);
  const restoredRequest = useRef<ReferenceReading["request"] | undefined>(undefined);
  const pendingPosition = useRef<
    | {
        request: ReferenceReading["request"];
        historical: boolean;
        scroll: number;
        focusHref: string | undefined;
      }
    | undefined
  >(undefined);
  useLayoutEffect(() => {
    activeRef.current = recordActive;
    navigationPending.current = false;
    return () => {
      activeRef.current = false;
      restoredRequest.current = undefined;
      if (pendingPosition.current) pendingPosition.current.historical = true;
    };
  }, [recordActive]);
  const rememberPosition = useCallback(
    (anchor?: HTMLElement) => {
      // A loading DOM can clamp its scroll position before a landed historical
      // document is ready. Activity suspension can do the same; preserve the bookmark.
      if (
        !activeRef.current ||
        navigationPending.current ||
        pendingPosition.current?.historical
      )
        return;
      const scroll = readerRef.current?.scrollTop ?? 0;
      saved.saveReader(address, scroll);
      if (pendingPosition.current) pendingPosition.current.scroll = scroll;
      if (anchor) {
        const href = anchor.closest("a")?.getAttribute("href");
        saved.saveReaderFocus(address, href);
        if (pendingPosition.current && href) pendingPosition.current.focusHref = href;
      }
    },
    [address, saved],
  );
  const onReference: RecordReferenceHandler = (
    key,
    anchor,
    selection,
    landing,
    origin,
  ) => {
    rememberPosition(anchor);
    preview.open(key, anchor, selection, landing, origin);
  };
  const onHelp: ReferenceHelpHandler = (help, anchor, generation, finishOwner) => {
    rememberPosition(anchor);
    preview.openHelp(help, anchor, generation, finishOwner);
  };
  const inspect = reading.inspect;
  const openReference = preview.open;
  const navigateToMatch = useCallback(
    (navigation: RecordNavigationView, anchor: HTMLElement) => {
      rememberPosition(anchor);
      if (selectedRecordKey && navigation.record_key !== selectedRecordKey) {
        openReference(navigation.record_key, anchor, navigation);
        return;
      }
      matchOpener.current = anchor;
      inspect(
        { navigation: rootNavigation(navigation.record_key), match: navigation },
        detail?.artifact_generation,
      );
    },
    [
      rememberPosition,
      inspect,
      selectedRecordKey,
      openReference,
      detail?.artifact_generation,
    ],
  );
  useLayoutEffect(() => {
    if (
      previousVisit.current?.request === reading.request &&
      previousVisit.current.restoringHistory === reading.restoringHistory
    )
      return;
    previousVisit.current = {
      request: reading.request,
      restoringHistory: reading.restoringHistory,
    };
    // Capture before the renderer's landing effects or queued native scroll
    // events can replace this address's saved position.
    pendingPosition.current = {
      request: reading.request,
      historical: reading.restoringHistory,
      scroll: saved.readReader(address),
      focusHref: saved.readReaderFocus(address),
    };
    restoredRequest.current = undefined;
    readyLanding.current = undefined;
    if (readerRef.current) readerRef.current.scrollTop = pendingPosition.current.scroll;
  }, [reading.request, reading.restoringHistory, address, saved]);
  const restorePosition = useCallback(() => {
    const position = pendingPosition.current;
    const container = readerRef.current;
    if (!activeRef.current || !container || position?.request !== reading.request)
      return;
    container.scrollTop = position.scroll;
    if (position.focusHref)
      Array.from(container.querySelectorAll<HTMLAnchorElement>("a[href]"))
        .find((link) => link.getAttribute("href") === position.focusHref)
        ?.focus({ preventScroll: true });
    // Retain the bookmark for repeated renderer effects in StrictMode. Normal
    // user scrolls can update it again once the historical content is ready.
    position.historical = false;
    restoredRequest.current = reading.request;
  }, [reading.request]);
  useLayoutEffect(() => {
    if (footerExpanded) {
      coveredAddress.current = address;
      return;
    }
    if (!recordActive || coveredAddress.current === undefined) return;
    const returning = coveredAddress.current === address;
    coveredAddress.current = undefined;
    const container = readerRef.current;
    const position = pendingPosition.current;
    if (!returning || !container || position?.request !== reading.request) return;

    // The footer owns its own focus and scroll. Restore only the rules position.
    container.scrollTop = saved.readReader(address);
    position.scroll = container.scrollTop;
    position.historical = false;
    restoredRequest.current = reading.request;
  }, [address, footerExpanded, reading.request, recordActive, saved]);
  const onLandingReady = useCallback(
    (target?: HTMLElement) => {
      if (previousVisit.current?.request !== reading.request) return;
      readyLanding.current = reading.request;
      if (reading.restoringHistory || pendingPosition.current?.historical)
        restorePosition();
      else if (activeRef.current) {
        if (activeRef.current && target && readerRef.current) {
          landReadingTarget(target, readerRef.current);
          focusMatchTarget(target);
        }
        restoredRequest.current = reading.request;
      }
    },
    [reading.request, reading.restoringHistory, restorePosition, focusMatchTarget],
  );
  useLayoutEffect(() => {
    const before = atlasRouter.subscribe("onBeforeNavigate", () => {
      rememberPosition();
      navigationPending.current = true;
      restoredRequest.current = undefined;
      if (pendingPosition.current) pendingPosition.current.historical = true;
    });
    const resolved = atlasRouter.subscribe("onResolved", () => {
      navigationPending.current = false;
      if (
        activeRef.current &&
        pendingPosition.current?.historical &&
        reading.detail &&
        (!reading.landing || readyLanding.current === reading.request)
      )
        restorePosition();
    });
    return () => {
      before();
      resolved();
    };
  }, [
    rememberPosition,
    reading.detail,
    reading.landing,
    reading.request,
    restorePosition,
    atlasRouter,
  ]);
  useEffect(() => {
    if (
      reading.detail &&
      (!reading.landing || readyLanding.current === reading.request) &&
      restoredRequest.current !== reading.request
    )
      restorePosition();
    // Landed documents restore from onLandingReady, after an immediate activity
    // or asynchronously fetched embedded ability has rendered the exact target.
  }, [active, reading.detail, reading.landing, reading.request, restorePosition]);
  const hasResults = onResults !== undefined;
  const focusResultsButton = useEffectEvent(() => {
    if (footerExpanded) return;
    const focused = backRef.current?.ownerDocument.activeElement;
    const rules = readerRef.current;
    if (focused && rules?.contains(focused) && focused.matches(progressionMatch))
      return;
    if (
      readerFooter &&
      focused instanceof HTMLElement &&
      rules?.parentElement?.contains(focused) &&
      !rules.contains(focused) &&
      focused.getClientRects().length > 0
    )
      return;
    // Preparing a selection can finish after the user starts editing the Add
    // form. Hidden results/search controls still hand focus to the reader.
    if (
      focused instanceof HTMLElement &&
      focused.matches("input, textarea, [contenteditable=true], [role=combobox]") &&
      focused.getClientRects().length > 0
    )
      return;
    backRef.current?.focus({ preventScroll: true });
  });
  useEffect(() => {
    if (hasResults && active && hasRequest) focusResultsButton();
  }, [hasResults, active, hasRequest]);
  useEffect(() => {
    if (
      !reading.detail ||
      reading.detail.selected.embedded_path.length ||
      !reading.landing?.embedded_path.length ||
      !readerRef.current
    )
      return;
    const container = readerRef.current;
    let marked: HTMLElement | null = null;
    let timer: ReturnType<typeof setTimeout>;
    const mark = () => {
      const node = Array.from(
        container.querySelectorAll<HTMLElement>("[data-atlas-activity-anchor]"),
      ).find(
        (element) =>
          element.dataset.atlasActivityAnchor === activityAnchor(reading.landing!),
      );
      if (!node) return;
      marked = node.matches("h2,h3,h4,h5")
        ? node
        : (node.querySelector<HTMLElement>(
            "h2,h3,h4,h5, :scope > a, :scope > button",
          ) ?? node);
      marked.classList.add("reference-landing-highlight");
      timer = setTimeout(
        () => marked?.classList.remove("reference-landing-highlight"),
        2800,
      );
      observer.disconnect();
    };
    const observer = new MutationObserver(mark);
    observer.observe(container, { childList: true, subtree: true });
    mark();
    return () => {
      observer.disconnect();
      clearTimeout(timer);
      marked?.classList.remove("reference-landing-highlight");
    };
  }, [reading.detail, reading.landing]);
  useEffect(() => {
    const detail = reading.detail;
    const target = reading.request?.match;
    if (
      !active ||
      !detail ||
      !target ||
      reading.landing ||
      recordReadingIdentity(detail.record.record_key, detail.selected) !==
        recordReadingIdentity(target.record_key, target)
    )
      return;
    const content =
      readerRef.current?.querySelector<HTMLElement>("[data-atlas-passage-target]") ??
      readerRef.current?.querySelector<HTMLElement>(".record-reference__content") ??
      readerRef.current?.querySelector<HTMLElement>(".record-workspace__reading");
    if (!content) return;
    content.classList.add("reference-landing-highlight");
    // Activity reconnects effects for the same request after its bookmark restores.
    // Only a fresh exact selection should move or focus the reader's target.
    if (highlightedRequest.current !== reading.request) {
      highlightedRequest.current = reading.request;
      if (!reading.restoringHistory && readerRef.current)
        landReadingTarget(content, readerRef.current);
      focusMatchTarget(content);
    }
    const timer = setTimeout(
      () => content.classList.remove("reference-landing-highlight"),
      2800,
    );
    return () => {
      clearTimeout(timer);
      content.classList.remove("reference-landing-highlight");
    };
  }, [
    active,
    reading.detail,
    reading.request,
    reading.landing,
    reading.restoringHistory,
    focusMatchTarget,
  ]);
  const fullNavigation = detail
    ? readingNavigationForUrl(detail.selected, reading.request)
    : undefined;
  const fullRoute = fullNavigation
    ? recordDestination({
        recordKey: fullNavigation.record_key,
        selection:
          fullNavigation.embedded_path.length ||
          fullNavigation.field ||
          fullNavigation.passage ||
          fullNavigation.spell_rank !== undefined ||
          fullNavigation.source_fingerprint
            ? fullNavigation
            : undefined,
        landing: reading.landing ?? reading.request?.landing,
        view: mode,
        tab,
      })
    : null;
  const inIdentity = selectionActionsInIdentity && detail;
  const canReturnToSelection = Boolean(
    selectedRecordKey &&
    reading.request &&
    (recordReadingIdentity(
      reading.request.navigation.record_key,
      reading.request.navigation,
    ) !== recordReadingIdentity(selectedRecordKey, selectedDocument) ||
      reading.request.match ||
      reading.request.landing),
  );
  const hasActions = Boolean(
    onResults ||
    status ||
    (!footerExpanded && (reading.canGoBack || canReturnToSelection)) ||
    (!inIdentity && selectionActions),
  );
  const page = detail && journalPageNavigation(detail);
  const primaryCopy =
    (entityRoute === "/search/records/$recordKey" ||
      entityRoute === "/records/$recordKey") &&
    selectedRecordKey === detail?.record.record_key;
  const copyPreviewPage = Boolean(
    active &&
    primaryCopy &&
    preview.showDrawer &&
    preview.detail &&
    journalPageNavigation(preview.detail),
  );
  const documentActions = (
    <>
      {detail && recordActions?.(detail.record)}
      {active && detail && entityRoute !== "/lists/$slug/edit" && (
        <CopyEntityLink
          kind="record"
          identity={detail.record.record_key}
          page={page}
          title={page ? detail.presentation.identity.title : detail.record.title}
          primary={primaryCopy && !copyPreviewPage}
        />
      )}
      {fullRoute && (
        <PaneIconLink
          outlined
          label="Open full page"
          target={contextual ? "_blank" : undefined}
          rel={contextual ? "noopener" : undefined}
          icon={<ExternalLink size={16} aria-hidden="true" />}
          href={destinationHref(fullRoute)}
          onClick={(event) => {
            if (!isPrimaryActivation(event)) return;
            event.preventDefault();
            navigateDestination(fullRoute, undefined, atlasRouter);
          }}
        />
      )}
      {inIdentity && selectionActions}
    </>
  );
  const header = (
    <>
      <div className="reference-reader__heading">
        {onResults ? (
          <Button ref={backRef} icon={<ArrowLeft size={16} />} onClick={onResults}>
            {resultsReturnLabel}
          </Button>
        ) : !renderLayout ? (
          <Typography.Text type="secondary">{label}</Typography.Text>
        ) : null}
        {status}
      </div>
      <Space wrap>
        {!footerExpanded && reading.canGoBack && (
          <Button
            onClick={() => {
              rememberPosition();
              reading.back();
            }}
            icon={<ArrowLeft size={14} />}
          >
            Back
          </Button>
        )}
        {!footerExpanded && canReturnToSelection && selectedRecordKey && (
          <Button
            onClick={() => {
              rememberPosition();
              reading.select(
                { navigation: selectedDocument ?? rootNavigation(selectedRecordKey) },
                detail?.artifact_generation,
              );
            }}
          >
            {returnToSelectionLabel}
          </Button>
        )}
        {!inIdentity && selectionActions}
      </Space>
    </>
  );
  const reader = (
    <section
      className={`reference-reader reference-reader--${recordLayout(detail?.presentation)}`}
      aria-label="Record preview"
    >
      {!renderLayout && (
        <BrowsePaneHeader className="reference-reader__header">
          {header}
        </BrowsePaneHeader>
      )}
      <section
        className="reference-reader__scroll"
        hidden={footerExpanded}
        {...contentFocus}
        onClickCapture={(event) => {
          if (!(event.target instanceof Element) || !isPrimaryActivation(event)) return;
          const link = event.target.closest<HTMLAnchorElement>(progressionMatch);
          if (link && event.currentTarget.contains(link)) rememberPosition(link);
        }}
        onScroll={() => rememberPosition()}
      >
        <ReaderMatchNavigation.Provider value={navigateToMatch}>
          <RecordDetailPane
            emptyMessage={emptyMessage}
            showRelated={showRelated}
            identityActions={detail ? documentActions : undefined}
            detail={detail}
            readingContext={detail && readerContext}
            loading={reading.loading}
            error={reading.error}
            onRetry={reading.retry}
            retryLabel={retryLabel}
            landing={reading.landing}
            onLandingReady={onLandingReady}
            onReference={onReference}
            onJournalPage={(_recordKey, anchor, navigation) => {
              if (!navigation) return;
              rememberPosition(anchor);
              void reading.inspectJournalPage(navigation).catch(() => {
                void message.error("Could not open this journal page.");
              });
            }}
            onRankChange={(spell_rank) => {
              if (detail) {
                rememberPosition();
                reading.changeRank({ ...detail.selected, spell_rank });
              }
            }}
            onOwnerReturn={(recordKey, landing, anchor) => {
              rememberPosition(anchor);
              reading.inspect(
                { navigation: rootNavigation(recordKey), landing },
                detail?.artifact_generation,
              );
            }}
          />
        </ReaderMatchNavigation.Provider>
      </section>
      {readerFooter && (
        <ReaderFooterContext
          value={{ active, rememberReaderPosition: rememberPosition }}
        >
          {readerFooter.content}
        </ReaderFooterContext>
      )}
      <RecordPreviewDrawer
        preview={preview}
        primaryCopy={copyPreviewPage}
        actions={preview.detail && recordActions?.(preview.detail.record)}
        visibleOwnerRecordKey={
          detail?.selected.embedded_path.length === 0
            ? detail.record.record_key
            : undefined
        }
        restoreAnchorFocus={false}
      />
    </section>
  );
  return (
    <ReferenceHelpProvider
      onHelp={onHelp}
      onReference={onReference}
      generation={detail?.artifact_generation}
    >
      {renderLayout ? renderLayout(header, reader, hasActions) : reader}
    </ReferenceHelpProvider>
  );
}
