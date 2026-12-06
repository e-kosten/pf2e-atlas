import type { AtlasRouter } from "./router";

const listeners = new WeakMap<AtlasRouter, Set<() => void>>();

export function onReferenceOpening(router: AtlasRouter, listener: () => void) {
  let registered = listeners.get(router);
  if (!registered) {
    registered = new Set();
    listeners.set(router, registered);
  }
  registered.add(listener);
  return () => {
    registered.delete(listener);
  };
}

export function referenceOpening(router: AtlasRouter) {
  listeners.get(router)?.forEach((listener) => listener());
}
