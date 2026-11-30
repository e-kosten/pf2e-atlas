import {
  Activity,
  useCallback,
  useContext,
  useImperativeHandle,
  useRef,
  useState,
  useLayoutEffect,
  type ReactNode,
  type Ref,
} from "react";
import { isCancelledError, QueryClientContext } from "@tanstack/react-query";
import { Button } from "antd";
import { PaneIconButton } from "../ui/actions/PaneAction";
import { BookOpen, Compass } from "lucide-react";
import { AtlasLink } from "../../app/AtlasLink";
import { isPrimaryActivation } from "../../app/navigation";
import { useAtlasRouter } from "../../app/router";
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
  const { mode, setMode } = useRecordExploreLocation();
  const router = useAtlasRouter();
  const visit = useRecordReadingVisit();
  const client = useContext(QueryClientContext);
  const [explored, setExplored] = useState(mode === "explore");
  const [preparation, setPreparation] = useState<ProgressionPreparation | null>(null);
  const previousMode = useRef(mode);
  const root = useRef<HTMLDivElement>(null);
  const bookmark = useRef(0);
  const pending = useRef<object | null>(null);
  const focusProgression = useRef(false);
  const scope =
    mode === "read" && detail?.progression
      ? JSON.stringify([visit, detail.artifact_generation, detail.selected])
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
    if (mode === "read" && scroller) scroller.scrollTop = bookmark.current;
    if (mode === "explore" && focusProgression.current) {
      root.current
        ?.querySelector<HTMLElement>(
          '.record-explore [role="tab"][aria-selected="true"]',
        )
        ?.focus({ preventScroll: true });
    }
    focusProgression.current = false;
  }, [mode]);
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
  async function openProgression(initiator: HTMLElement) {
    if (!detail || !client || !scope || pending.current) return;
    const token = {};
    const origin = router.latestLocation;
    const stillReading = () => {
      const location = router.latestLocation;
      return (
        pending.current === token &&
        location.href === origin.href &&
        (location.state.__TSR_key ?? location.href) === visit &&
        readingView(location.search).view !== "explore"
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
  const reload = progressionNeedsReload(current?.error);
  return (
    <div className="record-workspace" data-reading-mode={mode} ref={root}>
      {identity?.(
        <PaneIconButton
          outlined
          label={mode === "read" ? "Explore related records" : "Read document"}
          onClick={() => changeMode(mode === "read" ? "explore" : "read")}
          icon={mode === "read" ? <Compass size={16} /> : <BookOpen size={16} />}
        />,
        scope && (
          <AtlasLink
            to="."
            search={(current) => ({
              ...current,
              record_view: "explore",
              record_tab: "progression",
            })}
            hash={true}
            onClick={(event) => {
              if (!isPrimaryActivation(event)) return;
              event.preventDefault();
              void openProgression(event.currentTarget);
            }}
          >
            {detail?.progression?.has_prerequisite_dependents
              ? "Dependent feats"
              : "Feat access"}
          </AtlasLink>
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
                reload ? onReload : (event) => void openProgression(event.currentTarget)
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
            scope ? (event) => void openProgression(event.currentTarget) : undefined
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
