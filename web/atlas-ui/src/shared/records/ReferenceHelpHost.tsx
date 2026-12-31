import { useRouter } from "@tanstack/react-router";
import {
  createContext,
  createElement,
  useContext,
  useEffect,
  type ReactNode,
} from "react";
import {
  ReferenceDrawerVisible,
  ReferenceHelpProvider,
  useReferenceHelpHandler,
  useReferenceRecordNavigation,
} from "./ReferenceHelp";
import type { RecordPreviewDrawer } from "./RecordPreviewDrawer";
import { useRecordPreview } from "./useRecordPreview";

/** The application supplies the drawer so hosts inside record content don't import it. */
export const ReferencePreviewRenderer = createContext<
  typeof RecordPreviewDrawer | null
>(null);

export type ReferencePreviewOptions = {
  preview: ReturnType<typeof useRecordPreview>;
  readingContext?: ReactNode;
  fallbackFocus?: () => HTMLElement | null | undefined;
  primaryCopy?: boolean;
};

type HelpHostProps = {
  children: ReactNode;
  generation?: string;
  visibleOwnerRecordKey?: string;
  recordPreview?: ReferencePreviewOptions;
  recordActions?: (
    record: import("../../generated/atlas").RecordSummaryView,
  ) => ReactNode;
};

/** Hosts without a selected record compose the same contextual reading owner. */
export function ReferenceHelpHost({
  children,
  generation,
  recordActions,
  visibleOwnerRecordKey,
  recordPreview,
}: HelpHostProps) {
  const onHelp = useReferenceHelpHandler();
  const onReference = useReferenceRecordNavigation();
  if (recordPreview)
    return (
      <ReferenceHelpSession
        {...recordPreview}
        generation={generation}
        recordActions={recordActions}
        visibleOwnerRecordKey={visibleOwnerRecordKey}
      >
        {children}
      </ReferenceHelpSession>
    );
  return (onHelp || onReference) &&
    !recordActions &&
    visibleOwnerRecordKey === undefined ? (
    <ReferenceHelpProvider generation={generation}>{children}</ReferenceHelpProvider>
  ) : (
    <LocalReferenceHelpHost
      generation={generation}
      recordActions={recordActions}
      visibleOwnerRecordKey={visibleOwnerRecordKey}
    >
      {children}
    </LocalReferenceHelpHost>
  );
}

function LocalReferenceHelpHost(props: HelpHostProps) {
  const preview = useRecordPreview(undefined, props.generation);
  return <ReferenceHelpSession {...props} preview={preview} />;
}

function ReferenceHelpSession({
  children,
  generation,
  recordActions,
  visibleOwnerRecordKey,
  preview,
  readingContext,
  fallbackFocus,
  primaryCopy,
}: HelpHostProps & ReferencePreviewOptions) {
  const Drawer = useContext(ReferencePreviewRenderer);
  const atlasRouter = useRouter();
  const { destination, closeForNavigation } = preview;
  useEffect(() => {
    if (!destination) return;
    return atlasRouter.subscribe("onBeforeNavigate", ({ fromLocation, toLocation }) => {
      if (fromLocation && fromLocation.pathname !== toLocation.pathname)
        closeForNavigation();
    });
  }, [destination, closeForNavigation, atlasRouter]);
  if (!Drawer)
    throw new Error("ReferenceHelpHost requires a reference preview renderer");
  return (
    <ReferenceHelpProvider
      onHelp={preview.openHelp}
      onReference={preview.open}
      generation={generation}
    >
      <ReferenceDrawerVisible value={preview.showDrawer}>
        {children}
      </ReferenceDrawerVisible>
      {createElement(Drawer, {
        preview,
        primaryCopy,
        actions: preview.detail && recordActions?.(preview.detail.record),
        visibleOwnerRecordKey,
        readingContext,
        fallbackFocus,
        restoreAnchorFocus: Boolean(fallbackFocus),
      })}
    </ReferenceHelpProvider>
  );
}
