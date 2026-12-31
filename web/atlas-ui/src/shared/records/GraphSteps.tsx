import { Button, Input, Popover } from "antd";
import {
  ArrowUp,
  ArrowRight,
  ArrowLeft,
  ArrowDown,
  GitBranch,
  Expand,
} from "lucide-react";
import {
  useMemo,
  useRef,
  useLayoutEffect,
  useState,
  useImperativeHandle,
  type ReactNode,
  type Ref,
  type RefObject,
} from "react";
import { PaneIconButton } from "../ui/actions/PaneAction";
import { literalInputProps } from "../ui/forms/literalInputProps";
import { useGraphEdits } from "./progressionGraphEditContext";
import { directPeers, type GraphPeer } from "./progressionGraphBranch";
import { displayedCard } from "./progressionGraphDisplay";
import { isJoin, type GraphContents } from "./progressionGraphModel";
import { cardContext } from "./progressionGraphPresentation";
import { cuePosition, outsideSide, type Side } from "./progressionGraphNavigation";
import type { NavigationCamera } from "./GraphNavigation";
import type { GraphViewport } from "./progressionGraphCamera";
import type { CardSize } from "./progressionGraphLayout";
import { explicitVisit } from "./progressionGraphVisit";

function count(canvas: GraphContents) {
  let n = 0;
  for (const item of canvas.items.values()) if (!isJoin(item)) n++;
  return n;
}

export function BranchControl() {
  const { graph, navigate, navigationBlocked } = useGraphEdits();
  const { frame, selected, relationship, isolation } = graph;
  if (!frame) return null;
  const { branch } = frame;
  if (!branch && (!isolation || relationship)) return null;
  const title = branch ? "Show full graph" : "Isolate branch";
  const total = count(frame.canvas);
  const visible = branch && count(branch.shown);
  const anchor = branch && frame.canvas.items.get(branch.anchor)?.label;
  return (
    <PaneIconButton
      label={title}
      title={
        branch
          ? title + " · " + anchor + " · " + visible + " of " + total + " cards"
          : title
      }
      disabled={navigationBlocked}
      className="graph-branch"
      aria-pressed={!!branch}
      icon={
        branch ? (
          <>
            <Expand size={15} />
            <span className="graph-branch__size" aria-hidden>
              {visible}/{total}
            </span>
          </>
        ) : (
          <GitBranch size={15} />
        )
      }
      onClick={() =>
        navigate({ id: selected, anchor: branch ? undefined : selected, toggle: true })
      }
    />
  );
}

const arrows = { top: ArrowUp, bottom: ArrowDown, left: ArrowLeft, right: ArrowRight };

function Step({
  peers,
  children,
  label,
  side,
  position,
}: {
  peers: GraphPeer[];
  children: ReactNode;
  label: string;
  side?: Side;
  position?: number;
}) {
  const { graph, navigate, navigationBlocked } = useGraphEdits();
  const { frame } = graph;
  const [opened, setOpened] = useState<typeof frame>();
  const open = !!opened && opened === frame && !navigationBlocked;
  const [atOpen, setAtOpen] = useState<{ view: GraphViewport; size: CardSize }>();
  const [filter, setFilter] = useState("");
  const trigger = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  if (!frame) return null;
  const choices = peers.flatMap((peer) => {
    const id = peer.id;
    const item = frame.canvas.items.get(id)!;
    const paths = [...peer.paths.values()];
    const entries = new Map<string, (typeof paths)[number]>();
    for (const path of paths) {
      const binding = explicitVisit({ frame }, id, path);
      const key = JSON.stringify([binding?.target, binding?.offer]);
      if (!entries.has(key)) entries.set(key, path);
    }
    const displayed = displayedCard(frame.layout, id);
    const location = !displayed
      ? "Outside this branch"
      : atOpen && outsideSide(displayed, atOpen.view, atOpen.size)
        ? "Offscreen"
        : undefined;
    const variants = entries.size ? [...entries.values()] : [undefined];
    return variants.map((path, i) => {
      const via = path?.label ?? path?.evidence?.label;
      const source =
        variants.length > 1 &&
        (!via ||
          variants.filter((p) => (p?.label ?? p?.evidence?.label) === via).length > 1)
          ? [via, "Path " + (i + 1)].filter(Boolean).join(" · ")
          : via;
      const detail = [cardContext(item), ...peer.labels, source, location]
        .filter(Boolean)
        .join(" · ");
      return { id, path, title: item.label, detail };
    });
  });
  const choose = ({ id, path }: (typeof choices)[number]) => {
    setOpened(undefined);
    navigate({
      id,
      path,
      anchor: frame.branch ? id : undefined,
      from: {
        id: graph.selected,
        direction: side ? undefined : peers[0].direction,
        projected: !!side,
      },
    });
  };
  const many = choices.length > 1;
  const action = (
    <Button
      ref={trigger}
      type={side ? "default" : "text"}
      size="small"
      disabled={navigationBlocked}
      aria-label={label}
      style={side ? cueStyle(side, position) : undefined}
      aria-haspopup={many ? "dialog" : undefined}
      aria-expanded={many ? open : undefined}
      className={side ? "graph-exit graph-exit--" + side : "graph-step"}
      onClick={() => {
        if (!many) choose(choices[0]);
      }}
    >
      {children}
    </Button>
  );
  if (!many) return action;
  const matches = choices.filter((c) =>
    (c.title + " " + c.detail)
      .toLocaleLowerCase()
      .includes(filter.trim().toLocaleLowerCase()),
  );
  return (
    <Popover
      trigger="click"
      open={open}
      onOpenChange={(next) => {
        if (next) {
          const host = trigger.current
            ?.closest(".progression-graph__body")
            ?.querySelector(".progression-graph__viewport");
          const view = graph.getCamera()?.viewport;
          if (host && view)
            setAtOpen({
              view,
              size: { width: host.clientWidth, height: host.clientHeight },
            });
        }
        setOpened(next ? frame : undefined);
        setFilter("");
      }}
      destroyOnHidden
      arrow={false}
      placement={side === "right" ? "left" : side === "bottom" ? "top" : "bottom"}
      getPopupContainer={(el) =>
        el.closest<HTMLElement>(".progression-graph__body") ?? document.body
      }
      afterOpenChange={(next) => {
        if (next)
          panel.current
            ?.querySelector<HTMLElement>("input,button")
            ?.focus({ preventScroll: true });
      }}
      content={
        <div
          role="dialog"
          aria-label={label}
          ref={panel}
          className="graph-step-list"
          onKeyDownCapture={(event) => {
            if (event.key === "Escape") {
              event.stopPropagation();
              event.preventDefault();
              setOpened(undefined);
              trigger.current?.focus({ preventScroll: true });
            }
          }}
        >
          <strong>{label}</strong>
          {choices.length > 7 && (
            <Input
              {...literalInputProps}
              value={filter}
              allowClear
              aria-label="Filter drawn connections"
              placeholder="Filter drawn connections"
              onChange={(e) => setFilter(e.target.value)}
            />
          )}
          {matches.map(({ title, detail, id, path }, i) => (
            <Button
              type="text"
              key={JSON.stringify([id, path?.id, i])}
              onClick={() => choose(matches[i])}
            >
              <span>
                {title}
                <small>{detail}</small>
              </span>
            </Button>
          ))}
          {!matches.length && <div role="status">No matching connections</div>}
        </div>
      }
    >
      {action}
    </Popover>
  );
}

export function GraphSteps() {
  const { graph } = useGraphEdits();
  const { frame, selected } = graph;
  if (!frame) return null;
  const item = frame.canvas.items.get(selected);
  if (!item || isJoin(item)) return null;
  const vertical = frame.orientation === "top-down";
  const up = directPeers(frame.canvas, selected, "up");
  const down = directPeers(frame.canvas, selected, "down");
  if (!up.length && !down.length) return null;
  const Up = vertical ? ArrowUp : ArrowLeft,
    Down = vertical ? ArrowDown : ArrowRight;
  return (
    <div
      className="graph-steps"
      role="group"
      aria-label="Drawn connections"
      key={selected}
    >
      {up.length > 0 && (
        <Step peers={up} label={"Upstream " + up.length}>
          <Up size={14} />
          Upstream {up.length}
        </Step>
      )}
      {down.length > 0 && (
        <Step peers={down} label={"Downstream " + down.length}>
          Downstream {down.length}
          <Down size={14} />
        </Step>
      )}
    </div>
  );
}

export type ExitHandle = { update: (view: GraphViewport, size: CardSize) => void };
type Exit = { side: Side; ids: string[]; position: number };
function cueStyle(side: Side, point?: number) {
  return side === "top" || side === "bottom" ? { left: point } : { top: point };
}
export function GraphExits({
  ref,
  camera,
  map,
  activeCard,
  returnToCard,
  restoreFocus,
}: {
  ref: Ref<ExitHandle>;
  camera: RefObject<NavigationCamera | null>;
  map: boolean;
  activeCard?: string;
  returnToCard: (id: string) => void;
  restoreFocus: () => void;
}) {
  const { graph, picker } = useGraphEdits();
  const { selected, frame, relationship } = graph;
  const shown = frame?.branch?.shown ?? frame?.canvas;
  const peers = useMemo(() => {
    const byId = new Map<string, GraphPeer>();
    if (shown)
      for (const direction of ["up", "down"] as const) {
        for (const peer of directPeers(shown, selected, direction)) {
          const other = byId.get(peer.id);
          if (!other) byId.set(peer.id, peer);
          else
            byId.set(peer.id, {
              ...peer,
              labels: new Set([...other.labels, ...peer.labels]),
              paths: new Map([...other.paths, ...peer.paths]),
              edges: new Set([...other.edges, ...peer.edges]),
            });
        }
      }
    return byId;
  }, [shown, selected]);
  const boxes = useMemo(
    () =>
      frame
        ? [...peers.keys()].flatMap((id) => {
            const node = displayedCard(frame.layout, id);
            return node ? [{ id, node }] : [];
          })
        : [],
    [frame, peers],
  );
  const [exits, setExits] = useState<{ height: number; items: Exit[] }>({
    height: 0,
    items: [],
  });
  const previous = useRef("");
  const overlay = useRef<HTMLDivElement>(null);
  function update(view: GraphViewport, size: CardSize) {
    if (!frame || !size.width || !size.height) return;
    const node = displayedCard(frame.layout, selected);
    const bins = new Map<Side, string[]>();
    if (node) {
      const side = outsideSide(node, view, size);
      if (side) bins.set(side, [selected]);
      else
        for (const { id, node: target } of boxes) {
          const side = outsideSide(target, view, size);
          if (!side) continue;
          const group = bins.get(side);
          if (group) group.push(id);
          else bins.set(side, [id]);
        }
    }
    const avoid = [
      node,
      activeCard ? displayedCard(frame.layout, activeCard) : undefined,
    ];
    const items = [...bins].map(([side, ids]) => ({
      side,
      ids,
      position: cuePosition(side, view, size, avoid, map),
    }));
    const signature = JSON.stringify([size.height, items]);
    if (previous.current === signature) return;
    previous.current = signature;
    const focused = overlay.current?.contains(document.activeElement);
    setExits({
      height: size.height,
      items,
    });
    if (focused)
      requestAnimationFrame(() => {
        if (document.activeElement === document.body) restoreFocus();
      });
  }
  useImperativeHandle(ref, () => ({ update }));
  useLayoutEffect(() => {
    const view = camera.current?.read();
    if (view) update(view.viewport, view.size);
  });
  if (
    !frame ||
    !shown ||
    relationship ||
    picker.active ||
    !shown.items.has(selected) ||
    isJoin(shown.items.get(selected)!)
  )
    return null;
  return (
    <div ref={overlay} className="graph-exits" style={{ height: exits.height }}>
      {exits.items.map(({ side, ids, position }) => {
        const Arrow = arrows[side];
        const name = shown.items.get(ids[0])?.label;
        if (!name) return null;
        if (ids[0] === selected)
          return (
            <Button
              key={side}
              style={cueStyle(side, position)}
              size="small"
              className={"graph-exit graph-exit--" + side}
              aria-label={"Return to " + name}
              onClick={() => returnToCard(selected)}
            >
              <Arrow size={14} />
              <span>{name}</span>
            </Button>
          );
        const targets = ids.flatMap((id) => peers.get(id) ?? []);
        if (!targets.length) return null;
        const label = ids.length === 1 ? name : ids.length + " connections";
        return (
          <Step
            key={selected + side + JSON.stringify(ids)}
            side={side}
            position={position}
            peers={targets}
            label={label + " offscreen " + side}
          >
            <Arrow size={14} />
            <span>{label}</span>
          </Step>
        );
      })}
    </div>
  );
}
