import {
  useEffectEvent,
  useImperativeHandle,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type Ref,
  type RefObject,
} from "react";
import { ArrowLeft, Keyboard, Map as MapIcon, Search, Ellipsis } from "lucide-react";
import { useGraphEdits } from "./progressionGraphEditContext";
import { BranchControl, GraphExits, type ExitHandle } from "./GraphSteps";
import { navigationCards as allCards } from "./progressionGraphNavigation";
import { Dropdown } from "antd";
import { hasActiveTooltip } from "../ui/AtlasTooltip";
import { PaneIconButton } from "../ui/actions/PaneAction";
import { AtlasModal } from "../ui/overlays/AtlasModal";
import { GraphInputSettings } from "./GraphInputSettings";
import { GraphFind } from "./GraphFind";
import { GraphMinimap, type MapIndicator } from "./GraphMinimap";
import {
  clipped,
  overviewBounds,
  type navigationCards,
} from "./progressionGraphNavigation";
import type { GraphViewport } from "./progressionGraphCamera";
import type {
  CardSize,
  GraphLayout,
  ProgressionEdge,
  ProgressionNode,
} from "./progressionGraphLayout";
import type { GraphViews } from "./useGraphViews";
import "./graphNavigation.css";

export type NavigationCamera = {
  read: () => { center: GraphViewport; viewport: GraphViewport; size: CardSize };
  position: (center: GraphViewport, live?: boolean) => void;
  preview: (node: ProgressionNode, height: number) => void;
  settle: () => void;
};
export type NavigationActions = {
  report: (viewport: GraphViewport, size: CardSize, settled: boolean) => void;
  interrupt: () => void;
  openFind: () => void;
  toggleMap: () => void;
};

const shortcuts = [
  ["Arrow keys", "Move between cards or lines"],
  ["[  ]", "Previous or next card"],
  ["Enter", "Show details"],
  ["A", "Open quick-add"],
  ["Shift + F10", "Open the card menu"],
  ["Delete / Backspace", "Remove a card"],
  ["+  −", "Zoom in or out"],
  ["0", "Fit view"],
  ["F", "Center on selection"],
  ["/", "Find in graph"],
  ["M", "Show or hide minimap"],
  ["Esc", "Close the open panel"],
];

export function GraphNavigation({
  ref,
  layout,
  views,
  cards,
  selected,
  connector,
  dedicated,
  camera,
  host,
  select,
  registerInput,
  restoreCardFocus,
}: {
  ref: Ref<NavigationActions>;
  layout: GraphLayout;
  views: GraphViews;
  cards: ReturnType<typeof navigationCards>;
  selected: string;
  connector?: ProgressionEdge;
  dedicated: boolean;
  camera: RefObject<NavigationCamera | null>;
  host: RefObject<HTMLDivElement | null>;
  select: (id: string) => void;
  registerInput: () => void;
  restoreCardFocus: (el: HTMLElement) => void;
}) {
  const { graph, navigate, navigationBlocked } = useGraphEdits();
  const exits = useRef<ExitHandle>(null);
  const branch = graph.frame?.branch;
  const catalog = useMemo(
    () => (branch ? allCards(branch.full.layout) : cards),
    [branch, cards],
  );
  const map = useRef<MapIndicator>(null);
  const bounds = useMemo(() => overviewBounds(layout), [layout]);
  const [compact, setCompact] = useState(false);
  const [overflow, setOverflow] = useState(false);
  const [help, setHelp] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [find, setFind] = useState<{
    layout: GraphLayout;
    center: GraphViewport;
    opener: HTMLElement | null;
  }>();
  const bar = useRef<HTMLDivElement>(null);
  const latest = useRef<number>(undefined);
  const helpTrigger = useRef<HTMLElement | null>(null);
  const visible = views.showMap ?? (!compact && overflow);
  const active = find?.layout === layout ? find : undefined;
  const tabStop = () =>
    [
      ...(bar.current?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ??
        []),
    ].find((el) => el.offsetWidth);
  const opener = () =>
    document.activeElement instanceof HTMLElement ? document.activeElement : null;
  function restoreFocus(target?: HTMLElement | null) {
    const button = target?.isConnected && target.offsetWidth ? target : tabStop();
    if (button) restoreCardFocus(button);
  }
  const marker = useRef<HTMLElement>(null);
  function clear() {
    marker.current?.removeAttribute("data-find-match");
    marker.current = null;
    setFind(undefined);
  }
  if (find && !active) setFind(undefined);
  const releaseFind = useEffectEvent(() => {
    if (marker.current) {
      marker.current.removeAttribute("data-find-match");
      marker.current = null;
      if (document.activeElement === document.body) restoreFocus();
    }
  });
  useLayoutEffect(() => {
    if (!active) releaseFind();
  }, [active]);
  useLayoutEffect(
    () => () => {
      cancelAnimationFrame(latest.current ?? 0);
      marker.current?.removeAttribute("data-find-match");
    },
    [],
  );

  function openFind() {
    const view = camera.current?.read();
    if (!view?.size.width || !view.size.height) return;
    if (active) {
      close();
      return;
    }
    registerInput();
    setFind({ layout, center: view.center, opener: opener() });
  }
  function close() {
    if (!active) return;
    clear();
    camera.current?.position(active.center);
    restoreFocus(active.opener);
  }
  // Shift+Tab may leave the field without dismissing Find. Let any more
  // deeply nested popups handle Escape before the fullscreen graph can.
  const dismissFind = useEffectEvent((event: KeyboardEvent) => {
    if (
      event.key !== "Escape" ||
      event.defaultPrevented ||
      event.isComposing ||
      !(event.target instanceof HTMLElement) ||
      event.target.closest(".graph-find, [role=menu]")
    )
      return;
    if (!hasActiveTooltip(event.currentTarget as HTMLElement)) {
      event.preventDefault();
      event.stopPropagation();
      close();
    }
  });
  useLayoutEffect(() => {
    const canvas = bar.current?.closest<HTMLElement>(".progression-graph__canvas");
    if (!active || !canvas) return;
    canvas.addEventListener("keydown", dismissFind);
    return () => canvas.removeEventListener("keydown", dismissFind);
  }, [active]);
  function move(center: GraphViewport, live = false) {
    registerInput();
    camera.current?.position(center, live);
  }
  function toggleMap() {
    if (active) close();
    views.setShowMap(!visible);
  }
  function previous() {
    if (!views.previous) return;
    clear();
    if ("selected" in views.previous) {
      const previous = views.previous;
      navigate({ id: previous.selected, anchor: previous.anchor, previous });
      return;
    }
    move(views.previous);
    views.pop();
    restoreFocus();
  }
  function preview(node: ProgressionNode | undefined, height: number) {
    if (!active) return;
    marker.current?.removeAttribute("data-find-match");
    if (node) {
      marker.current =
        host.current?.querySelector<HTMLElement>(
          `[data-graph-node="${CSS.escape(node.id)}"]`,
        ) ?? null;
      marker.current?.setAttribute("data-find-match", "");
      camera.current?.preview(node, height);
    } else camera.current?.position(active.center);
  }

  function choose(id: string) {
    if (!active) return;
    clear();
    if (branch) {
      navigate({ id, anchor: id }, active.center);
      return;
    }
    select(id);
    const next = camera.current?.read();
    if (next) views.remember(active.center, next.center);
  }
  useImperativeHandle(ref, () => ({
    report(viewport, size, settled) {
      if (latest.current !== undefined) cancelAnimationFrame(latest.current);
      latest.current = requestAnimationFrame(() => {
        latest.current = undefined;
        map.current?.update(viewport, size);
        exits.current?.update(viewport, size);
        if (settled && size.width && size.height) {
          setCompact(size.width < 600 || size.height < 310);
          setOverflow((old) => clipped(bounds, viewport, size, old ? 1 : 14));
        }
      });
    },
    interrupt() {
      if (!active) return;
      // A wheel gesture can dismiss Find while the input owns focus. Return
      // to the toolbar without revealing a card or undoing the new pan.
      if (document.activeElement?.closest(".graph-find")) restoreFocus();
      clear();
    },
    openFind,
    toggleMap,
  }));
  const mapLabel = visible ? "Hide minimap" : "Show minimap";
  const openHelp = () => {
    helpTrigger.current = opener();
    close();
    setHelp(true);
  };
  const run: Record<string, () => void> = {
    find: openFind,
    map: toggleMap,
    previous,
    help: openHelp,
  };
  const options = [
    {
      key: "find",
      label: "Find in graph",
      icon: <Search size={15} />,
    },
    { key: "map", label: mapLabel, icon: <MapIcon size={15} /> },
    {
      key: "previous",
      label: "Previous view",
      icon: <ArrowLeft size={15} />,
      disabled: !views.previous,
    },
    {
      key: "help",
      label: "Graph controls and shortcuts",
      icon: <Keyboard size={15} />,
    },
  ];
  return (
    <>
      <div
        className="progression-graph__controls graph-navigation"
        ref={bar}
        onBlurCapture={(event) => {
          // The responsive toolbar can hide the focused button before the
          // canvas resize observer fires. Only transfer a lost focus.
          if (
            !event.relatedTarget &&
            !event.target.offsetWidth &&
            event.currentTarget.contains(event.target)
          )
            restoreFocus();
        }}
      >
        <div className="graph-navigation__wide">
          {options.map(({ key, icon, label, disabled }) => (
            <PaneIconButton
              key={key}
              icon={icon}
              disabled={disabled}
              label={label}
              aria-pressed={key === "map" ? visible : undefined}
              onClick={() => run[key]()}
            />
          ))}
        </div>
        <Dropdown
          trigger={["click"]}
          // eslint-disable-next-line jsx-a11y/no-autofocus -- Arrow keys belong to the menu the user just opened.
          autoFocus
          open={menuOpen}
          onOpenChange={setMenuOpen}
          menu={{
            items: options,
            onKeyDown: (event) => {
              if (event.key !== "Escape") return;
              event.stopPropagation();
              event.preventDefault();
              setMenuOpen(false);
              restoreFocus();
            },
            onClick: ({ key }) => {
              // The menu item disappears on activation. Give dialogs and Find
              // a persistent return target before they take focus.
              setMenuOpen(false);
              restoreFocus();
              run[key]();
            },
          }}
          getPopupContainer={(el) =>
            el.closest<HTMLElement>(".progression-graph__body") ?? document.body
          }
        >
          <button
            className="graph-navigation__more"
            aria-label="Graph navigation"
            type="button"
          >
            <Ellipsis size={17} />
          </button>
        </Dropdown>
        <BranchControl />
      </div>
      {!active && !help && !menuOpen && !navigationBlocked && (
        <GraphExits
          ref={exits}
          camera={camera}
          activeCard={views.activeCard}
          map={!!visible}
          restoreFocus={restoreFocus}
          returnToCard={(id) => {
            const node = cards.find((c) => c.id === id)?.node;
            const controls = camera.current;
            if (!node || !controls) return;
            const start = controls.read().center;
            registerInput();
            controls.preview(node, 0);
            views.remember(start, controls.read().center);
            const target = host.current?.querySelector<HTMLButtonElement>(
              `[data-graph-node="${CSS.escape(id)}"]`,
            );
            if (target) restoreCardFocus(target);
          }}
        />
      )}
      {active && (
        <GraphFind
          cards={catalog}
          shown={cards}
          preview={preview}
          choose={choose}
          close={close}
        />
      )}
      {visible && !active && (
        <GraphMinimap
          ref={map}
          selected={selected}
          connector={connector}
          bounds={bounds}
          layout={layout}
          read={() => camera.current?.read()}
          move={move}
          settle={() => camera.current?.settle()}
          commit={(start) => {
            const view = camera.current?.read();
            if (view) views.remember(start, view.center);
          }}
        />
      )}
      <AtlasModal
        title="Graph controls and shortcuts"
        open={help}
        onCancel={() => setHelp(false)}
        afterClose={() => {
          if (document.activeElement === document.body)
            restoreFocus(helpTrigger.current);
        }}
        footer={null}
        width={780}
        destroyOnHidden
      >
        <div className="graph-help">
          <section>
            <GraphInputSettings />
            <h3>Getting around</h3>
            <p>
              Drag anywhere on the graph to pan. Hold Ctrl or ⌘ while scrolling to zoom
              in on the pointer.
            </p>
            <p>
              {dedicated
                ? "On a touchscreen, drag to pan or pinch to zoom."
                : "In a record, scroll or swipe to move the page. Use two fingers to pan or pinch to zoom the graph."}{" "}
              Press and hold a card to open its menu.
            </p>
            <p>
              Click the minimap to jump to a spot. Drag the outline or use the arrow
              keys to move around.
            </p>
            <p>
              Isolate branch follows the paths through the selected card. Use Upstream
              or Downstream to visit a connected card. Arrows at the edge point to cards
              offscreen.
            </p>
            <p>
              Previous view restores your framing. After a branch or connection jump, it
              also restores your selection.
            </p>
          </section>
          <section>
            <h3>Keyboard shortcuts</h3>
            <p>
              Tab into the graph to use these shortcuts. Tab again to reach the card’s
              controls.
            </p>
            <dl>
              {shortcuts.map(([key, action]) => (
                <div key={key}>
                  <dt>
                    <kbd>{key}</kbd>
                  </dt>
                  <dd>{action}</dd>
                </div>
              ))}
            </dl>
          </section>
        </div>
      </AtlasModal>
    </>
  );
}
