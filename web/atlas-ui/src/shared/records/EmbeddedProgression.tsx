import type { ProgressionTarget } from "../../app/progressionLocation";
import { useLayoutEffect, useRef, useState } from "react";
import { isCancelledError, useQuery, useQueryClient } from "@tanstack/react-query";
import { useRouterState } from "@tanstack/react-router";
import { progressionDestination } from "../../app/destinations";
import { useAtlasRouter } from "../../app/router";
import type { ProgressionMode } from "../../app/progressionLocation";
import type { RecordNavigationView } from "../../generated/atlas";
import { canFocusTabElement } from "../../app/DesktopTabContext";
import {
  rejectedReferenceGeneration,
  useRejectedReferenceGeneration,
} from "../queries/referenceQueries";
import type { RecordReferenceHandler } from "./PreparedContent";
import { ReferenceHelpProvider } from "./ReferenceHelp";
import {
  ProgressionWorkspace,
  useProgressionRoot,
  listOnly,
  workspaceRoot,
} from "./ProgressionWorkspace";
import { ProgressionError } from "./ProgressionError";
import {
  readerLocation,
  useRecordExploreLocation,
  useRecordReadingVisit,
} from "./recordExploreLocation";
import {
  prepareProgressionList,
  prepareRecordProgressionGraph,
  type ProgressionRecordRoot,
} from "./recordExploreQueries";
import {
  progressionOpener,
  progressionVisitKey,
  recordVisitSubject,
  progressionVisitQueryOptions,
  retainProgressionVisit,
  scopeProgressionVisit,
  type ProgressionViewState,
} from "./progressionVisit";
import type { GraphVisitSnapshot } from "./progressionGraphSession";

type Position = {
  subject: ProgressionTarget;
  mode: ProgressionMode;
  previousIndex?: number;
  followed?: boolean;
};
type Snapshot = {
  graph: GraphVisitSnapshot;
  expanded?: readonly string[];
  view?: unknown;
};
export type EmbeddedHost = {
  toolbar?: HTMLElement | null;
  outer: boolean;
  readerSelection: RecordNavigationView;
  headerRules?: RecordNavigationView;
  newTab: boolean;
  back?: () => void;
  changeMode: (mode: ProgressionMode) => void;
  open: (visit: string, subject: ProgressionTarget, mode: ProgressionMode) => void;
  follow: (snapshot: Snapshot) => void;
  full: (trigger: HTMLElement) => void;
};

/** Prepare a returning visit as well as a first visit before hiding a sibling tab. */
export function useProgressionTab(
  detail: ProgressionRecordRoot,
  host: React.RefObject<HTMLElement | null>,
) {
  const router = useAtlasRouter();
  const client = useQueryClient();
  const readingVisit = useRecordReadingVisit();
  const { contextual, tab, mode, setTab } = useRecordExploreLocation();
  const visit =
    contextual?.visit ??
    readerLocation(router.state).state.atlasEmbeddedProgression ??
    readingVisit;
  const { selected, artifact_generation: generation } = detail;
  const scoped = scopeProgressionVisit(router, visit);
  const scope = JSON.stringify([
    scoped,
    readingVisit,
    selected,
    generation,
    tab,
    mode,
    contextual?.active,
  ]);
  const request = useRef(0);
  const [preparing, setPreparing] = useState<{ scope: string; error?: unknown }>();
  if (preparing && preparing.scope !== scope) setPreparing(undefined);
  useLayoutEffect(
    () => () => {
      request.current++;
      setPreparing(undefined);
    },
    [scope],
  );
  async function change(next: string) {
    const token = ++request.current;
    const pane = host.current;
    if (next !== "progression" || !detail.progression || !pane) {
      setPreparing(undefined);
      setTab(next);
      return;
    }
    const entry = router.latestLocation.state.__TSR_key;
    const current = () =>
      request.current === token &&
      entry === router.latestLocation.state.__TSR_key &&
      canFocusTabElement(pane);
    setPreparing({ scope });
    try {
      const position = client.getQueryData<Position>(
        progressionVisitKey(scoped, generation, selected, "position"),
      );
      const subject = position?.subject ?? {
        kind: "record" as const,
        record_key: selected.record_key,
      };
      const mode = position?.mode ?? "list";
      const root = await client.fetchQuery(
        workspaceRoot(client, generation, subject, mode),
      );
      if (!current()) return;
      const record =
        root.kind === "record"
          ? !root.detail.listScope &&
            root.detail.selected.record_key === selected.record_key
            ? detail
            : root.detail
          : undefined;
      const identity = record ? recordVisitSubject(record) : subject;
      if (mode === "graph" && root.kind !== "choice" && !listOnly(root)) {
        const graphKey = progressionVisitKey(scoped, generation, identity, "graph");
        if (!client.getQueryData<GraphVisitSnapshot>(graphKey)?.frame) {
          const [{ prepareProgressionGraph }, graph] = await Promise.all([
            import("./ProgressionGraph"),
            root.kind === "record"
              ? prepareRecordProgressionGraph(client, record ?? root.detail)
              : root,
          ]);
          if (!current()) return;
          const seed = await prepareProgressionGraph(graph, pane);
          if (current() && !rejectedReferenceGeneration(client, generation))
            seed(client, scoped);
        }
      } else if (record) {
        const view = client.getQueryData<ProgressionViewState>(
          progressionVisitKey(scoped, generation, identity, "view"),
        );
        await prepareProgressionList(
          client,
          record.selected.record_key,
          generation,
          view?.featLevel,
          view?.heritageLevels,
          record.listScope,
        );
      }
      if (!current()) return;
      const error = rejectedReferenceGeneration(client, generation);
      if (error) throw error;
      setPreparing(undefined);
      setTab(next);
    } catch (error) {
      if (current())
        setPreparing(isCancelledError(error) ? undefined : { scope, error });
    } finally {
      if (token === request.current && !current()) setPreparing(undefined);
    }
  }
  return {
    change,
    preparing: preparing?.scope === scope ? preparing : undefined,
    cancel: () => {
      request.current++;
      setPreparing(undefined);
    },
  };
}

export function EmbeddedProgression({
  toolbar,
  detail,
  headerRules,
  onReference,
  onReload,
  reloadLabel,
}: {
  toolbar?: HTMLElement | null;
  detail: ProgressionRecordRoot;
  headerRules?: RecordNavigationView;
  onReference: RecordReferenceHandler;
  onReload?: () => void;
  reloadLabel?: string;
}) {
  if (!detail.progression)
    return <p>No linked progression is available for this record.</p>;
  return (
    <ReferenceHelpProvider
      onReference={onReference}
      generation={detail.artifact_generation}
    >
      <ReaderSubject
        toolbar={toolbar}
        detail={detail}
        headerRules={headerRules}
        onReload={onReload}
        reloadLabel={reloadLabel}
      />
    </ReferenceHelpProvider>
  );
}

function ReaderSubject({
  toolbar,
  detail,
  headerRules,
  onReload,
  reloadLabel = "Reload record",
}: {
  toolbar?: HTMLElement | null;
  detail: ProgressionRecordRoot;
  headerRules?: RecordNavigationView;
  onReload?: () => void;
  reloadLabel?: string;
}) {
  const router = useAtlasRouter();
  const client = useQueryClient();
  const location = useRouterState({ select: readerLocation });
  const readingVisit = useRecordReadingVisit();
  const { progressionGraph, contextual } = useRecordExploreLocation();
  const { selected, artifact_generation: generation } = detail;
  const rejected = useRejectedReferenceGeneration(generation);
  const visit =
    contextual?.visit ?? location.state.atlasEmbeddedProgression ?? readingVisit;
  const index = location.state.__TSR_index;
  const scoped = scopeProgressionVisit(router, visit);
  const positionKey = (id: string) =>
    progressionVisitKey(
      scopeProgressionVisit(router, id),
      generation,
      selected,
      "position",
    );
  const initial: Position = {
    subject: { kind: "record", record_key: selected.record_key },
    mode: progressionGraph && !detail.listOnly ? "graph" : "list",
  };
  const { data: position } = useQuery({
    ...progressionVisitQueryOptions,
    queryKey: positionKey(visit),
    enabled: false,
    queryFn: () => initial,
    initialData: initial,
  });
  useLayoutEffect(
    () => retainProgressionVisit(router, client, scoped, generation, selected),
    [router, client, scoped, generation, selected],
  );
  const { subject } = position;
  const { active, root } = useProgressionRoot(generation, subject, position.mode);
  const mode = listOnly(active) ? "list" : position.mode;
  const outer =
    !subject.list_scope &&
    subject.kind === "record" &&
    subject.record_key === selected.record_key;
  const current = outer && active?.kind === "record" ? { ...active, detail } : active;
  const key = current?.kind === "record" ? recordVisitSubject(current.detail) : subject;
  const sourceKey = (family: "view" | "graph" | "expanded") =>
    progressionVisitKey(scoped, generation, key, family);
  function seed(
    id: string,
    family: "view" | "graph" | "expanded",
    value: unknown,
    full = false,
  ) {
    if (value === undefined) return;
    const target =
      full && active?.kind === "record" ? recordVisitSubject(active.detail) : key;
    client.setQueryData(
      progressionVisitKey(
        scopeProgressionVisit(router, id),
        generation,
        target,
        family,
      ),
      value,
    );
  }
  function push(id: string, next: Position) {
    client.setQueryData(positionKey(id), next);
    if (contextual) {
      contextual.push(id);
      return;
    }
    void router.navigate({
      href: location.href,
      resetScroll: false,
      hashScrollIntoView: false,
      state: {
        ...location.state,
        atlasEmbeddedProgression: id,
        atlasProgressionFollow: next.followed ? id : undefined,
      },
    });
  }
  const embedded: EmbeddedHost = {
    toolbar,
    outer,
    readerSelection: selected,
    headerRules,
    newTab: !!contextual,
    back:
      position.previousIndex === index - 1 && router.history.canGoBack()
        ? () => router.history.back()
        : undefined,
    changeMode: (next) =>
      client.setQueryData(positionKey(visit), { ...position, mode: next }),
    open: (id, subject, mode) => push(id, { subject, mode, previousIndex: index }),
    follow(snapshot) {
      const id = crypto.randomUUID();
      seed(id, "graph", snapshot.graph);
      seed(id, "view", snapshot.view);
      seed(id, "expanded", snapshot.expanded);
      push(id, { subject, mode, previousIndex: index, followed: true });
    },
    full(trigger) {
      if (!active || rejected || !trigger.isConnected) return;
      const id = crypto.randomUUID();
      const view = client.getQueryData<ProgressionViewState>(sourceKey("view"));
      const graph = client.getQueryData<GraphVisitSnapshot>(sourceKey("graph"));
      const expanded = client.getQueryData(sourceKey("expanded"));
      // Seed only the accepted navigation. Preserve the reader's own visit on Back.
      const stop = router.subscribe("onBeforeLoad", ({ toLocation }) => {
        if (toLocation.state.atlasProgressionVisit !== id) return;
        seed(id, "expanded", expanded, true);
        if (view && subject.kind === "record")
          seed(
            id,
            "view",
            {
              featLevel: view.featLevel,
              heritageLevels: view.heritageLevels,
              scroll: {},
            },
            true,
          );
        if (graph?.frame && !graph.staleError)
          seed(
            id,
            "graph",
            {
              ...graph,
              bookmark: {
                ...graph.bookmark,
                fullscreen: false,
                fullscreenTop: undefined,
                detailJump: undefined,
              },
            },
            true,
          );
        progressionOpener(router, client, visit, generation, key, {
          entry: location.state.__TSR_key ?? location.href,
          href: trigger.getAttribute("href") ?? "",
          occurrence: 0,
          full: true,
        });
      });
      void router
        .navigate({
          ...progressionDestination(subject, mode),
          state: { atlasProgressionVisit: id },
        })
        .finally(stop);
    },
  };
  if (rejected || root.isError)
    return (
      <ProgressionError
        error={rejected ?? root.error}
        onReload={onReload}
        reloadLabel={reloadLabel}
        retry={() => void root.refetch()}
      />
    );
  return (
    <ProgressionWorkspace
      active={current}
      subject={subject}
      mode={mode}
      generation={generation}
      visit={visit}
      surfaceEntry={visit}
      embedded={embedded}
      reload={onReload ?? (() => void root.refetch())}
      reloadLabel={reloadLabel}
    />
  );
}
