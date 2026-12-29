import type { ProgressionMode, ProgressionTarget } from "../../app/progressionLocation";
import { progressionScroller } from "./progressionScroller";
import {
  listTarget,
  rememberModeScroll,
  type ListTarget,
} from "./ProgressionListLayout";
import { accessSection } from "./progressionSections";
import { useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useAtlasRouter } from "../../app/router";
import type { RecordNavigationView } from "../../generated/atlas";
import type { WorkspaceProgressionMode } from "./ProgressionModeControl";
import type { GraphVisitSnapshot } from "./progressionGraphSession";
import {
  followProgressionVisit,
  progressionListHandoff,
  progressionVisitKey,
  recordVisitSubject,
  progressionVisitQueryOptions,
  retainProgressionVisit,
  scopeProgressionVisit,
  type ContributionFocus,
  type ProgressionViewState,
} from "./progressionVisit";
import { recordReadingVisit, useRecordReadingVisit } from "./recordExploreLocation";
import {
  type ProgressionRecordRoot,
  type ProgressionContributionRead,
  prepareProgressionList,
} from "./recordExploreQueries";

const NO_EXPANDED_BRANCHES: readonly string[] = [];
export function useListBranches(
  visit: string,
  generation: string,
  visitSubject: ProgressionTarget | RecordNavigationView,
  cancel?: () => void,
) {
  const client = useQueryClient();
  const router = useAtlasRouter();
  // A spell collection shares a requirement with provider disclosures.
  // Its expandable member rows use their own independent list of paths.
  const historyKey = progressionVisitKey(
    visit,
    generation,
    visitSubject,
    "kind" in visitSubject && visitSubject.kind === "requirement"
      ? "member-expansion"
      : "expanded",
  );
  const { data: expandedBranches } = useQuery({
    ...progressionVisitQueryOptions,
    queryKey: historyKey,
    queryFn: () => NO_EXPANDED_BRANCHES,
    initialData: NO_EXPANDED_BRANCHES,
    enabled: false,
  });
  const viewKey = useMemo(
    () => progressionVisitKey(visit, generation, visitSubject, "view"),
    [generation, visitSubject, visit],
  );
  const entry: ProgressionViewState = {
    scroll: {},
  };
  const { data: view } = useQuery({
    ...progressionVisitQueryOptions,
    queryKey: viewKey,
    queryFn: () => entry,
    initialData: entry,
    enabled: false,
  });
  const restoredHandoff = useRef<{ visitKey: typeof viewKey; linkKey: string }>(
    undefined,
  );
  const rememberHandoff = useCallback(
    (key: string) => {
      progressionListHandoff(router, client, visit, generation, visitSubject, key);
    },
    [router, client, visit, generation, visitSubject],
  );
  const restoreHandoff = useCallback(
    (key: string, link: HTMLElement) => {
      if (
        progressionListHandoff(router, client, visit, generation, visitSubject) !== key
      )
        return;
      const restored = restoredHandoff.current;
      if (restored?.visitKey === viewKey && restored.linkKey === key) return;
      // Keep the bookmark for later history traversal, but restore it once per mount.
      restoredHandoff.current = { visitKey: viewKey, linkKey: key };
      // A later page may mount after the reader has already accepted input.
      if (link.ownerDocument.activeElement === link.ownerDocument.body)
        link.focus({ preventScroll: true });
    },
    [router, client, visit, generation, visitSubject, viewKey],
  );
  function setBranchExpanded(key: string, open: boolean) {
    if (expandedBranches.includes(key) !== open) cancel?.();
    client.setQueryData<readonly string[]>(historyKey, (current) => {
      if (!current || current.includes(key) === open) return current;
      return open ? [...current, key] : current.filter((item) => item !== key);
    });
  }

  return {
    view,
    viewKey,
    branches: { expandedBranches, setBranchExpanded, rememberHandoff, restoreHandoff },
  };
}

export function useRecordProgressionView({
  detail,
  initialFocus,
  initialContribution,
  workspace,
}: {
  detail: ProgressionRecordRoot;
  initialFocus?: ContributionFocus;
  initialContribution?: ProgressionContributionRead;
  workspace: { visit: string; transition: WorkspaceProgressionMode };
}) {
  const generation = detail.artifact_generation;
  const router = useAtlasRouter();
  const readingVisit = useRecordReadingVisit();
  const visit = scopeProgressionVisit(router, workspace.visit);
  const transition = workspace.transition;
  const client = useQueryClient();
  const selection = detail.selected;
  const visitSubject = useMemo(
    () => recordVisitSubject({ selected: selection, visitScope: detail.visitScope }),
    [selection, detail.visitScope],
  );
  const { view, viewKey, branches } = useListBranches(
    visit,
    generation,
    visitSubject,
    transition.cancel,
  );
  useLayoutEffect(
    () => retainProgressionVisit(router, client, visit, generation, visitSubject),
    [router, client, visit, generation, visitSubject],
  );
  const [target, setTarget] = useState<ListTarget>();
  // A focused group can render before either outgoing stream. Only seed it
  // from the same provider and binding as the active List or Graph visit.
  const initialPage =
    initialContribution?.artifact_generation === generation &&
    initialContribution.record.navigation.record_key === selection.record_key &&
    initialContribution.visit_scope === detail.visitScope
      ? initialContribution.result.page
      : undefined;
  const initialRoute = initialPage?.links.find(
    (link) =>
      link.contribution?.group_id === initialFocus?.group &&
      link.contribution?.decision_id === initialFocus?.decision &&
      (!initialFocus?.member || link.route.id === initialFocus.member),
  );
  const focused =
    initialFocus && initialRoute
      ? {
          focus: initialFocus,
          section: accessSection(initialRoute.route, false).key,
          explicit: true,
        }
      : undefined;
  const mode = transition.mode;
  const switchingFrom = useRef<ProgressionMode>(undefined);
  const surface = useRef<HTMLDivElement>(null);
  const pendingReaderRestore = useRef<{
    key: typeof viewKey;
    mode: ProgressionMode;
    offset: number;
    cancel: () => void;
  }>(undefined);
  useLayoutEffect(() => {
    const panel = surface.current;
    const scroller = progressionScroller(panel);
    if (!panel || !scroller) return;
    const offset = client.getQueryData<ProgressionViewState>(viewKey)?.scroll[mode];
    const cachedVisit = client.getQueryCache().find({ queryKey: viewKey, exact: true });
    const stillCurrent = () =>
      cachedVisit && client.getQueryCache().get(cachedVisit.queryHash) === cachedVisit;
    let active = true;
    const pending =
      offset == null ? undefined : { key: viewKey, mode, offset, cancel: finish };
    pendingReaderRestore.current = pending;
    const stillPending = () =>
      active && pending && pendingReaderRestore.current === pending;
    function finish() {
      pendingReaderRestore.current = undefined;
      observer?.disconnect();
    }
    const restoreScroll = () => {
      if (waitingForRoute || !stillPending() || !pending || !stillCurrent()) return;
      if (scroller.scrollHeight - scroller.clientHeight + 1 < pending.offset) return;
      scroller.scrollTop = pending.offset;
      finish();
    };
    const cancelForScroll = (event: Event) => {
      if (event.defaultPrevented || !stillPending()) return;
      const target = event.target;
      if (
        target instanceof Element &&
        target !== scroller &&
        progressionScroller(target) !== scroller
      )
        return;
      finish();
    };
    const cancelForScrollKey = (event: Event) => {
      if (!(event instanceof KeyboardEvent)) return;
      if (
        !["ArrowUp", "ArrowDown", "PageUp", "PageDown", "Home", "End", " "].includes(
          event.key,
        )
      )
        return;
      const target = event.target;
      if (
        target instanceof HTMLElement &&
        (target.closest("input, textarea, select, [contenteditable]") ||
          (event.key === " " && target.closest("button, [role=button]")))
      )
        return;
      cancelForScroll(event);
    };
    const cancelForScrollbar = (event: Event) => {
      if (event.target === scroller) cancelForScroll(event);
    };
    const observer =
      pending && typeof ResizeObserver !== "undefined"
        ? new ResizeObserver(restoreScroll)
        : undefined;
    const scrollEvents = scroller === document.scrollingElement ? document : scroller;
    const location = router.state.location;
    // Restore after the router has applied its own page scroll for this entry.
    let waitingForRoute = router.state.status === "pending";
    const stopWaitingForRoute = router.subscribe("onRendered", ({ toLocation }) => {
      if (toLocation.state.__TSR_key !== location.state.__TSR_key) return;
      waitingForRoute = false;
      restoreScroll();
    });
    let departureOffset: number | undefined;
    // The destination can change the shell's scroll range before the reader unmounts.
    const stopWatchingRoute = router.subscribe("onBeforeLoad", (event) => {
      if (
        !event.fromLocation ||
        recordReadingVisit(router, event.fromLocation) !== readingVisit ||
        stillPending()
      )
        return;
      departureOffset =
        recordReadingVisit(router, event.toLocation) === readingVisit
          ? undefined
          : scroller.scrollTop;
    });
    restoreScroll();
    if (stillPending()) {
      observer?.observe(panel);
      observer?.observe(scroller);
      scrollEvents.addEventListener("wheel", cancelForScroll, { passive: true });
      scrollEvents.addEventListener("touchmove", cancelForScroll, { passive: true });
      scrollEvents.addEventListener("keydown", cancelForScrollKey);
      scrollEvents.addEventListener("pointerdown", cancelForScrollbar);
    }
    return () => {
      stopWatchingRoute();
      stopWaitingForRoute();
      const restored = !stillPending();
      if (!restored) finish();
      active = false;
      scrollEvents.removeEventListener("wheel", cancelForScroll);
      scrollEvents.removeEventListener("touchmove", cancelForScroll);
      scrollEvents.removeEventListener("keydown", cancelForScrollKey);
      scrollEvents.removeEventListener("pointerdown", cancelForScrollbar);
      // A toggle already captured the outgoing offset before changing mode.
      const stored = stillCurrent()
        ? client.getQueryData<ProgressionViewState>(viewKey)
        : undefined;
      const scrollTop = departureOffset ?? scroller.scrollTop;
      const rememberedSwitch = switchingFrom.current === mode;
      if (rememberedSwitch) switchingFrom.current = undefined;
      if (
        restored &&
        stored &&
        !rememberedSwitch &&
        stored.scroll[mode] !== scrollTop
      ) {
        client.setQueryData(viewKey, {
          ...stored,
          scroll: { ...stored.scroll, [mode]: scrollTop },
        });
      }
    };
  }, [client, readingVisit, router, mode, viewKey]);
  // A fresh focused URL owns the initial jump. A revisited entry already
  // has a position. Capture that distinction once, before restoration runs.
  const pendingContributionFocus = useRef(view.scroll.list == null);
  useLayoutEffect(() => {
    const panel = surface.current;
    if (
      !initialFocus ||
      !initialRoute ||
      !panel ||
      mode !== "list" ||
      !pendingContributionFocus.current
    )
      return;
    const controller = new AbortController();
    const finish = () => {
      pendingContributionFocus.current = false;
      controller.abort();
    };
    const locate = () => {
      const group = panel.querySelector<HTMLElement>(
        `[data-decision="${CSS.escape(initialFocus.decision)}"][data-input-group="${CSS.escape(initialFocus.group)}"]`,
      );
      // The List measures its outline while rows have boxes but are hidden.
      // Wait for the opening batch to release before handing focus to a link.
      if (
        !group ||
        group.closest('.progression-list-layout[aria-busy="true"]') ||
        !group.getClientRects().length
      )
        return;
      const member =
        initialFocus.member &&
        group.querySelector<HTMLElement>(
          `[data-contribution-route="${CSS.escape(initialFocus.member)}"]`,
        );
      if (initialFocus.member && !member) return;
      const destination = member || group;
      const link = destination.querySelector<HTMLElement>("a,button");
      if (!link) return;
      link.focus({ preventScroll: true });
      if (document.activeElement !== link) return;
      destination.scrollIntoView?.({ block: "center" });
      finish();
    };
    const observer = new MutationObserver(locate);
    observer.observe(panel, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ["aria-busy", "hidden", "style"],
    });
    controller.signal.addEventListener("abort", () => observer.disconnect());
    for (const event of ["pointerdown", "keydown", "wheel", "touchstart"])
      panel.addEventListener(event, finish, {
        signal: controller.signal,
        passive: true,
      });
    locate();
    return () => controller.abort();
  }, [initialFocus, initialRoute, mode]);
  function rememberMode(destination?: ListTarget) {
    const pending = pendingReaderRestore.current;
    const pendingOffset =
      pending?.key === viewKey && pending.mode === mode ? pending.offset : undefined;
    const scrollTop =
      pendingOffset ?? progressionScroller(surface.current)?.scrollTop ?? 0;
    switchingFrom.current = mode;
    client.setQueryData<ProgressionViewState>(
      viewKey,
      (previous) =>
        previous && {
          ...previous,
          scroll: rememberModeScroll(previous.scroll, mode, scrollTop, destination),
        },
    );
  }

  // Only the graph staged for this switch should consume the List jump.
  if (mode === "graph" && target) setTarget(undefined);

  function followGraph(graph: GraphVisitSnapshot, openOptions?: boolean) {
    // The destination will scroll to Options once its rows have rendered.
    const offset = openOptions
      ? undefined
      : progressionScroller(surface.current)?.scrollTop;
    const snapshot = {
      view: {
        scroll: { ...view.scroll, graph: offset },
      } satisfies ProgressionViewState,
      expanded: branches.expandedBranches,
      graph,
    };
    if (transition.follow) return transition.follow(snapshot);
    return followProgressionVisit(
      router,
      client,
      {
        readingVisit,
        workspaceVisit: workspace.visit,
        generation,
        subject: visitSubject,
      },
      snapshot,
    );
  }

  function changeMode(next: ProgressionMode, recoveryTrigger?: HTMLElement) {
    let destination: ListTarget | undefined;
    if (next === "graph" && mode === "list") {
      const saved = client.getQueryData<GraphVisitSnapshot>(
        progressionVisitKey(visit, generation, visitSubject, "graph"),
      );
      destination = listTarget(
        surface.current,
        progressionScroller(surface.current),
        !!saved?.frame || !!focused,
      );
    }
    setTarget(destination);
    transition.request(
      next,
      () => rememberMode(destination),
      () =>
        prepareProgressionList(
          client,
          selection.record_key,
          generation,
          detail.visitScope,
        ),
      recoveryTrigger,
    );
  }

  return {
    changeMode,
    surface,
    initialPage,
    branches,
    listJump: target ?? (view.scroll.graph == null ? focused : undefined),
    graphKey: JSON.stringify(viewKey),
    visit,
    cancelReaderRestore: () => pendingReaderRestore.current?.cancel(),
    followGraph,
  };
}
