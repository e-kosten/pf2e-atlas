import { Button } from "antd";
import {
  restoreEmbeddedPosition,
  type EmbeddedBookmark,
  type EmbeddedPosition as Position,
} from "./embeddedProgressionVisit";
import { graphInspectionTarget } from "./progressionGraphVisit";
import { sameTarget } from "./progressionContextQueries";
import { rootNavigation } from "./useReferenceReading";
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
  workspaceRoot,
  preparePath,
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
  changeMode: (mode: ProgressionMode, target?: ProgressionTarget) => void;
  open: (visit: string, subject: ProgressionTarget, mode: ProgressionMode) => void;
  follow: (snapshot: Snapshot) => string;
  full: (trigger: HTMLElement, target?: ProgressionTarget) => void;
};

function useEmbeddedVisit(detail: ProgressionRecordRoot) {
  const location = useRouterState({ select: readerLocation });
  const readingVisit = useRecordReadingVisit();
  const { contextual, progressionGraph } = useRecordExploreLocation();
  const state = location.state;
  const owner =
    (contextual ? contextual.owner : state.atlasEmbeddedRoot) ?? readingVisit;
  const visit =
    (contextual ? contextual.visit : state.atlasEmbeddedProgression) ?? owner;
  const isInner = contextual ? !!contextual.inner : !!state.atlasEmbeddedProgression;
  const initial = restoreEmbeddedPosition({
    isInner,
    visit,
    owner,
    reader: detail.selected,
    generation: detail.artifact_generation,
    mode: progressionGraph ? "graph" : "list",
    bookmark: contextual ? contextual.bookmark : state.atlasEmbeddedBookmark,
  });
  return { visit, owner, initial, contextual, readingVisit, location };
}

/** Prepare a returning visit as well as a first visit before hiding a sibling tab. */
export function useProgressionTab(
  detail: ProgressionRecordRoot,
  host: React.RefObject<HTMLElement | null>,
) {
  const router = useAtlasRouter();
  const client = useQueryClient();
  const { visit, contextual, initial, readingVisit } = useEmbeddedVisit(detail);
  const { tab, mode, setTab } = useRecordExploreLocation();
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
      const position =
        client.getQueryData<Position>(
          progressionVisitKey(scoped, generation, selected, "position"),
        ) ?? initial;
      if (!position) {
        setPreparing(undefined);
        setTab(next);
        return;
      }
      const { subject, mode } = position;
      const [root] = await Promise.all([
        client.fetchQuery(workspaceRoot(client, generation, subject, mode)),
        preparePath(client, subject, generation),
      ]);
      if (!current()) return;
      const record =
        root.kind === "record"
          ? !root.detail.visitScope &&
            root.detail.selected.record_key === selected.record_key
            ? detail
            : root.detail
          : undefined;
      const identity = record ? recordVisitSubject(record) : subject;
      if (mode === "graph") {
        const graphKey = progressionVisitKey(scoped, generation, identity, "graph");
        if (!client.getQueryData<GraphVisitSnapshot>(graphKey)?.frame) {
          const [{ prepareProgressionGraph }, graph] = await Promise.all([
            import("./ProgressionGraph"),
            root.kind === "record"
              ? prepareRecordProgressionGraph(client, record ?? root.detail)
              : root,
          ]);
          if (!current()) return;
          const seed = await prepareProgressionGraph(graph, pane, undefined, client);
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
          record.visitScope,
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
  const { visit, owner, initial, contextual, location } = useEmbeddedVisit(detail);
  const { selected, artifact_generation: generation } = detail;
  const rejected = useRejectedReferenceGeneration(generation);
  const index = location.state.__TSR_index;
  const scoped = scopeProgressionVisit(router, visit);
  const positionKey = (id: string) =>
    progressionVisitKey(
      scopeProgressionVisit(router, id),
      generation,
      selected,
      "position",
    );
  const { data: position } = useQuery({
    ...progressionVisitQueryOptions,
    queryKey: positionKey(visit),
    enabled: false,
    queryFn: (): Position | undefined => initial,
    initialData: initial,
  });
  useLayoutEffect(
    () => retainProgressionVisit(router, client, scoped, generation, selected),
    [router, client, scoped, generation, selected],
  );
  const { active, root } = useProgressionRoot(
    generation,
    position?.subject,
    position?.mode,
  );
  const restart = () =>
    push(crypto.randomUUID(), {
      subject: { kind: "record", record_key: selected.record_key },
      mode: "list",
      previousIndex: index,
    });
  const recovery = (
    <div className="action-group">
      {router.history.canGoBack() && (
        <Button onClick={() => router.history.back()}>Back</Button>
      )}
      <Button onClick={restart}>Start from {detail.record.title}</Button>
    </div>
  );
  if (!position)
    return (
      <>
        <p role="alert">
          This progression path is no longer available for this record.
        </p>
        {recovery}
      </>
    );
  const { subject, mode } = position;
  const outer =
    !subject.visit_scope &&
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
    full?: ProgressionTarget,
  ) {
    if (value === undefined) return;
    const target =
      full && !sameTarget(full, subject)
        ? full.kind === "record" && !full.visit_scope
          ? rootNavigation(full.record_key)
          : full
        : full && active?.kind === "record"
          ? recordVisitSubject(active.detail)
          : key;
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
  function push(id: string, next: Position, replace = false) {
    const bookmark: EmbeddedBookmark = {
      owner,
      visit: id,
      reader: selected,
      generation,
      subject: next.subject,
      mode: next.mode,
      previousIndex: next.previousIndex,
      followed: next.followed,
    };
    client.setQueryData(positionKey(id), next);
    if (contextual) {
      contextual.push(id, bookmark, replace);
      return;
    }
    void router.navigate({
      href: location.href,
      replace,
      resetScroll: false,
      hashScrollIntoView: false,
      state: {
        ...location.state,
        atlasEmbeddedRoot: owner,
        atlasEmbeddedProgression: id,
        atlasEmbeddedBookmark: bookmark,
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
    changeMode: (next, target) =>
      push(visit, { ...position, subject: target ?? subject, mode: next }, true),
    open: (id, subject, mode) => push(id, { subject, mode, previousIndex: index }),
    follow(snapshot) {
      const id = crypto.randomUUID();
      seed(id, "graph", snapshot.graph);
      seed(id, "view", snapshot.view);
      seed(id, "expanded", snapshot.expanded);
      push(id, { subject, mode, previousIndex: index, followed: true });
      return id;
    },
    full(trigger, target = subject) {
      if (!active || rejected || !trigger.isConnected) return;
      const id = crypto.randomUUID();
      const view = client.getQueryData<ProgressionViewState>(sourceKey("view"));
      const graph = client.getQueryData<GraphVisitSnapshot>(sourceKey("graph"));
      const expanded = client.getQueryData(sourceKey("expanded"));
      // Seed only the accepted navigation. Preserve the reader's own visit on Back.
      const stop = router.subscribe("onBeforeLoad", ({ toLocation }) => {
        if (toLocation.state.atlasProgressionVisit !== id) return;
        if (sameTarget(subject, target)) seed(id, "expanded", expanded, target);
        if (view && sameTarget(subject, target))
          seed(
            id,
            "view",
            {
              featLevel: view.featLevel,
              heritageLevels: view.heritageLevels,
              scroll: {},
            },
            target,
          );
        const inspected = graphInspectionTarget(graph);
        if (
          graph?.frame &&
          !graph.staleError &&
          inspected &&
          sameTarget(inspected, target)
        )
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
            target,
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
          ...progressionDestination(target, mode),
          state: { atlasProgressionVisit: id },
        })
        .finally(stop);
    },
  };
  if (rejected || root.isError)
    return (
      <>
        <ProgressionError
          error={rejected ?? root.error}
          onReload={onReload}
          reloadLabel={reloadLabel}
          retry={() => void root.refetch()}
        />
        {!rejected && !outer && recovery}
      </>
    );
  return (
    <>
      {position.restored && (
        <p role="status">
          Reopened this path. The previous drawing and reading position were no longer
          available.
        </p>
      )}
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
    </>
  );
}
