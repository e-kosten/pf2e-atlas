import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, Empty, Flex } from "antd";
import { ArrowDown, ArrowUp } from "lucide-react";
import {
  useEffect,
  useMemo,
  useRef,
  useState,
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
import type { RecordReferenceHandler } from "./PreparedContent";
import {
  addRequirements,
  appendDependentPage,
  canRevealDependents,
  copyGraph,
  recordId,
  revealDependents,
  seedDependents,
  shownDependents,
  startGraph,
  type GraphModel,
} from "./progressionGraphModel";
import { layoutProgression, type GraphLayout } from "./progressionGraphLayout";
import {
  loadProgression,
  progressionOverview,
  ProgressionError,
} from "./progressionReads";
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

type Direction = "up" | "down";
type Canvas = { graph: GraphModel; layout: GraphLayout };
type SavedView = { canvas?: Canvas; selected?: string; viewport?: GraphViewport };
const initialView: SavedView = {};
const motionTime = 180;

export default function ProgressionGraph(props: Props) {
  const { detail, onReload, reloadLabel, onList } = props;
  const overview = useQuery(
    progressionOverview(detail.selected, detail.artifact_generation),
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
  return <GraphWorkspace {...props} overview={overview.data} />;
}

function GraphWorkspace({
  detail,
  visit,
  surface,
  onReference,
  onReload,
  reloadLabel,
  overview,
}: Omit<Props, "onList"> & { overview: ProgressionView }) {
  const client = useQueryClient();
  const root = recordId(detail.selected);
  const generation = detail.artifact_generation;
  const key = useMemo(
    () => ["progression-graph", generation, detail.selected, visit],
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
  const queue = useRef(Promise.resolve());
  const requests = useRef(new Set<string>());
  const active = useRef<AbortController | undefined>(undefined);
  const selected = saved.selected ?? root;
  const viewport = useRef(saved.viewport);
  const inspectorHeading = useRef<HTMLHeadingElement>(null);
  const focusInspector = useRef(false);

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
    void Promise.all([layoutProgression(graph), waitForWidth(surface.current)]).then(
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

  function expand(
    id: string,
    navigation: RecordNavigationView,
    direction: Direction,
    trigger: HTMLElement,
  ) {
    const operation = JSON.stringify([id, direction]);
    const session = active.current;
    if (!session || requests.current.has(operation)) return;
    const hadFocus = document.activeElement === trigger;
    requests.current.add(operation);
    setPending(new Set(requests.current));
    setErrors((current) => {
      const next = new Map(current);
      next.delete(operation);
      return next;
    });
    queue.current = queue.current
      .then(async () => {
        if (session.signal.aborted) return;
        const current = client.getQueryData<SavedView>(key)?.canvas;
        if (!current) return;
        const graph = copyGraph(current.graph);
        let neighbors = graph.dependents.get(id);
        if (direction === "up" || !neighbors) {
          const result = await client.fetchQuery(
            progressionOverview(navigation, generation),
          );
          if (session.signal.aborted) return;
          seedDependents(graph, id, result.required_by);
          if (direction === "up") addRequirements(graph, id, result.prerequisites);
          neighbors = graph.dependents.get(id);
        }
        if (direction === "down") {
          if (
            neighbors &&
            neighbors.shown >= neighbors.entries.length &&
            neighbors.nextOffset != null
          ) {
            const result = await loadProgression(
              {
                selection: navigation,
                artifact_generation: generation,
                direction: "required_by",
                offset: neighbors.nextOffset,
              },
              session.signal,
            );
            if (session.signal.aborted) return;
            appendDependentPage(graph, id, result.required_by);
          }
          revealDependents(graph, id);
        }

        const layout = await layoutProgression(graph, current.layout, id);
        if (session.signal.aborted) return;
        const activeElement = document.activeElement;
        const selection = client.getQueryData<SavedView>(key)?.selected ?? root;
        const sameSelection = selection === id;
        const actionEnds =
          direction === "up" || !canRevealDependents(graph.dependents.get(id));
        if (
          actionEnds &&
          sameSelection &&
          (activeElement === trigger || (hadFocus && activeElement === document.body))
        ) {
          inspectorHeading.current?.focus({ preventScroll: true });
        }
        const affected = window.matchMedia("(prefers-reduced-motion: reduce)").matches
          ? new Set<string>()
          : movingEdges(current.layout, layout);
        if (affected.size) setMotion(affected);
        // A selected join can disappear when newly disclosed prerequisites make it redundant.
        let nextSelection = selection;
        while (!layout.nodes.some(({ id }) => id === nextSelection)) {
          const next = [...graph.relations.values()].find(
            ({ source }) => source === nextSelection,
          );
          nextSelection = next?.target ?? root;
        }
        if (
          nextSelection !== selection &&
          activeElement
            ?.closest("[data-graph-node]")
            ?.getAttribute("data-graph-node") === selection
        ) {
          focusInspector.current = true;
        }
        client.setQueryData<SavedView>(key, (last) => ({
          ...last,
          selected: nextSelection,
          canvas: { graph, layout },
        }));
        if (affected.size) {
          await new Promise<void>((resolve) => window.setTimeout(resolve, motionTime));
          if (!session.signal.aborted) setMotion(undefined);
        }
      })
      .catch((error: unknown) => {
        if (!session.signal.aborted)
          setErrors((current) => new Map(current).set(operation, error));
      })
      .finally(() => {
        requests.current.delete(operation);
        if (!session.signal.aborted) setPending(new Set(requests.current));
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
  const stale = [...errors.values()].find(isArtifactGenerationChanged);
  if (stale)
    return (
      <ProgressionError error={stale} onReload={onReload} reloadLabel={reloadLabel} />
    );
  if (!saved.canvas) return <LoadingStatus label="Arranging progression graph…" />;

  const { graph, layout } = saved.canvas;
  const item = graph.items.get(selected) ?? graph.items.get(root)!;
  const neighbors = graph.dependents.get(selected);
  const requirementsKnown = graph.requirements.has(selected);
  const shown = shownDependents(graph, selected);
  const inputs = [...graph.relations.values()].filter(
    (relation) => relation.target === selected,
  );
  const buttons: { direction: Direction; label: string; available: boolean }[] = [
    { direction: "up", label: "Expand prerequisites", available: !requirementsKnown },
    {
      direction: "down",
      label: neighbors?.shown ? "More dependents" : "Expand required by",
      available: canRevealDependents(neighbors),
    },
  ];
  const navigation = item.navigation;
  return (
    <section className="progression-graph" aria-label="Progression graph">
      <div className="progression-graph__body">
        <div
          className="progression-graph__canvas"
          style={{ "--progression-motion": `${motionTime}ms` } as CSSProperties}
        >
          <ProgressionGraphCanvas
            layout={layout}
            hiddenEdges={motion}
            selected={selected}
            initialViewport={saved.viewport}
            onSelect={select}
            onCamera={(camera, settled) => {
              viewport.current = camera;
              if (settled)
                client.setQueryData<SavedView>(key, (current) => ({
                  ...current,
                  viewport: camera,
                }));
            }}
          />
        </div>
        <aside
          className="progression-graph__inspector"
          aria-label="Selected graph entry"
        >
          <h4 ref={inspectorHeading} tabIndex={-1}>
            {item.label}
          </h4>
          {item.level != null && (
            <div className="progression-graph__meta">Level {item.level}</div>
          )}
          {navigation && (
            <>
              <AtlasLink
                {...recordDestination({
                  recordKey: navigation.record_key,
                  selection: navigation,
                })}
                onClick={(event) => {
                  if (typeof onReference !== "function" || !isPrimaryActivation(event))
                    return;
                  event.preventDefault();
                  onReference(navigation.record_key, event.currentTarget, navigation);
                }}
              >
                View {item.label}
              </AtlasLink>
              <Flex className="progression-graph__actions" wrap gap="small">
                {buttons
                  .filter(({ available }) => available)
                  .map(({ direction, label }) => {
                    const operation = JSON.stringify([selected, direction]);
                    const error = errors.get(operation);
                    return (
                      <div key={direction} className="progression-graph__expansion">
                        <Button
                          size="small"
                          icon={
                            direction === "up" ? (
                              <ArrowUp size={14} />
                            ) : (
                              <ArrowDown size={14} />
                            )
                          }
                          loading={pending.has(operation)}
                          onClick={(event) =>
                            expand(selected, navigation, direction, event.currentTarget)
                          }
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
            </>
          )}
          {inputs.length > 0 ? (
            <section className="progression-graph__requirements">
              <h5>
                {item.kind === "any_of"
                  ? "Any one"
                  : item.kind === "all_of"
                    ? "All of"
                    : "Prerequisites"}
              </h5>
              <GraphRequirements
                graph={graph}
                target={selected}
                onSelect={(id) => select(id, true)}
              />
            </section>
          ) : navigation && requirementsKnown ? (
            <p className="progression-graph__meta">No prerequisites listed.</p>
          ) : null}
          {shown.length > 0 && (
            <section className="progression-graph__requirements">
              <h5>Required by</h5>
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
          {navigation &&
            neighbors &&
            !canRevealDependents(neighbors) &&
            !neighbors.shown && (
              <p className="progression-graph__meta">No dependent records linked.</p>
            )}
        </aside>
      </div>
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
  const positions = new Map(before.nodes.map((node) => [node.id, node.position]));
  const moved = new Set(
    after.nodes.flatMap(({ id, position }) => {
      const old = positions.get(id);
      return old && (old.x !== position.x || old.y !== position.y) ? [id] : [];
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
