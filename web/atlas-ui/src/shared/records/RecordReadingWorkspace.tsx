import { useRouter } from "@tanstack/react-router";
import {
  Activity,
  useCallback,
  useContext,
  useId,
  useImperativeHandle,
  useRef,
  useState,
  useLayoutEffect,
  type MouseEvent,
  type ReactNode,
  type Ref,
} from "react";
import { isCancelledError, QueryClientContext } from "@tanstack/react-query";
import { Button } from "antd";
import { PaneIconButton } from "../ui/actions/PaneAction";
import { BookOpen, Compass } from "lucide-react";
import { AtlasLink } from "../../app/AtlasLink";
import { recordProgressionDestination } from "../../app/destinations";
import { isPrimaryActivation } from "../../app/navigation";
import { readingView, type RecordExploreTab } from "../../app/urlState";
import type { RecordDetailView } from "../../generated/atlas";
import { ErrorNotice } from "../feedback/ErrorNotice";
import { LoadingStatus } from "../ui/LoadingStatus";
import {
  OpenRecordProgression,
  useRecordExploreLocation,
  useRecordReadingVisit,
} from "./recordExploreLocation";
import { prepareProgression, progressionNeedsReload } from "./recordExploreQueries";

type ProgressionPreparation =
  | { scope: string; kind: "pending"; error?: unknown }
  | { scope: string; kind: "error"; error: unknown };

/** Read and explore share one identity and the host's existing scroll surface. */
export function RecordReadingWorkspace({
  children,
  explore,
  identity,
  status,
  readingNotice,
  detail,
  onReload,
  reloadLabel = "Reload record",
  retireProgressionRef,
}: {
  children: ReactNode;
  explore: ReactNode;
  identity?: (action: ReactNode, dependentFeatsLink: ReactNode) => ReactNode;
  status?: ReactNode;
  readingNotice?: ReactNode;
  detail?: RecordDetailView;
  onReload?: () => void;
  reloadLabel?: string;
  retireProgressionRef?: Ref<() => void>;
}) {
  const { mode, setMode, contextual } = useRecordExploreLocation();
  const router = useRouter();
  const visit = useRecordReadingVisit();
  const client = useContext(QueryClientContext);
  const [explored, setExplored] = useState(mode === "explore");
  const [preparation, setPreparation] = useState<ProgressionPreparation | null>(null);
  const previousMode = useRef(mode);
  const root = useRef<HTMLDivElement>(null);
  const bookmark = useRef(0);
  const accessLinkId = useId();
  const pending = useRef<object | null>(null);
  const focusProgression = useRef(false);
  const progressionOpener = useRef<{ abilityKey?: string; element: HTMLElement }>(
    undefined,
  );
  const contextualActive = contextual?.active ?? true;
  const abilityKey = contextual?.abilityKey;
  const scope =
    mode === "read" && detail?.progression && contextualActive
      ? JSON.stringify([visit, detail.artifact_generation, detail.selected, abilityKey])
      : null;
  const current = preparation?.scope === scope ? preparation : null;
  if (preparation && !current) setPreparation(null);
  const retire = useCallback(() => {
    if (!pending.current) return;
    pending.current = null;
    setPreparation(null);
  }, []);
  useImperativeHandle(retireProgressionRef, () => retire, [retire]);
  useLayoutEffect(
    () => () => {
      // Retire the navigation intent without cancelling shared cache queries.
      pending.current = null;
    },
    [scope],
  );
  useLayoutEffect(() => {
    if (previousMode.current === mode) return;
    previousMode.current = mode;
    let host = root.current?.parentElement ?? null;
    while (host && !/(auto|scroll)/.test(getComputedStyle(host).overflowY))
      host = host.parentElement;
    const scroller = host ?? document.scrollingElement;
    const opener = progressionOpener.current;
    const focused = document.activeElement;
    const ownedFocus =
      contextualActive &&
      opener &&
      opener.abilityKey === abilityKey &&
      (focused === document.body || root.current?.contains(focused));
    if (mode === "read") {
      if (scroller) scroller.scrollTop = bookmark.current;
      if (ownedFocus) {
        const target = opener.element.isConnected
          ? opener.element
          : document.getElementById(accessLinkId);
        target?.focus({ preventScroll: true });
      }
    }
    if (mode === "explore" && (focusProgression.current || ownedFocus)) {
      root.current
        ?.querySelector<HTMLElement>(
          '.record-explore [role="tab"][aria-selected="true"]',
        )
        ?.focus({ preventScroll: true });
    }
    focusProgression.current = false;
  }, [mode, abilityKey, contextualActive, accessLinkId]);
  function changeMode(next: "read" | "explore", tab?: RecordExploreTab) {
    if (next === "explore") {
      let host = root.current?.parentElement ?? null;
      while (host && !/(auto|scroll)/.test(getComputedStyle(host).overflowY))
        host = host.parentElement;
      bookmark.current = (host ?? document.scrollingElement)?.scrollTop ?? 0;
      setExplored(true);
    }
    setMode(next, tab);
  }
  async function openProgression(initiator: HTMLElement, retry = false) {
    if (!detail || !client || !scope || pending.current) return;
    if (contextual && !retry && initiator === document.activeElement)
      progressionOpener.current = { abilityKey, element: initiator };
    const token = {};
    const origin = router.latestLocation;
    const stillReading = () => {
      const location = router.latestLocation;
      return (
        pending.current === token &&
        location.href === origin.href &&
        (location.state.__TSR_key ?? location.href) === visit &&
        (contextual || readingView(location.search).view !== "explore")
      );
    };
    pending.current = token;
    setPreparation({ scope, kind: "pending", error: current?.error });
    try {
      await prepareProgression(client, detail.selected, detail.artifact_generation);
      if (!stillReading()) return;
      focusProgression.current = initiator === document.activeElement;
      changeMode("explore", "progression");
      setPreparation(null);
    } catch (error) {
      if (stillReading()) {
        setPreparation(
          isCancelledError(error) ? null : { scope, kind: "error", error },
        );
      }
    } finally {
      if (pending.current === token) pending.current = null;
    }
  }
  function activateProgressionLink(event: MouseEvent<HTMLElement>) {
    if (!isPrimaryActivation(event)) return;
    event.preventDefault();
    void openProgression(event.currentTarget);
  }
  const accessLabel = detail?.progression?.spell_advancement
    ? "Spell advancement"
    : detail?.progression?.has_prerequisite_dependents
      ? "Dependent feats"
      : "Progression";
  const accessLink =
    scope &&
    detail &&
    (contextual ? (
      <AtlasLink
        {...recordProgressionDestination(detail.selected)}
        id={accessLinkId}
        onClick={activateProgressionLink}
      >
        {accessLabel}
      </AtlasLink>
    ) : (
      <AtlasLink
        to="."
        search={(current) => ({
          ...current,
          record_view: "explore",
          record_tab: "progression",
        })}
        hash={true}
        onClick={activateProgressionLink}
      >
        {accessLabel}
      </AtlasLink>
    ));
  const reload = progressionNeedsReload(current?.error);
  return (
    <div className="record-workspace" data-reading-mode={mode} ref={root}>
      {identity?.(
        <PaneIconButton
          outlined
          label={mode === "read" ? "Explore related records" : "Read document"}
          onClick={() => {
            retire();
            if (mode === "read") progressionOpener.current = undefined;
            changeMode(mode === "read" ? "explore" : "read");
          }}
          icon={mode === "read" ? <Compass size={16} /> : <BookOpen size={16} />}
        />,
        accessLink && detail?.progression?.has_prerequisite_dependents ? (
          <>Progression: {accessLink}</>
        ) : (
          accessLink
        ),
      )}
      {current?.kind === "pending" && (
        <div className="record-workspace__progression-loading">
          <LoadingStatus label="Loading progression…" />
        </div>
      )}
      {current?.error !== undefined && (
        <ErrorNotice
          error={current.error}
          title="Unable to load progression"
          compact
          action={
            <Button
              size="small"
              disabled={reload && !onReload}
              onClick={
                reload
                  ? onReload
                  : (event) => void openProgression(event.currentTarget, true)
              }
            >
              {reload ? reloadLabel : "Retry"}
            </Button>
          }
        />
      )}
      {status}
      {mode === "read" && readingNotice}
      <Activity mode={mode === "read" ? "visible" : "hidden"}>
        <OpenRecordProgression
          value={
            // Keep the focused shortcut mounted in the hidden document for Back.
            scope || (contextual && contextualActive && detail?.progression)
              ? (event) => void openProgression(event.currentTarget)
              : undefined
          }
        >
          <div className="record-workspace__reading">{children}</div>
        </OpenRecordProgression>
      </Activity>
      <Activity mode={mode === "explore" ? "visible" : "hidden"}>
        {explored || mode === "explore" ? explore : null}
      </Activity>
    </div>
  );
}
