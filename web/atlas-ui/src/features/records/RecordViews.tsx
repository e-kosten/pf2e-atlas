import { isJournalPassage } from "../../shared/records/journalPassage";
import { useEffect, useRef, useState } from "react";
import { recordNavigationIdentity } from "../../shared/records/recordNavigationIdentity";
import { useAtlasRouter } from "../../app/router";
import { CopyEntityLink } from "../../app/CopyEntityLink";
import { useReferenceRecordNavigation } from "../../shared/records/ReferenceHelp";
import {
  useDefinitionDetail,
  definitionHelpMatchesRecord,
} from "../../shared/records/useDefinitionDetail";
import { DefinitionAssociations } from "../../shared/records/DefinitionAssociations";
import { useQueryClient } from "@tanstack/react-query";
import {
  isArtifactGenerationChanged,
  retireReferenceQueries,
} from "../../shared/queries/referenceQueries";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { App, Button } from "antd";
import { rootNavigation } from "../../shared/records/useReferenceReading";
import type { RecordPageInput } from "../../app/destinations";
import { recordDestination } from "../../app/destinations";
import { navigateDestination } from "../../app/navigation";
import { usePageTitle } from "../../shared/browser/usePageTitle";
import { recordLayout } from "../../shared/records/recordLayout";
import { DocumentPagePane } from "../../shared/records/DocumentPagePane";
import { AddToRecordButton } from "../record-actions/AddToRecordButton";
import { RecordDetailPane } from "../../shared/records/RecordDetailPane";
import { ReferenceHelpHost } from "../../shared/records/ReferenceHelpHost";
import { useRecordPreview } from "../../shared/records/useRecordPreview";
import { useRecordDetail } from "../../shared/records/useRecordDetail";
import { recordDetailQueryOptions } from "../../shared/records/recordDetailQuery";
import { journalPageNavigation } from "../../shared/records/readingUrlNavigation";
import type { RecordReferenceHandler } from "../../shared/records/PreparedContent";
import { recordReadingIdentity } from "../../shared/records/useRetainedRecord";
type RecordViewProps = {
  route: RecordPageInput;
};
export function RecordView({ route }: RecordViewProps) {
  const [rankGuard, setRankGuard] = useState<{
    address: string;
    generation: string;
  } | null>(null);
  const address = recordNavigationIdentity(route.recordKey, route.selection);
  const generation = rankGuard?.address === address ? rankGuard.generation : undefined;
  const detail = useRecordDetail(
    route.recordKey,
    route.selection,
    generation,
    undefined,
    isJournalPassage(route.landing),
    true,
  );
  const preview = useRecordPreview(undefined, detail.data?.artifact_generation);
  const copyPreviewPage = Boolean(
    preview.showDrawer && preview.detail && journalPageNavigation(preview.detail),
  );
  const client = useQueryClient();
  const reload = async () => {
    await retireReferenceQueries(client);
    if (generation) setRankGuard(null);
    else await detail.refetch();
  };
  const atlasRouter = useAtlasRouter();
  const changeRank = (spell_rank: number | undefined) => {
    if (!detail.data) return;
    const selection = { ...detail.data.selected, spell_rank };
    setRankGuard({
      address: recordNavigationIdentity(route.recordKey, selection),
      generation: detail.data.artifact_generation,
    });
    void atlasRouter.navigate({
      ...recordDestination({
        ...route,
        selection,
      }),
      replace: true,
      resetScroll: false,
      state: true,
    });
  };
  return (
    <ReferenceHelpHost
      recordPreview={{ preview, primaryCopy: copyPreviewPage }}
      generation={detail.data?.artifact_generation}
      visibleOwnerRecordKey={
        detail.data?.selected.embedded_path.length === 0
          ? detail.data.record.record_key
          : undefined
      }
      recordActions={(record) => (
        <AddToRecordButton recordKey={record.record_key} record={record} />
      )}
    >
      <RecordViewContent
        route={route}
        detail={detail}
        reload={reload}
        changeRank={changeRank}
        copyPreviewPage={copyPreviewPage}
      />
    </ReferenceHelpHost>
  );
}

function RecordViewContent({
  route,
  detail,
  reload,
  changeRank,
  copyPreviewPage,
}: RecordViewProps & {
  detail: ReturnType<typeof useRecordDetail>;
  copyPreviewPage: boolean;
  reload: () => Promise<void>;
  changeRank: (rank: number | undefined) => void;
}) {
  usePageTitle(detail.data?.presentation.identity.title ?? "Record");
  const onReference = useReferenceRecordNavigation()!;
  const router = useAtlasRouter();
  const client = useQueryClient();
  const { message } = App.useApp();
  const pageRequest = useRef(0);
  const [pendingPage, setPendingPage] = useState<string>();
  useEffect(() => {
    const retire = () => {
      pageRequest.current++;
    };
    const unsubscribe = router.subscribe("onBeforeNavigate", () => {
      retire();
      setPendingPage(undefined);
    });
    return () => {
      retire();
      unsubscribe();
    };
  }, [router]);
  const page = detail.data && journalPageNavigation(detail.data);
  const openJournalPage: RecordReferenceHandler = async (
    recordKey,
    _anchor,
    selection,
  ) => {
    const id = ++pageRequest.current;
    const location = router.state.location.href;
    const stillCurrent = () =>
      id === pageRequest.current && router.state.location.href === location;
    setPendingPage(location);
    try {
      const next = await client.fetchQuery(
        recordDetailQueryOptions(recordKey, selection),
      );
      if (!stillCurrent()) return;
      if (next.artifact_generation !== detail.data?.artifact_generation) {
        void message.error(
          "The reference collection changed. Reload this journal and try again.",
        );
        return;
      }
      navigateDestination(
        recordDestination({ recordKey, selection }),
        undefined,
        router,
      );
    } catch {
      if (stillCurrent()) void message.error("Could not open this journal page.");
    } finally {
      if (id === pageRequest.current) setPendingPage(undefined);
    }
  };
  const generation = detail.data?.artifact_generation;
  const property = useDefinitionDetail(
    generation === undefined ? null : (route.definitionKey ?? null),
    generation,
  );
  const propertyHelp =
    property.data &&
    definitionHelpMatchesRecord(
      property.data.help,
      route.selection ?? rootNavigation(route.recordKey),
    )
      ? property.data.help
      : undefined;
  const relatedError = property.error;
  const relatedChanged = isArtifactGenerationChanged(relatedError);
  return (
    <>
      <main className="record-view">
        <DocumentPagePane
          layout={recordLayout(detail.data?.presentation)}
          pending={!detail.data && detail.isLoading}
        >
          <RecordDetailPane
            sectionLanding={route.section}
            onJournalPage={openJournalPage}
            identityActions={
              <>
                <AddToRecordButton
                  key={route.recordKey}
                  recordKey={route.recordKey}
                  record={detail.data?.record}
                />
                {detail.data?.record.record_key === route.recordKey && (
                  <CopyEntityLink
                    kind="record"
                    primary={!copyPreviewPage}
                    identity={route.recordKey}
                    page={page}
                    title={
                      page
                        ? detail.data.presentation.identity.title
                        : detail.data.record.title
                    }
                  />
                )}
              </>
            }
            readingKey={JSON.stringify([
              recordReadingIdentity(route.recordKey, route.selection),
              route.definitionKey,
            ])}
            afterContent={
              route.definitionKey && (
                <>
                  {relatedError && (
                    <ErrorNotice
                      error={relatedError}
                      title={
                        relatedChanged
                          ? "Reference collection changed"
                          : "Unable to load related searches"
                      }
                      type={relatedChanged ? "warning" : "error"}
                      action={
                        <Button
                          onClick={() =>
                            void (relatedChanged ? reload() : property.refetch())
                          }
                        >
                          {relatedChanged ? "Refresh" : "Retry"}
                        </Button>
                      }
                    />
                  )}
                  {propertyHelp && property.data && (
                    <DefinitionAssociations
                      actions={property.data.related_filters}
                      generation={property.data.artifact_generation}
                      onReference={onReference}
                      onReload={() => void reload()}
                    />
                  )}
                  {property.data && !propertyHelp && (
                    <p className="muted">
                      This definition no longer points to this entry.
                    </p>
                  )}
                </>
              )
            }
            landing={
              route.landing?.record_key === route.recordKey ? route.landing : undefined
            }
            detail={detail.data}
            error={detail.error}
            onRetry={
              isArtifactGenerationChanged(detail.error)
                ? reload
                : () => void detail.refetch()
            }
            retryLabel={
              isArtifactGenerationChanged(detail.error) ? "Reload record" : "Retry"
            }
            onReload={reload}
            loading={
              detail.isLoading ||
              detail.isFetching ||
              pendingPage === router.state.location.href
            }
            onReference={onReference}
            onRankChange={changeRank}
          />
        </DocumentPagePane>
      </main>
    </>
  );
}
