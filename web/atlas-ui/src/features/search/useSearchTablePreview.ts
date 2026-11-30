import {
  useEffectEvent,
  useLayoutEffect,
  useRef,
  useState,
  type RefObject,
} from "react";
import type { RecordNavigationView } from "../../generated/atlas";
import { readingNavigationForUrl } from "../../shared/records/readingUrlNavigation";
import { useRecordPreview } from "../../shared/records/useRecordPreview";
import type { ReferenceReading } from "../../shared/records/useReferenceReading";

export function useSearchTablePreview({
  tableLayout,
  active,
  generation,
  selectedRecordKey,
  reading,
  workspaceElement,
}: {
  tableLayout: boolean;
  active: boolean;
  generation: string | undefined;
  selectedRecordKey: string | null;
  reading: ReferenceReading;
  workspaceElement: RefObject<HTMLElement | null>;
}) {
  const preview = useRecordPreview(undefined, generation);
  const [root, setRoot] = useState<{ key: string; generation: string }>();
  const previousTable = useRef(false);
  const transferPending = useRef(false);
  const available = tableLayout && active && Boolean(generation);
  const validRoot = available && root?.generation === generation;
  const panel = () =>
    workspaceElement.current?.querySelector<HTMLElement>(".reference-results") ??
    undefined;
  const opener = (key: string) =>
    Array.from(panel()?.querySelectorAll<HTMLElement>("[data-record-key]") ?? []).find(
      (link) => link.dataset.recordKey === key,
    );

  function open(
    key: string,
    anchor?: HTMLElement,
    navigation?: RecordNavigationView,
    landing?: RecordNavigationView,
  ) {
    if (!available || !generation) return;
    setRoot({ key, generation });
    preview.open(key, anchor, navigation, landing);
  }

  const transfer = useEffectEvent(() => {
    const request = reading.request;
    if (!selectedRecordKey || request?.navigation.record_key !== selectedRecordKey)
      return;
    const detail = reading.detail;
    const navigation =
      detail?.artifact_generation === generation &&
      detail?.record.record_key === selectedRecordKey
        ? readingNavigationForUrl(detail.selected, request)
        : (request.match ?? request.navigation);
    open(
      selectedRecordKey,
      opener(selectedRecordKey) ?? panel(),
      navigation,
      reading.landing ?? request.landing,
    );
  });
  const { destination, closeForNavigation } = preview;
  useLayoutEffect(() => {
    if (tableLayout && !previousTable.current) transferPending.current = true;
    if (!tableLayout || !active) transferPending.current = false;
    previousTable.current = tableLayout;
    if (root && !validRoot) {
      if (destination) closeForNavigation();
      // Retiring a table session must not affect subsequent List previews.
      // eslint-disable-next-line react-hooks/set-state-in-effect
      setRoot(undefined);
      return;
    }
    if (!available || !transferPending.current) return;
    if (destination) {
      closeForNavigation();
      return;
    }
    transferPending.current = false;
    transfer();
  }, [
    active,
    available,
    closeForNavigation,
    destination,
    root,
    tableLayout,
    validRoot,
  ]);

  return {
    preview,
    open,
    rootKey: validRoot && destination ? root?.key : undefined,
    fallbackFocus: (key: string) => opener(key) ?? panel(),
  };
}
