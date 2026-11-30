import { useQuery } from "@tanstack/react-query";
import { Button, Empty } from "antd";
import { ChevronRight, Maximize2 } from "lucide-react";
import {
  useEffect,
  useRef,
  useState,
  type MouseEvent,
  type ReactNode,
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
import { LoadingStatus, loadingFeedbackDelay } from "../ui/LoadingStatus";
import { PaneIconButton } from "../ui/actions/PaneAction";
import { AtlasModal } from "../ui/overlays/AtlasModal";
import type { RecordReferenceHandler } from "./PreparedContent";
import { useReferenceRecordNavigation } from "./ReferenceHelp";
import { ReferenceHelpHost } from "./ReferenceHelpHost";
import {
  shownDependents,
  type GraphContents,
  type GraphDirection,
} from "./progressionGraphModel";
import {
  ProgressionGraphCanvas,
  restoreGraphCardFocus,
  type GraphViewport,
  type ProgressionCanvasActions,
} from "./ProgressionGraphCanvas";
import {
  GraphClearanceError,
  useProgressionGraph,
  type BranchStatus,
  type GraphAction,
  type Operation,
} from "./progressionGraphSession";
import { ProgressionError } from "./ProgressionError";
import { progressionQuery } from "./recordExploreQueries";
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

export default function ProgressionGraph(props: Props) {
  const { detail, onReload, reloadLabel, onList } = props;
  const inheritedReference = useReferenceRecordNavigation();
  const onReference = props.onReference ?? inheritedReference;
  const overview = useQuery(
    progressionQuery(detail.selected, detail.artifact_generation, { branch: true }),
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
    const featAccess =
      overview.data.access_pools.length || overview.data.access_routes.entries.length;
    return (
      <Empty
        image={Empty.PRESENTED_IMAGE_SIMPLE}
        description={
          ancestry
            ? "Ancestry feat access is available in List."
            : featAccess
              ? "Feat access is available in List."
              : "No linked prerequisites or dependent records."
        }
      >
        {Boolean(ancestry || featAccess) && <Button onClick={onList}>Show list</Button>}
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
  onList,
  overview,
}: Props & { overview: ProgressionView }) {
  const inheritedReference = useReferenceRecordNavigation();
  const onReference = readerReference ?? inheritedReference;
  const graph = useProgressionGraph(detail, overview, visit, surface);
  const { frame, selected } = graph;
  const [placement, setPlacement] = useState<{
    fullscreen: boolean;
    center?: GraphViewport;
    inlineHeight?: number;
  }>({ fullscreen: false });
  const fullscreenActive = useRef(false);
  const activeBody = useRef<HTMLDivElement>(null);
  const canvasActions = useRef<ProgressionCanvasActions>(null);
  const fullscreenButton = useRef<HTMLButtonElement>(null);
  const inspectorHeading = useRef<HTMLHeadingElement>(null);
  const focusInspector = useRef(false);
  const focusBeforeChange = useRef<{
    element: HTMLElement;
    card?: string;
    direction?: GraphDirection;
  }>(null);

  useEffect(() => {
    if (!focusInspector.current) return;
    focusInspector.current = false;
    inspectorHeading.current?.focus({ preventScroll: true });
  }, [selected]);

  useEffect(() => {
    const focus = focusBeforeChange.current;
    if (!focus) return;
    const active = document.activeElement;
    if (active !== focus.element && active !== document.body) {
      focusBeforeChange.current = null;
      return;
    }
    if (focus.element.isConnected) return;
    focusBeforeChange.current = null;
    const card =
      focus.card &&
      [
        ...(activeBody.current?.querySelectorAll<HTMLButtonElement>(
          "[data-graph-node]",
        ) ?? []),
      ].find((node) => node.dataset.graphNode === focus.card);
    const action = focus.direction
      ? inspectorHeading.current
          ?.closest("aside")
          ?.querySelector<HTMLButtonElement>(`[data-expand="${focus.direction}"]`)
      : null;
    if (card) restoreGraphCardFocus(card);
    else (action ?? inspectorHeading.current)?.focus({ preventScroll: true });
  }, [frame, graph.branches]);

  function select(id: string, fromInspector = false) {
    if (fromInspector) canvasActions.current?.revealCard(id);
    if (selected === id) return;
    focusInspector.current = fromInspector;
    graph.select(id);
  }

  function operate(id: string, action: GraphAction, trigger: HTMLElement) {
    if (trigger.hasAttribute("data-direction")) select(id);
    const hadFocus = document.activeElement === trigger;
    graph.operate(id, action, () => {
      const active = document.activeElement;
      const focused =
        active === document.body && hadFocus
          ? trigger
          : active instanceof HTMLElement
            ? active
            : undefined;
      if (!focused || !activeBody.current?.contains(focused)) return;
      const card = focused
        .closest(".progression-graph__node")
        ?.querySelector<HTMLButtonElement>("[data-graph-node]");
      if (focused === trigger && trigger.hasAttribute("data-direction") && card) {
        restoreGraphCardFocus(card);
        return;
      }
      const fold = focused.dataset.collapse;
      focusBeforeChange.current = {
        element: focused,
        card: card?.dataset.graphNode,
        direction: fold === "up" || fold === "down" ? fold : undefined,
      };
    });
  }

  function transfer(fullscreen: boolean) {
    const body = activeBody.current;
    const frame = body?.querySelector(".progression-graph__viewport");
    const camera = graph.getCamera();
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

  if (graph.staleError)
    return (
      <ProgressionError
        error={graph.staleError}
        onReload={onReload}
        reloadLabel={reloadLabel}
      />
    );
  if (graph.initialError instanceof GraphClearanceError)
    return (
      <Empty
        image={Empty.PRESENTED_IMAGE_SIMPLE}
        description="Graph could not be drawn."
      >
        <Button onClick={onList}>Show list</Button>
      </Empty>
    );
  if (graph.initialError)
    return <ProgressionError error={graph.initialError} retry={graph.retryInitial} />;
  const statuses = graph.branches.get(selected);
  if (!frame) return <LoadingStatus label="Arranging progression graph…" />;

  const { contents, layout } = frame;
  const item = contents.items.get(selected) ?? contents.items.get(frame.graph.anchor)!;
  const navigation = item.navigation;
  const dependents = shownDependents(contents, selected);
  const hiding = graph.operation("hide");
  const inputs = [...contents.relations.values()].some(
    (link) => link.target === selected && !link.reference,
  );

  const canvas = (
    <ProgressionGraphCanvas
      layout={layout}
      ref={canvasActions}
      selected={selected}
      getCamera={graph.getCamera}
      initialCenter={placement.center}
      branches={graph.branches}
      onVisible={(ids) => {
        if (fullscreenActive.current === placement.fullscreen) graph.setVisible(ids);
      }}
      onExpand={operate}
      onSelect={select}
      onCamera={(camera, settled) => {
        if (fullscreenActive.current === placement.fullscreen)
          graph.updateCamera(camera, settled);
      }}
    />
  );
  const details = (
    <aside className="progression-graph__inspector" aria-label="Selected graph entry">
      <div className="progression-graph__identity">
        <h4 ref={inspectorHeading} tabIndex={-1}>
          {navigation ? (
            <AtlasLink
              {...recordDestination({
                recordKey: navigation.record_key,
                selection: navigation,
              })}
              onClick={(event) => showReference(event, navigation)}
            >
              {item.linkLabel ?? item.label}
            </AtlasLink>
          ) : (
            item.label
          )}
          {navigation && item.linkLabel && item.label.slice(item.linkLabel.length)}
        </h4>
        {item.level != null && (
          <div className="progression-graph__meta">Level {item.level}</div>
        )}
      </div>
      <div className="progression-graph__sections">
        <DirectionSection
          title={
            item.kind === "any_of"
              ? "Any one"
              : item.kind === "all_of"
                ? "All of"
                : "Prerequisites"
          }
          direction="up"
          branch={statuses?.get("up")}
          collapsible={graph.pruning.has("collapse-up")}
          operation={graph.operation("collapse-up")}
          operate={(action, trigger) => operate(selected, action, trigger)}
          onReload={onReload}
          reloadLabel={reloadLabel}
        >
          {inputs && (
            <GraphRequirements
              graph={contents}
              target={selected}
              onSelect={(id) => select(id, true)}
            />
          )}
        </DirectionSection>
        <DirectionSection
          title="Required by"
          direction="down"
          branch={statuses?.get("down")}
          collapsible={graph.pruning.has("collapse-down")}
          operation={graph.operation("collapse-down")}
          operate={(action, trigger) => operate(selected, action, trigger)}
          onReload={onReload}
          reloadLabel={reloadLabel}
        >
          {dependents.length > 0 && (
            <ul className="progression-graph__rows">
              {dependents.map((id) => (
                <li key={id}>
                  <RelationshipRow
                    label={contents.items.get(id)!.label}
                    onSelect={() => select(id, true)}
                  />
                </li>
              ))}
            </ul>
          )}
        </DirectionSection>
      </div>
      {(graph.pruning.has("hide") || hiding) && (
        <div className="progression-graph__actions">
          <Button
            type="text"
            size="small"
            loading={
              hiding?.status === "pending" ? { delay: loadingFeedbackDelay } : false
            }
            onClick={(event) => operate(selected, "hide", event.currentTarget)}
          >
            Hide other branches
          </Button>
          {hiding?.status === "failed" && <GraphActionError error={hiding.error} />}
        </div>
      )}
    </aside>
  );
  const legend = (
    <div className="progression-graph__legend">
      <span>Prerequisite</span>
      {layout.edges.some(({ reference }) => reference) && (
        <span className="progression-graph__legend-reference">Referenced record</span>
      )}
      {layout.edges.some(({ alternative }) => alternative) && (
        <span className="progression-graph__legend-alternative">Alternative</span>
      )}
    </div>
  );

  return (
    <section className="progression-graph" aria-label="Progression graph">
      <div
        className="progression-graph__body"
        ref={placement.fullscreen ? undefined : activeBody}
        style={{ minHeight: placement.inlineHeight }}
      >
        <div className="progression-graph__canvas">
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
              <div className="progression-graph__canvas">{canvas}</div>
              {details}
            </div>
          </div>
        )}
      </AtlasModal>
      {legend}
    </section>
  );
}

function GraphActionError({
  error,
  onReload,
  reloadLabel,
}: {
  error: Error;
  onReload?: () => void;
  reloadLabel?: string;
}) {
  if (error instanceof GraphClearanceError)
    return (
      <div className="progression-graph__meta" role="status">
        Previous graph kept. This update couldn’t be drawn clearly.
      </div>
    );
  return (
    <ProgressionError error={error} onReload={onReload} reloadLabel={reloadLabel} />
  );
}

function DirectionSection({
  title,
  direction,
  branch,
  collapsible,
  operation,
  operate,
  onReload,
  reloadLabel,
  children,
}: {
  title: string;
  direction: GraphDirection;
  branch?: BranchStatus;
  collapsible: boolean;
  operation?: Operation;
  operate: (action: GraphAction, trigger: HTMLElement) => void;
  onReload?: () => void;
  reloadLabel?: string;
  children: ReactNode;
}) {
  const status = branch?.status;
  const directionLabel = direction === "up" ? "prerequisites" : "required by";
  const readLabel = direction === "up" ? "prerequisites" : "dependents";
  const fold = direction === "up" ? "collapse-up" : "collapse-down";
  const error =
    branch?.status === "failed"
      ? branch.error
      : operation?.status === "failed"
        ? operation.error
        : undefined;
  const canExpand = status === "ready" || status === "pending" || status === "failed";
  if (!children && !canExpand && !collapsible && !operation && status !== "checking")
    return null;
  return (
    <section className="progression-graph__requirements">
      <div className="progression-graph__section-heading">
        <h5>{title}</h5>
        <div className="progression-graph__section-actions">
          {canExpand && (
            <Button
              type="text"
              size="small"
              data-expand={direction}
              aria-label={
                status === "failed" ? `Retry ${readLabel}` : `Expand ${directionLabel}`
              }
              loading={status === "pending" ? { delay: loadingFeedbackDelay } : false}
              onClick={(event) => operate(direction, event.currentTarget)}
            >
              {status === "failed" ? "Retry" : "Expand"}
            </Button>
          )}
          {(collapsible || operation) && (
            <Button
              type="text"
              size="small"
              data-collapse={direction}
              aria-label={`Collapse ${directionLabel}`}
              loading={
                operation?.status === "pending"
                  ? { delay: loadingFeedbackDelay }
                  : false
              }
              onClick={(event) => operate(fold, event.currentTarget)}
            >
              Collapse
            </Button>
          )}
          {status === "checking" && (
            <LoadingStatus
              className="progression-graph__meta"
              label={`Checking ${readLabel}…`}
            />
          )}
        </div>
      </div>
      {error && (
        <GraphActionError error={error} onReload={onReload} reloadLabel={reloadLabel} />
      )}
      {children}
    </section>
  );
}

function RelationshipRow({ label, onSelect }: { label: string; onSelect: () => void }) {
  return (
    <Button
      type="text"
      size="small"
      className="progression-graph__relationship"
      onClick={onSelect}
    >
      <span>{label}</span>
      <ChevronRight aria-hidden="true" size={14} />
    </Button>
  );
}

function GraphRequirements({
  graph,
  target,
  onSelect,
}: {
  graph: GraphContents;
  target: string;
  onSelect: (id: string) => void;
}) {
  const entries = [...graph.relations.values()].filter(
    (edge) => edge.target === target && !edge.reference,
  );
  return (
    <ul className="progression-graph__rows">
      {entries.map(({ id, source }) => {
        const item = graph.items.get(source)!;
        const group = item.kind === "all_of" || item.kind === "any_of";
        return (
          <li key={id}>
            {group ? (
              <>
                <strong className="progression-graph__group">{item.label}</strong>
                <GraphRequirements graph={graph} target={source} onSelect={onSelect} />
              </>
            ) : (
              <RelationshipRow label={item.label} onSelect={() => onSelect(source)} />
            )}
          </li>
        );
      })}
    </ul>
  );
}
