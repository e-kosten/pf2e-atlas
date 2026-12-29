import { type QueryClient, useQueryClient } from "@tanstack/react-query";
import { useLayoutEffect, useMemo, useRef } from "react";
import type { AtlasRouter } from "../../app/router";
import { useRouter } from "@tanstack/react-router";
import {
  type DirectoryKind,
  type DirectoryInput,
  directorySearch,
} from "../../app/routeSearch";
import type { AtlasSearchParams } from "../../app/urlState";
import { useDesktopTab, canFocusTabElement } from "../../app/DesktopTabContext";

type Position = { scroll: number; documentScroll: number };
const cache = new WeakMap<QueryClient, WeakMap<AtlasRouter, Map<string, Position>>>();

function positionCache(client: QueryClient, router: AtlasRouter) {
  let byRouter = cache.get(client);
  if (!byRouter) {
    byRouter = new WeakMap();
    cache.set(client, byRouter);
  }
  let positions = byRouter.get(router);
  if (!positions) {
    positions = new Map();
    byRouter.set(router, positions);
  }
  return positions;
}
function rowActions(table: HTMLElement) {
  return Array.from(table.querySelectorAll<HTMLElement>(".directory-actions"));
}

export function useDirectoryPosition(
  kind: DirectoryKind,
  state: Required<DirectoryInput>,
  ready: boolean,
) {
  const router = useRouter();
  const client = useQueryClient();
  const active = useDesktopTab()?.active ?? true;
  const positions = useMemo(() => positionCache(client, router), [client, router]);
  const key = JSON.stringify([kind, state]);
  const scrollRef = useRef<HTMLElement>(null);
  const tabs = useRef<HTMLDivElement>(null);
  const restored = useRef<string | null>(null);
  function snapshot() {
    if (!active) return;
    const scroll = scrollRef.current?.scrollTop ?? 0;
    const documentScroll = window.scrollY;
    if (scroll || documentScroll) positions.set(key, { scroll, documentScroll });
    else positions.delete(key);
  }
  useLayoutEffect(() => {
    if (!active) return;
    return router.subscribe("onBeforeNavigate", snapshot);
  });
  useLayoutEffect(() => {
    if (!active || !ready || !scrollRef.current || restored.current === key) return;
    const saved = positions.get(key) ?? { scroll: 0, documentScroll: 0 };
    const restore = () => {
      if (scrollRef.current) scrollRef.current.scrollTop = saved.scroll;
      if (window.scrollY !== saved.documentScroll)
        window.scrollTo(0, saved.documentScroll);
    };
    restored.current = key;
    restore();
    const frame = requestAnimationFrame(restore);
    return () => cancelAnimationFrame(frame);
  }, [active, ready, key, positions]);
  const origin = useRef<
    | {
        key: string;
        index: number;
        button: HTMLElement;
        neighbors: (string | undefined)[];
      }
    | undefined
  >(undefined);
  function remember(button: HTMLElement) {
    const table = scrollRef.current;
    if (!table) return;
    const actions = rowActions(table);
    const index = actions.findIndex((item) => item.contains(button));
    if (index < 0) return;
    const neighbors = [
      ...actions.slice(index + 1),
      ...actions.slice(0, index).reverse(),
    ].map((item) => item.dataset.key);
    origin.current = { key, index, button, neighbors };
  }
  function restore() {
    const saved = origin.current;
    origin.current = undefined;
    if (!saved || !active || saved.key !== key) return;
    requestAnimationFrame(() => {
      const table = scrollRef.current;
      if (!table || restored.current !== saved.key || !canFocusTabElement(table))
        return;
      const doc = table.ownerDocument;
      if (doc.activeElement !== doc.body && doc.activeElement !== saved.button) return;
      const actions = rowActions(table);
      if (
        actions[saved.index]?.contains(saved.button) &&
        canFocusTabElement(saved.button)
      ) {
        saved.button.focus({ preventScroll: true });
        return;
      }
      const byKey = new Map(actions.map((item) => [item.dataset.key, item]));
      const neighbor = saved.neighbors.map((id) => byKey.get(id)).find(Boolean);
      const target =
        (
          neighbor ?? actions[Math.min(saved.index, actions.length - 1)]
        )?.querySelector<HTMLElement>('button[aria-haspopup="menu"]') ??
        tabs.current?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]');
      if (canFocusTabElement(target)) target.focus({ preventScroll: true });
    });
  }
  return {
    scrollRef,
    tabs,
    onScroll: snapshot,
    focus: { remember, restore },
    reset(next: AtlasSearchParams) {
      const nextKey = JSON.stringify([kind, directorySearch(kind, next)]);
      if (nextKey !== key) positions.delete(nextKey);
    },
  };
}
