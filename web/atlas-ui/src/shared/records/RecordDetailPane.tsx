import { CharacterSheet } from "../characters/CharacterSheet";
import { useAtlasRouter } from "../../app/router";
import { RecordEditionNotice } from "./RecordEditionNotice";
import { RecordContextError } from "./recordContextError";
import { ErrorNotice } from "../feedback/ErrorNotice";
import {
  destinationHref,
  isPrimaryActivation,
  navigateDestination,
} from "../../app/navigation";
import { searchDestination } from "../../app/destinations";
import { Button, Empty, Space, Spin } from "antd";
import { ParticipantReading } from "./encounterReading";
import { useCallback, useContext, useRef, type ReactNode, type Ref } from "react";
import type { AtlasApiError } from "../../api/atlasApi";
import type { RecordDetailView } from "../../generated/atlas";
import {
  RecordPresentation,
  RecordPresentationIdentity,
  isVisiblePrerequisite,
} from "./RecordPresentation";
import { RecordReadingWorkspace } from "./RecordReadingWorkspace";
import { recordReadingIdentity } from "./useRetainedRecord";
import type { RecordReferenceHandler } from "./PreparedContent";
import { ReferenceHelpProvider } from "./ReferenceHelp";
import { RelatedRecords } from "./RelatedRecords";
import { JournalContentsControl } from "./JournalContents";
type RecordDetailPaneError =
  | Error
  | {
      message: string;
    }
  | null
  | undefined;
export function RecordDetailPane({
  detail,
  emptyMessage = "Select a record",
  error,
  loading,
  loadingMessage = "Loading record…",
  onRetry,
  onReload = onRetry,
  reloadLabel = "Reload record",
  retryLabel = "Retry",
  onBack,
  backLabel = "Back to search",
  onReference: inspectReference,
  onJournalPage,
  onRankChange,
  compact = false,
  showRelated = true,
  showRemasterNotice = true,
  landing,
  onLandingReady,
  onOwnerReturn,
  visibleOwnerRecordKey,
  identityInHost = false,
  showOwnerReturn = true,
  sectionLanding,
  identityActions,
  readingKey,
  readingContext,
  afterContent,
}: {
  sectionLanding?: string;
  identityActions?: ReactNode;
  readingKey?: string;
  readingContext?: ReactNode;
  afterContent?: ReactNode;
  detail: RecordDetailView | undefined;
  visibleOwnerRecordKey?: string;
  identityInHost?: boolean;
  showOwnerReturn?: boolean;
  emptyMessage?: string | null;
  error?: RecordDetailPaneError;
  loading: boolean;
  loadingMessage?: string;
  onRetry?: () => void;
  onReload?: () => void;
  reloadLabel?: string;
  retryLabel?: string;
  onBack?: () => void;
  backLabel?: string;
  onReference: RecordReferenceHandler;
  onJournalPage?: RecordReferenceHandler;
  onRankChange?: (rank: number | undefined) => void;
  compact?: boolean;
  showRelated?: boolean;
  showRemasterNotice?: boolean;
  landing?: import("../../generated/atlas").RecordNavigationView;
  onLandingReady?: (target?: HTMLElement) => void;
  onOwnerReturn?: (
    parent: string,
    landing: import("../../generated/atlas").RecordNavigationView,
    anchor: HTMLElement,
  ) => void;
}) {
  const encounter = useContext(ParticipantReading);
  const atlasRouter = useAtlasRouter();
  const retireProgression = useRef<(() => void) | null>(null);
  const onReference = useCallback<RecordReferenceHandler>(
    (...args) => {
      retireProgression.current?.();
      inspectReference(...args);
    },
    [inspectReference],
  );
  const journal = detail?.presentation.body;
  const journalIdentity = JSON.stringify([
    detail?.record.record_key,
    detail?.artifact_generation,
  ]);
  const code =
    error && "appError" in error ? (error as AtlasApiError).appError?.code : undefined;
  const notFound = code === "record_not_found";
  return (
    <ReferenceHelpProvider
      onReference={onReference}
      generation={detail?.artifact_generation}
    >
      <section
        className={`detail-panel${compact ? " detail-panel--compact" : ""}`}
        aria-busy={loading}
      >
        {detail && journal?.kind === "journal_page" && journal.value.journal_pages && (
          <JournalContentsControl
            key={journalIdentity}
            pages={journal.value.journal_pages}
            selection={detail.selected}
            onReference={onJournalPage ?? onReference}
          />
        )}
        <RecordReadingContent
          key={
            readingKey ??
            JSON.stringify([
              recordReadingIdentity(
                detail?.record.record_key ?? null,
                detail?.selected,
              ),
              detail?.artifact_generation,
            ])
          }
          enabled={showRelated && (Boolean(detail) || Boolean(identityActions))}
          detail={detail}
          onReload={onReload}
          reloadLabel={reloadLabel}
          retireProgressionRef={retireProgression}
          identity={
            !identityInHost
              ? (exploreAction, dependentFeatsLink) => (
                  <RecordPresentationIdentity
                    presentation={detail?.presentation}
                    equipmentFamily={detail?.equipment_family}
                    creatureFamily={detail?.creature_family}
                    canonicalRecord={detail?.canonical_record}
                    adaptedFrom={detail?.adapted_from}
                    namedCreatureLinks={detail?.named_creature_links}
                    dependentFeatsLink={
                      (detail?.progression?.has_prerequisite_dependents ||
                        detail?.progression?.has_access ||
                        detail?.progression?.has_graph_only_paths) &&
                      !detail.presentation.content.some(isVisiblePrerequisite)
                        ? dependentFeatsLink
                        : undefined
                    }
                    root={detail?.record}
                    selection={detail?.selected}
                    relationships={detail?.relationships}
                    onRankChange={onRankChange}
                    onOwnerReturn={onOwnerReturn}
                    visibleOwnerRecordKey={visibleOwnerRecordKey}
                    showOwnerReturn={showOwnerReturn}
                    actions={
                      <>
                        {detail && exploreAction}
                        {identityActions}
                      </>
                    }
                  />
                )
              : undefined
          }
          readingNotice={
            showRemasterNotice &&
            detail && (
              <RecordEditionNotice
                detail={detail}
                onReference={onReference}
                onReload={onReload}
              />
            )
          }
          status={
            <>
              {detail && loading && (
                <div className="detail-refresh" aria-label="Updating record">
                  <Spin size="small" delay={500} />
                </div>
              )}
              {error && (
                <div className="detail-status">
                  <ErrorNotice
                    error={error}
                    title={
                      detail
                        ? "Unable to refresh this record"
                        : notFound
                          ? "Record unavailable"
                          : "Unable to load this record"
                    }
                    description={
                      error instanceof RecordContextError
                        ? error.explanation
                        : detail
                          ? "Previously loaded content remains below."
                          : notFound
                            ? "This record is not present in the current reference collection."
                            : undefined
                    }
                    action={
                      <Space wrap>
                        {onRetry && (
                          <Button size="small" onClick={onRetry} loading={loading}>
                            {retryLabel}
                          </Button>
                        )}
                        {onBack ? (
                          <Button size="small" onClick={onBack}>
                            {backLabel}
                          </Button>
                        ) : (
                          <Button
                            size="small"
                            href={destinationHref(
                              searchDestination({ selectedRecordKey: null }),
                            )}
                            onClick={(event) => {
                              if (!isPrimaryActivation(event)) return;
                              event.preventDefault();
                              navigateDestination(
                                searchDestination({
                                  selectedRecordKey: null,
                                }),
                                undefined,
                                atlasRouter,
                              );
                            }}
                          >
                            Back to search
                          </Button>
                        )}
                      </Space>
                    }
                  />
                </div>
              )}
            </>
          }
          explore={
            detail && (
              <RelatedRecords
                detail={detail}
                onReference={onReference}
                onReload={onReload}
                reloadLabel={reloadLabel}
              />
            )
          }
        >
          {detail ? (
            <>
              {readingContext}
              <RecordPresentation
                sectionLanding={sectionLanding}
                identityInHost={identityInHost || showRelated}
                identityActions={identityActions}
                showOwnerReturn={showOwnerReturn}
                visibleOwnerRecordKey={visibleOwnerRecordKey}
                presentation={detail.presentation}
                actorSheet={
                  detail.character_sheet && (
                    <CharacterSheet
                      key={detail.record.record_key}
                      headingLevel={detail.character_sheet.level}
                      sheet={detail.character_sheet}
                      documentFlow
                      generation={detail.artifact_generation}
                    />
                  )
                }
                root={detail.record}
                selection={detail.selected}
                compact={compact}
                relationships={detail.relationships}
                progressionLinks={detail.progression?.inline_links}
                showProgression={showRelated && Boolean(detail.progression)}
                reading={{
                  generation: detail.artifact_generation,
                  encounter,
                  parent: {
                    record_key: detail.record.record_key,
                    embedded_path: [],
                    field: null,
                    passage: null,
                    source_fingerprint: null,
                  },
                  landing,
                  onLandingReady,
                  reloadParent: onReload,
                  reloadParentLabel: reloadLabel,
                }}
                onReference={onReference}
                onRankChange={onRankChange}
                onOwnerReturn={onOwnerReturn}
              />
              {afterContent}
            </>
          ) : loading ? (
            <Spin delay={500} description={loadingMessage}>
              <div className="detail-empty" role="status" aria-label={loadingMessage} />
            </Spin>
          ) : !error && emptyMessage ? (
            <div className="detail-empty">
              <Empty description={emptyMessage} />
            </div>
          ) : null}
        </RecordReadingContent>
      </section>
    </ReferenceHelpProvider>
  );
}

function RecordReadingContent({
  enabled,
  explore,
  children,
  identity,
  status,
  readingNotice,
  detail,
  onReload,
  reloadLabel,
  retireProgressionRef,
}: {
  enabled: boolean;
  explore: ReactNode;
  children: ReactNode;
  identity?: (action: ReactNode, dependentFeatsLink: ReactNode) => ReactNode;
  status?: ReactNode;
  readingNotice?: ReactNode;
  detail?: RecordDetailView;
  onReload?: () => void;
  reloadLabel?: string;
  retireProgressionRef: Ref<() => void>;
}) {
  return enabled ? (
    <RecordReadingWorkspace
      explore={explore}
      identity={identity}
      status={status}
      readingNotice={readingNotice}
      detail={detail}
      onReload={onReload}
      reloadLabel={reloadLabel}
      retireProgressionRef={retireProgressionRef}
    >
      {children}
    </RecordReadingWorkspace>
  ) : (
    <>
      {status}
      {readingNotice}
      {children}
    </>
  );
}
