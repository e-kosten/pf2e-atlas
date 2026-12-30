import { useRouter } from "@tanstack/react-router";
import { useContextualReader } from "./recordExploreLocation";
import { CopyEntityLink } from "../../app/CopyEntityLink";
import { AtlasDrawer as Drawer } from "../ui/overlays/AtlasDrawer";
import { destinationHref, navigateDestination } from "../../app/navigation";
import { usePreviewReadingPosition } from "./usePreviewReadingPosition";
import { ConfigProvider, Spin } from "antd";
import { GitFork, ListTree } from "lucide-react";
import type { GraphQuickRead } from "./PreparedContent";
import {
  progressionDestination,
  recordProgressionDestination,
} from "../../app/destinations";
import { isPrimaryActivation } from "../../app/navigation";
import { PaneIconLink } from "../ui/actions/PaneAction";
import { useId, useRef, useState } from "react";
import { DefinitionDetailPane, DefinitionAttribution } from "./DefinitionDetailPane";
import {
  ReferenceHelpProvider,
  referenceDestination,
  definitionClassification,
} from "./ReferenceHelp";
import { RecordDetailPane } from "./RecordDetailPane";
import { RecordPreviewActions } from "./RecordPreviewActions";
import type {
  RecordPreviewAnchor,
  RecordPreviewContentProps,
} from "./recordPreviewTypes";
import { usePreviewContentFocus } from "./usePreviewContentFocus";
import { RecordPresentationIdentity } from "./RecordPresentation";
import type { RecordDetailView, RecordNavigationView } from "../../generated/atlas";
import { SourceSectionSelectionContext } from "./SourceSectionSelectionContext";
import { DocumentIdentityHeader } from "./DocumentIdentityHeader";
import {
  journalPageNavigation,
  matchesReadingSelection,
  readingNavigationForUrl,
} from "./readingUrlNavigation";
import {
  isArtifactGenerationChanged,
  useRejectedReferenceGeneration,
} from "../queries/referenceQueries";
const getPopupContainer = (trigger?: HTMLElement) =>
  trigger?.closest<HTMLElement>(".record-preview-drawer-root") ?? document.body;
export function RecordReferenceDrawer({
  destination,
  definition,
  help,
  onHelp,
  context = "reference",
  actions: recordActions,
  readingContext,
  detail,
  loading,
  error,
  onRetry,
  onReload,
  reloadLabel,
  retryLabel,
  onClose,
  onNavigateAway,
  onGraphHandoff,
  handoffFailed,
  origin,
  restoreAnchorFocus = true,
  fallbackFocus,
  onReference,
  onRankChange,
  requestedNavigation,
  landing,
  readingHistory,
  anchor,
  visibleOwnerRecordKey,
  openingStatus,
  navigationStatus,
  onStartClose,
  primaryCopy,
}: {
  openingStatus?: boolean;
  navigationStatus?: boolean;
  onStartClose?: () => void;
  onGraphHandoff?: (navigate: () => void) => boolean;
  handoffFailed?: boolean;
  primaryCopy?: boolean;
  anchor: RecordPreviewAnchor | null;
} & RecordPreviewContentProps) {
  const atlasRouter = useRouter();
  const headingId = useId();
  const heading = useRef<HTMLHeadingElement>(null);
  const [closing, setClosing] = useState(false);
  const open = !closing;
  const close = () => {
    onStartClose?.();
    setClosing(true);
  };
  const unavailable =
    destination.kind === "definition" && (!help || definition?.help === null);
  const retryActionLabel =
    retryLabel ??
    (isArtifactGenerationChanged(error)
      ? destination.kind === "definition" || help?.definition_key
        ? "Refresh definition"
        : "Refresh record"
      : "Retry");
  const navigation = detail
    ? readingNavigationForUrl(detail.selected, { navigation: requestedNavigation })
    : undefined;
  const page = detail && journalPageNavigation(detail);
  const typedRoute = referenceDestination(
    destination.kind === "record" && navigation
      ? { ...destination, navigation }
      : destination,
    help?.definition_key,
    landing,
  );
  const href = unavailable ? undefined : destinationHref(typedRoute, atlasRouter);
  const openFullPage = () => {
    if (unavailable) return;
    const navigate = () => void navigateDestination(typedRoute, undefined, atlasRouter);
    if (onGraphHandoff?.(navigate)) return;
    navigate();
    (onNavigateAway ?? onClose)();
  };
  const quickRead =
    origin?.quickRead &&
    detail &&
    !unavailable &&
    !landing &&
    destination.kind === "record" &&
    !error &&
    detail.artifact_generation === origin.quickRead.generation &&
    matchesReadingSelection(origin.quickRead.navigation, detail)
      ? origin.quickRead
      : undefined;
  const compact = quickRead?.preview;
  // The same record can be read in full one step below its compact parent.
  const readingRef = usePreviewReadingPosition(
    definition ?? detail,
    compact && readingHistory
      ? {
          ...readingHistory,
          address: JSON.stringify([readingHistory.address, origin?.linkKey]),
        }
      : readingHistory,
    open,
    landing,
  );
  const contentFocus = usePreviewContentFocus(open, readingRef.ref);
  const headerFocus = usePreviewContentFocus(open, heading);
  const returnToOwner = (
    parent: string,
    target: RecordNavigationView,
    trigger: HTMLElement,
  ) =>
    onReference(
      parent,
      trigger,
      {
        record_key: parent,
        embedded_path: [],
        field: null,
        passage: null,
        source_fingerprint: null,
      },
      target,
    );
  const fullRecord = (
    <RecordDetailPane
      identityInHost
      readingContext={detail && readingContext}
      visibleOwnerRecordKey={visibleOwnerRecordKey}
      showRelated={false}
      showOwnerReturn={context !== "encounter"}
      detail={detail}
      loading={loading}
      error={error}
      onRetry={onRetry}
      onReload={onReload}
      reloadLabel={reloadLabel}
      retryLabel={retryActionLabel}
      onBack={close}
      backLabel="Close preview"
      onReference={onReference}
      onRankChange={onRankChange}
      landing={landing}
      onLandingReady={readingRef.onLandingReady}
      onOwnerReturn={returnToOwner}
    />
  );
  return (
    <Drawer
      aria-labelledby={headingId}
      afterOpenChange={(open) => {
        if (open) {
          // Forward can deliver a cached book before the drawer mounts its
          // portal. Retry only an outstanding restore, never a live reading.
          if (compact && readingHistory?.restoringHistory)
            readingRef.restoreWhenReady();
          const target = heading.current;
          const active = target?.ownerDocument.activeElement;
          if (target && (active === anchor || active?.contains(target)))
            target.focus({ preventScroll: true });
        } else {
          onClose();
          if (restoreAnchorFocus)
            (anchor?.isConnected ? anchor : fallbackFocus?.())?.focus({
              preventScroll: true,
            });
        }
      }}
      focusable={{ focusTriggerAfterClose: false }}
      push={false}
      className="record-preview-drawer"
      drawerRender={(panel) => (
        <SourceSectionSelectionContext value={null}>
          <ReferenceHelpProvider
            onHelp={onHelp}
            onReference={onReference}
            generation={definition?.artifact_generation ?? detail?.artifact_generation}
          >
            <ConfigProvider getPopupContainer={getPopupContainer}>
              {panel}
            </ConfigProvider>
          </ReferenceHelpProvider>
        </SourceSectionSelectionContext>
      )}
      closable={false}
      open={open}
      placement="right"
      title={
        <div
          onFocusCapture={headerFocus.onFocusCapture}
          onBlurCapture={headerFocus.onBlurCapture}
        >
          {destination.kind === "definition" ? (
            <DocumentIdentityHeader
              stacked
              headingRef={heading}
              headingId={headingId}
              title={definition?.label ?? "Definition"}
              classification={definitionClassification(destination.key)}
              attribution={definition && <DefinitionAttribution detail={definition} />}
              actions={
                <RecordPreviewActions
                  readingHistory={readingHistory}
                  onClose={close}
                  onOpenFullPage={openFullPage}
                  fullPageHref={href}
                  fullPageDisabled={unavailable}
                />
              }
            />
          ) : (
            <RecordPresentationIdentity
              stacked
              headingRef={heading}
              headingId={headingId}
              presentation={detail?.presentation}
              equipmentFamily={detail?.equipment_family}
              creatureFamily={detail?.creature_family}
              canonicalRecord={detail?.canonical_record}
              adaptedFrom={detail?.adapted_from}
              namedCreatureLinks={detail?.named_creature_links}
              onIdentityReference={onReference}
              onFamilyNavigate={(event, destination) => {
                if (
                  onGraphHandoff?.(
                    () => void navigateDestination(destination, undefined, atlasRouter),
                  )
                ) {
                  event.preventDefault();
                } else {
                  close();
                }
              }}
              root={detail?.record}
              selection={detail?.selected}
              relationships={detail?.relationships}
              onRankChange={onRankChange}
              encounterRankSelection={
                context === "encounter" ? requestedNavigation : undefined
              }
              onOwnerReturn={returnToOwner}
              visibleOwnerRecordKey={visibleOwnerRecordKey}
              showOwnerReturn={context !== "encounter"}
              actions={(secondaryActions) => (
                <RecordPreviewActions
                  actions={context === "encounter" ? undefined : recordActions}
                  contextActions={context === "encounter" ? recordActions : undefined}
                  secondaryActions={
                    <>
                      {secondaryActions}
                      {quickRead?.target && detail && onGraphHandoff && (
                        <QuickExplore
                          read={quickRead}
                          detail={detail}
                          handoff={onGraphHandoff}
                        />
                      )}
                      {origin?.kind === "progression-list" &&
                        detail?.progression &&
                        detail.record.record_key !== visibleOwnerRecordKey && (
                          <ProgressionPreviewActions
                            detail={detail}
                            rememberHandoff={origin.rememberHandoff}
                            onNavigateAway={onNavigateAway ?? onClose}
                          />
                        )}
                      {page && detail && (
                        <CopyEntityLink
                          kind="record"
                          identity={page.record_key}
                          page={page}
                          primary={primaryCopy}
                          title={detail.presentation.identity.title}
                        />
                      )}
                    </>
                  }
                  readingHistory={readingHistory}
                  onClose={close}
                  onOpenFullPage={openFullPage}
                  fullPageHref={href}
                  fullPageDisabled={unavailable}
                />
              )}
            />
          )}
        </div>
      }
      size="var(--document-drawer-size)"
      styles={{
        // Keep anchored tooltips inside the overlay viewport during its slide.
        // A body-level tooltip can widen mobile Chromium and rewrap the reader.
        // Its masked root must also allow pointer events for interactive popups.
        root: { overflow: "hidden", pointerEvents: "auto" },
        title: { minWidth: 0 },
        header: {
          flex: "none",
          alignItems: "flex-start",
          padding: "var(--record-drawer-inset)",
        },
        body: { padding: "var(--record-drawer-inset)" },
      }}
      classNames={{
        root: "record-preview-drawer-root",
        header: "record-preview-drawer__header",
        body: "record-preview-drawer__body",
      }}
      onClose={close}
    >
      <section {...contentFocus} aria-label="Reference content">
        {handoffFailed && (
          <p role="alert">Unable to open the full page. Try the link again.</p>
        )}
        {navigationStatus && (
          <div className="record-preview-drawer__navigation-status">
            <span role="status" aria-label="Loading linked reference…">
              <Spin size="small" />
            </span>
          </div>
        )}
        {openingStatus ? (
          <Spin
            description={
              destination.kind === "definition"
                ? "Loading definition…"
                : "Loading record…"
            }
          >
            <div className="detail-empty" />
          </Spin>
        ) : destination.kind === "definition" ? (
          <DefinitionDetailPane
            identityInHost
            detail={definition}
            loading={loading}
            error={error}
            onRetry={onRetry}
            retryLabel={retryActionLabel}
            onReference={onReference}
          />
        ) : (
          <>
            {compact && detail
              ? compact({ detail, onReference, fallback: fullRecord })
              : fullRecord}
          </>
        )}
      </section>
    </Drawer>
  );
}

function QuickExplore({
  read,
  detail,
  handoff,
}: {
  read: GraphQuickRead;
  detail: RecordDetailView;
  handoff: (navigate: () => void) => boolean;
}) {
  const router = useRouter();
  const contextual = useContextualReader();
  const rejected = useRejectedReferenceGeneration(detail.artifact_generation);
  if (!read.target || rejected) return null;
  const destination = progressionDestination(read.target, "graph");
  return (
    <PaneIconLink
      outlined
      size="middle"
      label={"Explore from " + read.label}
      icon={<GitFork size={16} aria-hidden />}
      href={destinationHref(destination, router)}
      target={contextual ? "_blank" : undefined}
      rel={contextual ? "noopener" : undefined}
      onClick={(event) => {
        if (!isPrimaryActivation(event)) return;
        if (handoff(() => void navigateDestination(destination, undefined, router)))
          event.preventDefault();
      }}
    />
  );
}

function ProgressionPreviewActions({
  detail,
  rememberHandoff,
  onNavigateAway,
}: {
  detail: RecordDetailView;
  rememberHandoff: () => void;
  onNavigateAway: () => void;
}) {
  const router = useRouter();
  const rejected = useRejectedReferenceGeneration(detail.artifact_generation);
  const contextual = useContextualReader();
  if (rejected) return null;
  const graph = Boolean(detail.progression);
  const action = (label: string, graph = false) => {
    const destination = recordProgressionDestination(detail.selected, graph);
    const Icon = graph ? GitFork : ListTree;
    return (
      <PaneIconLink
        outlined
        size="middle"
        label={label}
        icon={<Icon size={16} aria-hidden="true" />}
        href={destinationHref(destination, router)}
        target={contextual ? "_blank" : undefined}
        rel={contextual ? "noopener" : undefined}
        onClick={(event) => {
          if (!isPrimaryActivation(event)) return;
          event.preventDefault();
          rememberHandoff();
          void navigateDestination(destination, undefined, router);
          onNavigateAway();
        }}
      />
    );
  };
  return (
    <>
      {action("Open progression")}
      {graph && action("View graph", true)}
    </>
  );
}
