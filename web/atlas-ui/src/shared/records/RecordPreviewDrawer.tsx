import { ConfigProvider } from "antd";
import { EncounterContentCurrent, ParticipantReading } from "./encounterReading";
import { RecordReferenceDrawer } from "./RecordReferenceDrawer";
import type { RecordPreviewContentProps } from "./recordPreviewTypes";
import type { useRecordPreview } from "./useRecordPreview";

export function RecordPreviewDrawer({
  preview,
  primaryCopy,
  ...options
}: Pick<
  RecordPreviewContentProps,
  | "actions"
  | "context"
  | "restoreAnchorFocus"
  | "fallbackFocus"
  | "visibleOwnerRecordKey"
  | "readingContext"
> & {
  preview: ReturnType<typeof useRecordPreview>;
  primaryCopy?: boolean;
}) {
  if (!preview.destination || !preview.showDrawer) return null;
  return (
    <ParticipantReading value={preview.participantReading}>
      <EncounterContentCurrent value={preview.encounterContentCurrent}>
        <RecordReferenceDrawer
          {...options}
          primaryCopy={primaryCopy}
          actions={
            options.actions && (
              <ConfigProvider
                componentDisabled={preview.navigationPending || undefined}
              >
                {options.actions}
              </ConfigProvider>
            )
          }
          openingStatus={preview.openingStatus}
          navigationStatus={preview.navigationStatus}
          onStartClose={preview.startClosing}
          destination={preview.destination}
          origin={preview.origin}
          definition={preview.definition}
          help={preview.help}
          onHelp={preview.openHelp}
          anchor={preview.anchor}
          detail={preview.detail}
          loading={preview.loading}
          error={preview.error}
          onRetry={preview.retry}
          onReload={preview.reload}
          retryLabel={preview.retryLabel}
          reloadLabel={preview.reloadLabel}
          onClose={preview.close}
          onNavigateAway={preview.closeForNavigation}
          onGraphHandoff={preview.openFullPage}
          handoffFailed={preview.handoffFailed}
          onReference={preview.open}
          onRankChange={preview.changeRank}
          readingHistory={preview.readingHistory}
          requestedNavigation={preview.selection}
          landing={preview.landing}
        />
      </EncounterContentCurrent>
    </ParticipantReading>
  );
}
