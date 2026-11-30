import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, Empty, Flex } from "antd";
import { ArrowDown, ArrowUp, Maximize2 } from "lucide-react";
import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent,
  type CSSProperties,
  type RefObject,
} from "react";
import { AtlasLink } from "../../app/AtlasLink";
import { recordDestination } from "../../app/destinations";
import { isPrimaryActivation } from "../../app/navigation";
import type {
  ProgressionView,
  RecordDetailView,
  RecordNavigationView,
} from "../../generated/atlas";
import {
  isArtifactGenerationChanged,
  referenceQueryMeta,
} from "../queries/referenceQueries";
import { LoadingStatus } from "../ui/LoadingStatus";
import { PaneIconButton } from "../ui/actions/PaneAction";
import { AtlasModal } from "../ui/overlays/AtlasModal";
import type { RecordReferenceHandler } from "./PreparedContent";
import { useReferenceRecordNavigation } from "./ReferenceHelp";
import { ReferenceHelpHost } from "./ReferenceHelpHost";
import {
  collapseGraphBranch,
  hideOtherBranches,
  recordId,
  scanGraphBranch,
  shownDependents,
  startGraph,
  type GraphDirection,
  type GraphModel,
} from "./progressionGraphModel";
import { layoutProgression, type GraphLayout } from "./progressionGraphLayout";
import { progressionQuery, ProgressionError } from "./progressionReads";
import { measureProgressionCards } from "./progressionGraphCards";
import { useGraphBranches } from "./progressionGraphBranches";
import { ProgressionGraphCanvas, type GraphViewport } from "./ProgressionGraphCanvas";
import "./progressionGraph.css";

type Props = {
  detail: RecordDetailView;
  visit: string;
  surface: RefObject<HTMLDivElement | null>;
  onReference?: RecordReferenceHandler;
  onReload?: () => void;
  reloadLabel?: string;
  onList: () => void;
};

type GraphAction = GraphDirection | "collapse-up" | "collapse-down" | "hide" | "all";

type Canvas = { graph: GraphModel; layout: GraphLayout };
type SavedView = { canvas?: Canvas; selected?: string; viewport?: GraphViewport };
const initialView: SavedView = {};
const motionTime = 180;
const directions: readonly GraphDirection[] = ["up", "down"];
const graphStyle = { "--progression-motion": `${motionTime}ms` } as CSSProperties;

export default function ProgressionGraph(props: Props) {
  const { detail, onReload, reloadLabel, onList } = props;
  const inheritedReference = useReferenceRecordNavigation();
  const onReference = props.onReference ?? inheritedReference;
  const overview = useQuery(
    progressionQuery(detail.selected, detail.artifact_generation),
  );
  if (overview.error) {
    return (
      <ProgressionError
        error={overview.error}
        retry={() => void overview.refetch()}
        onReload={onReload}
        reloadLabel={reloadLabel}
      />
    );
  }
  if (!overview.data) return <LoadingStatus label="Loading progression…" />;
  if (
    !overview.data.prerequisites.length &&
    !overview.data.required_by.entries.length
  ) {
    const ancestry =
      overview.data.ancestry_feat_pools.length ||
      overview.data.available_through.entries.length;
    return (
      <Empty
        image={Empty.PRESENTED_IMAGE_SIMPLE}
        description={
          ancestry
            ? "Ancestry feat access is available in List."
            : "No linked prerequisites or dependent records."
        }
      >
        {!!ancestry && <Button onClick={onList}>Show list</Button>}
      </Empty>
    );
  }
  const graph = (
    <GraphWorkspace {...props} onReference={onReference} overview={overview.data} />
  );
  return onReference ? (
    graph
  ) : (
    <ReferenceHelpHost
      generation={detail.artifact_generation}
      visibleOwnerRecordKey={detail.record.record_key}
    >
      {graph}
    </ReferenceHelpHost>
  );
}

function GraphWorkspace({
  detail,
  visit,
  surface,
  onReference: readerReference,
  onReload,
  reloadLabel,
  overview,
}: Omit<Props, "onList"> & { overview: ProgressionView }) {
  const client = useQueryClient();
  const inheritedReference = useReferenceRecordNavigation();
  const onReference = readerReference ?? inheritedReference;
  const root = recordId(detail.selected);
  const generation = detail.artifact_generation;
  const key = useMemo(
    () => ["progression-graph", "active-branches", generation, detail.selected, visit],
    [detail.selected, generation, visit],
  );
  const { data: saved } = useQuery({
    queryKey: key,
    queryFn: (): SavedView => initialView,
    initialData: initialView,
    enabled: false,
    meta: referenceQueryMeta,
  });
  const [initialError, setInitialError] = useState<unknown>();
  const [attempt, retry] = useState(0);
  const [pending, setPending] = useState(new Set<string>());
  const [errors, setErrors] = useState(new Map<string, unknown>());
  const [motion, setMotion] = useState<Set<string>>();
  const [placement, setPlacement] = useState<{
    fullscreen: boolean;
    center?: GraphViewport;
    inlineHeight?: number;
  }>({ fullscreen: false });
  const [visible, setVisible] = useState<string[]>([]);
  const queue = useRef(Promise.resolve());
  const requests = useRef(new Set<string>());
  const pruning = useRef(0);
  const active = useRef<AbortController | undefined>(undefined);
  const selected = saved.selected ?? root;
  const viewport = useRef(saved.viewport);
  const fullscreenActive = useRef(false);
  const activeBody = useRef<HTMLDivElement>(null);
  const fullscreenButton = useRef<HTMLButtonElement>(null);
  const inspectorHeading = useRef<HTMLHeadingElement>(null);
  const focusInspector = useRef(false);
  const nextInspectorFocus = useRef<GraphDirection | "heading" | null>(null);
  const {
    branches,
    inspector,
    scan,
    retry: retryBranch,
    readDirect,
  } = useGraphBranches(saved.canvas?.graph, selected, visible, generation);

  useEffect(() => {
    const controller = new AbortController();
    active.current = controller;
    return () => {
      controller.abort();
      if (viewport.current)
        client.setQueryData<SavedView>(key, (current) => ({
          ...current,
          viewport: viewport.current,
        }));
    };
  }, [client, key]);

  useEffect(() => {
    if (client.getQueryData<SavedView>(key)?.canvas) return;
    let live = true;
    const label = detail.record.title;
    const graph = startGraph(overview, label, detail.record.level ?? undefined);
    // Fit a new camera to the expanded frame. A saved camera skips this setup.
    const measurementHost = surface.current ?? document.body;
    void Promise.all([
      measureProgressionCards(graph, measurementHost).then((sizes) =>
        layoutProgression(graph, sizes),
      ),
      waitForWidth(measurementHost),
    ]).then(
      ([layout]) => {
        if (live)
          client.setQueryData<SavedView>(key, (current) => ({
            ...current,
            canvas: { graph, layout },
          }));
      },
      (error: unknown) => {
        if (live) setInitialError(error);
      },
    );
    return () => {
      live = false;
    };
  }, [attempt, client, detail.record, key, overview, surface]);

  useEffect(() => {
    if (!focusInspector.current) return;
    focusInspector.current = false;
    inspectorHeading.current?.focus({ preventScroll: true });
  }, [selected]);

  function select(id: string, fromInspector = false) {
    if (selected === id) return;
    focusInspector.current = fromInspector;
    client.setQueryData<SavedView>(key, (current) => ({ ...current, selected: id }));
  }

  useEffect(() => {
    const target = nextInspectorFocus.current;
    if (!target) return;
    nextInspectorFocus.current = null;
    const action =
      target === "heading"
        ? null
        : inspectorHeading.current
            ?.closest("aside")
            ?.querySelector<HTMLButtonElement>(`[data-expand="${target}"]`);
    (action ?? inspectorHeading.current)?.focus({ preventScroll: true });
  }, [saved.canvas]);

  function operate(id: string, action: GraphAction, trigger: HTMLElement) {
    const operation = JSON.stringify([id, action]);
    const session = active.current;
    const before = client.getQueryData<SavedView>(key)?.canvas;
    if (!session || !before || requests.current.has(operation)) return;
    const { signal } = session;
    const navigation = before.graph.items.get(id)?.navigation;
    const direction = action === "up" || action === "down" ? action : undefined;
    const folding =
      action === "collapse-up" ? "up" : action === "collapse-down" ? "down" : undefined;
    if (direction) {
      const branch = scan(before.graph, id, direction);
      if (branch.status === "failed") {
        retryBranch(branch.read);
        return;
      }
      if (branch.status !== "ready") return;
    }
    if (action === "all" && !navigation) return;
    if (folding || action === "hide") pruning.current += 1;
    const pruneVersion = pruning.current;
    const valid = () =>
      !signal.aborted && (action !== "all" || pruneVersion === pruning.current);
    if (trigger.hasAttribute("data-direction")) select(id);
    const hadFocus = document.activeElement === trigger;
    requests.current.add(operation);
    setPending(new Set(requests.current));
    setErrors((current) => {
      const next = new Map(current);
      next.delete(operation);
      if (folding || action === "hide") next.delete(JSON.stringify([id, "all"]));
      return next;
    });

    async function run() {
      // Loading direct pages must not hold up a later Hide or Collapse.
      const pages =
        action === "all" && navigation
          ? await readDirect(navigation, valid)
          : undefined;
      if (!valid()) return;
      const change = queue.current.then(async () => {
        if (!valid()) return;
        const current = client.getQueryData<SavedView>(key)?.canvas;
        if (!current?.graph.items.has(id)) return;
        let graph: GraphModel | undefined;
        if (folding) {
          graph = collapseGraphBranch(current.graph, id, folding);
        } else if (action === "hide") {
          graph = hideOtherBranches(current.graph, id);
        } else if (direction) {
          const branch = scan(current.graph, id, direction);
          if (branch.status === "ready") graph = branch.graph;
        } else if (pages) {
          for (const side of directions) {
            const next = scanGraphBranch(
              graph ?? current.graph,
              id,
              side,
              (offset) => pages.get(offset),
              Infinity,
            );
            if ("graph" in next && next.added) graph = next.graph;
          }
        }
        if (!graph) return;
        const sizes = await measureProgressionCards(
          graph,
          surface.current ?? document.body,
        );
        if (!valid()) return;
        const anchor = graph.items.get(id)?.navigation ? id : graph.anchor;
        const layout = await layoutProgression(graph, sizes, current.layout, anchor);
        if (!valid()) return;

        const activeElement = document.activeElement;
        const selection = client.getQueryData<SavedView>(key)?.selected ?? root;
        const focusedDirection = activeElement?.getAttribute("data-direction");
        const focusedCard = activeElement
          ?.closest(".progression-graph__node")
          ?.querySelector<HTMLButtonElement>("[data-graph-node]");
        const focusedId = focusedCard?.dataset.graphNode;
        const hasCard = (card: string) => layout.nodes.some(({ id }) => id === card);
        let nextSelection = selection;
        const traversed = new Set<string>();
        while (!hasCard(nextSelection) && !traversed.has(nextSelection)) {
          traversed.add(nextSelection);
          const parent = [...graph.relations.values()].find(
            ({ source }) => source === nextSelection,
          );
          nextSelection = parent?.target ?? (hasCard(id) ? id : graph.anchor);
        }
        if (!hasCard(nextSelection)) nextSelection = graph.anchor;

        if (
          focusedId &&
          hasCard(focusedId) &&
          (focusedDirection === "up" || focusedDirection === "down") &&
          scan(graph, focusedId, focusedDirection).status !== "ready"
        ) {
          focusedCard.focus({ preventScroll: true });
        }
        if (focusedId && !hasCard(focusedId)) {
          nextInspectorFocus.current = "heading";
        } else if (
          !trigger.hasAttribute("data-direction") &&
          selection === id &&
          (activeElement === trigger ||
            (hadFocus && activeElement === document.body)) &&
          (!direction || scan(graph, id, direction).status !== "ready")
        ) {
          nextInspectorFocus.current = folding ?? "heading";
        }

        const affected = window.matchMedia("(prefers-reduced-motion: reduce)").matches
          ? new Set<string>()
          : movingEdges(current.layout, layout);
        if (affected.size) setMotion(affected);
        client.setQueryData<SavedView>(key, (last) => ({
          ...last,
          selected: nextSelection,
          canvas: { graph, layout },
        }));
        if (affected.size) {
          await new Promise<void>((resolve) => window.setTimeout(resolve, motionTime));
          if (!signal.aborted) setMotion(undefined);
        }
      });
      queue.current = change.catch(() => undefined);
      await change;
    }

    void run()
      .catch((error: unknown) => {
        if (valid()) setErrors((current) => new Map(current).set(operation, error));
      })
      .finally(() => {
        requests.current.delete(operation);
        if (!signal.aborted) setPending(new Set(requests.current));
      });
  }

  if (initialError)
    return (
      <ProgressionError
        error={initialError}
        retry={() => {
          setInitialError(undefined);
          retry(attempt + 1);
        }}
      />
    );
  const readErrors = [...inspector.values()].flatMap((branch) =>
    branch.status === "failed" ? [branch.error] : [],
  );
  const stale = [...errors.values(), ...readErrors].find(isArtifactGenerationChanged);
  if (stale)
    return (
      <ProgressionError error={stale} onReload={onReload} reloadLabel={reloadLabel} />
    );
  if (!saved.canvas) return <LoadingStatus label="Arranging progression graph…" />;

  const { graph, layout } = saved.canvas;
  const item = graph.items.get(selected) ?? graph.items.get(graph.anchor)!;
  const neighbors = graph.dependents.get(selected);
  const canHide = hideOtherBranches(graph, selected) !== undefined;
  const collapsible = directions.filter((direction) =>
    collapseGraphBranch(graph, selected, direction),
  );
  const bulkOperation = JSON.stringify([selected, "all"]);
  const bulkError = errors.get(bulkOperation);
  const canRevealAll = [...inspector.values()].some(({ status }) => status === "ready");
  const requirementsKnown = graph.requirements.has(selected);
  const shown = shownDependents(graph, selected);
  const inputs = [...graph.relations.values()].filter(
    (relation) => relation.target === selected,
  );
  const navigation = item.navigation;

  function transfer(fullscreen: boolean) {
    const body = activeBody.current;
    const frame = body?.querySelector(".progression-graph__viewport");
    const camera = viewport.current;
    const center =
      frame && camera
        ? {
            x: (frame.clientWidth / 2 - camera.x) / camera.zoom,
            y: (frame.clientHeight / 2 - camera.y) / camera.zoom,
            zoom: camera.zoom,
          }
        : undefined;
    fullscreenActive.current = fullscreen;
    setPlacement({
      fullscreen,
      center,
      inlineHeight: fullscreen ? body?.getBoundingClientRect().height : undefined,
    });
  }

  function showReference(event: MouseEvent<HTMLElement>, record: RecordNavigationView) {
    if (!onReference || !isPrimaryActivation(event)) return;
    event.preventDefault();
    onReference(record.record_key, event.currentTarget, record);
  }

  function collapseAction(direction: GraphDirection) {
    if (!collapsible.includes(direction)) return null;
    const action = direction === "up" ? "collapse-up" : "collapse-down";
    const operation = JSON.stringify([selected, action]);
    return (
      <Button
        size="small"
        type="text"
        loading={pending.has(operation)}
        onClick={(event) => operate(selected, action, event.currentTarget)}
      >
        {direction === "up" ? "Collapse prerequisites" : "Collapse required by"}
      </Button>
    );
  }

  const canvas = (
    <ProgressionGraphCanvas
      layout={layout}
      hiddenEdges={motion}
      selected={selected}
      initialViewport={saved.viewport}
      initialCenter={placement.center}
      branches={branches}
      onVisible={(ids) => {
        if (fullscreenActive.current !== placement.fullscreen) return;
        setVisible((old) =>
          ids.length === old.length && ids.every((id, index) => id === old[index])
            ? old
            : ids,
        );
      }}
      onExpand={operate}
      onSelect={select}
      onCamera={(camera, settled) => {
        if (fullscreenActive.current !== placement.fullscreen) return;
        viewport.current = camera;
        if (settled)
          client.setQueryData<SavedView>(key, (current) => ({
            ...current,
            viewport: camera,
          }));
      }}
    />
  );
  const details = (
    <aside className="progression-graph__inspector" aria-label="Selected graph entry">
      <h4 ref={inspectorHeading} tabIndex={-1}>
        {navigation ? (
          <AtlasLink
            {...recordDestination({
              recordKey: navigation.record_key,
              selection: navigation,
            })}
            onClick={(event) => showReference(event, navigation)}
          >
            {item.label}
          </AtlasLink>
        ) : (
          item.label
        )}
      </h4>
      {item.level != null && (
        <div className="progression-graph__meta">Level {item.level}</div>
      )}
      {navigation && !!inspector.size && (
        <Flex className="progression-graph__actions" wrap gap="small">
          {directions.map((direction) => {
            const branch = inspector.get(direction);
            if (!branch || branch.status === "exhausted") return null;
            if (branch.status === "checking")
              return (
                <LoadingStatus
                  key={direction}
                  className="progression-graph__meta"
                  label={
                    direction === "up"
                      ? "Checking prerequisites…"
                      : "Checking dependents…"
                  }
                />
              );
            const operation = JSON.stringify([selected, direction]);
            const error =
              errors.get(operation) ??
              (branch.status === "failed" ? branch.error : undefined);
            const label =
              direction === "up"
                ? "Expand prerequisites"
                : neighbors?.records.size
                  ? "More dependents"
                  : "Expand required by";
            return (
              <div key={direction} className="progression-graph__expansion">
                <Button
                  size="small"
                  icon={
                    direction === "up" ? <ArrowUp size={14} /> : <ArrowDown size={14} />
                  }
                  data-expand={direction}
                  loading={pending.has(operation)}
                  onClick={(event) => operate(selected, direction, event.currentTarget)}
                >
                  {error
                    ? `Retry ${direction === "up" ? "prerequisites" : "dependents"}`
                    : label}
                </Button>
                {error != null && (
                  <ProgressionError
                    error={error}
                    onReload={onReload}
                    reloadLabel={reloadLabel}
                  />
                )}
              </div>
            );
          })}
        </Flex>
      )}
      {(canHide || canRevealAll || bulkError != null || pending.has(bulkOperation)) && (
        <Flex className="progression-graph__actions" wrap gap="small">
          {canHide && (
            <Button
              size="small"
              loading={pending.has(JSON.stringify([selected, "hide"]))}
              onClick={(event) => operate(selected, "hide", event.currentTarget)}
            >
              Hide other branches
            </Button>
          )}
          {(canRevealAll || bulkError != null || pending.has(bulkOperation)) && (
            <Button
              size="small"
              loading={pending.has(bulkOperation)}
              onClick={(event) => operate(selected, "all", event.currentTarget)}
            >
              {bulkError
                ? "Retry direct relationships"
                : "Reveal all direct relationships"}
            </Button>
          )}
          {bulkError != null && (
            <ProgressionError
              error={bulkError}
              onReload={onReload}
              reloadLabel={reloadLabel}
            />
          )}
        </Flex>
      )}
      {inputs.length > 0 ? (
        <section className="progression-graph__requirements">
          <div className="progression-graph__section-heading">
            <h5>
              {item.kind === "any_of"
                ? "Any one"
                : item.kind === "all_of"
                  ? "All of"
                  : "Prerequisites"}
            </h5>
            {collapseAction("up")}
          </div>
          <GraphRequirements
            graph={graph}
            target={selected}
            onSelect={(id) => select(id, true)}
          />
        </section>
      ) : navigation &&
        (requirementsKnown || inspector.get("up")?.status === "exhausted") ? (
        <p className="progression-graph__meta">No prerequisites listed.</p>
      ) : null}
      {shown.length > 0 && (
        <section className="progression-graph__requirements">
          <div className="progression-graph__section-heading">
            <h5>Required by</h5>
            {collapseAction("down")}
          </div>
          <ul>
            {shown.map((id) => (
              <li key={id}>
                <Button size="small" type="text" onClick={() => select(id, true)}>
                  {graph.items.get(id)?.label}
                </Button>
              </li>
            ))}
          </ul>
        </section>
      )}
      {navigation && inspector.get("down")?.status === "exhausted" && !shown.length && (
        <p className="progression-graph__meta">No dependent records linked.</p>
      )}
    </aside>
  );

  return (
    <section className="progression-graph" aria-label="Progression graph">
      <div
        className="progression-graph__body"
        ref={placement.fullscreen ? undefined : activeBody}
        style={{ minHeight: placement.inlineHeight }}
      >
        <div className="progression-graph__canvas" style={graphStyle}>
          {!placement.fullscreen && canvas}
          <PaneIconButton
            ref={fullscreenButton}
            className="progression-graph__fullscreen"
            label="Open fullscreen graph"
            icon={<Maximize2 size={16} />}
            tooltip={false}
            onClick={() => transfer(true)}
          />
        </div>
        {!placement.fullscreen && details}
      </div>
      <AtlasModal
        title="Progression graph"
        open={placement.fullscreen}
        layout="document"
        width="100%"
        className="progression-graph-modal"
        destroyOnHidden
        footer={null}
        onCancel={() => transfer(false)}
        afterClose={() => fullscreenButton.current?.focus({ preventScroll: true })}
      >
        {placement.fullscreen && (
          <div className="progression-graph progression-graph--fullscreen">
            <div className="progression-graph__body" ref={activeBody}>
              <div className="progression-graph__canvas" style={graphStyle}>
                {canvas}
              </div>
              {details}
            </div>
          </div>
        )}
      </AtlasModal>
      <div className="progression-graph__legend">
        <span>Prerequisite</span>
        {layout.edges.some(({ alternative }) => alternative) && (
          <span className="progression-graph__legend-alternative">Alternative</span>
        )}
      </div>
    </section>
  );
}

function waitForWidth(surface: HTMLElement | null) {
  const frame = surface?.closest(
    ".record-view__pane--document, .reference-reader--document .reference-reader__scroll > .detail-panel",
  );
  const widthChanges = frame
    ?.getAnimations?.()
    .filter(
      (animation) =>
        "transitionProperty" in animation &&
        animation.transitionProperty === "max-width",
    );
  return Promise.allSettled(widthChanges?.map(({ finished }) => finished) ?? []);
}

function GraphRequirements({
  graph,
  target,
  onSelect,
}: {
  graph: GraphModel;
  target: string;
  onSelect: (id: string) => void;
}) {
  const entries = [...graph.relations.values()].filter(
    (edge) => edge.target === target,
  );
  return (
    <ul>
      {entries.map(({ id, source }) => {
        const item = graph.items.get(source)!;
        const group = item.kind === "all_of" || item.kind === "any_of";
        return (
          <li key={id}>
            {group ? (
              <strong>{item.label}</strong>
            ) : (
              <Button size="small" type="text" onClick={() => onSelect(source)}>
                {item.label}
              </Button>
            )}
            {group && (
              <GraphRequirements graph={graph} target={source} onSelect={onSelect} />
            )}
          </li>
        );
      })}
    </ul>
  );
}

function movingEdges(before: GraphLayout, after: GraphLayout) {
  const positions = new Map(before.nodes.map((node) => [node.id, node]));
  const moved = new Set(
    after.nodes.flatMap(({ id, position, size }) => {
      const old = positions.get(id);
      return old &&
        (old.position.x !== position.x ||
          old.position.y !== position.y ||
          old.size.width !== size.width ||
          old.size.height !== size.height)
        ? [id]
        : [];
    }),
  );
  if (!moved.size) return moved;
  const previousEdges = new Set(before.edges.map(({ id }) => id));
  return new Set(
    after.edges
      .filter(
        (edge) =>
          !previousEdges.has(edge.id) ||
          moved.has(edge.source) ||
          moved.has(edge.target),
      )
      .map((edge) => edge.id),
  );
}
