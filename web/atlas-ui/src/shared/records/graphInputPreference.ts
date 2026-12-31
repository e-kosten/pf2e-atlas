import { useSyncExternalStore } from "react";

export type GraphInputMode = "automatic" | "mouse" | "trackpad";
const key = "atlas.progression.graphInput";
const change = "atlas-graph-input";
let temporary: GraphInputMode | undefined;

function read(): GraphInputMode {
  if (temporary) return temporary;
  try {
    const mode = localStorage.getItem(key);
    if (mode === "mouse" || mode === "trackpad") return mode;
  } catch {
    // Storage may be unavailable in an embedded view.
  }
  return "automatic";
}

function subscribe(notify: () => void) {
  function sync(event: StorageEvent) {
    if (event.key !== key && event.key !== null) return;
    temporary = undefined;
    notify();
  }
  window.addEventListener("storage", sync);
  window.addEventListener(change, notify);
  return () => {
    window.removeEventListener("storage", sync);
    window.removeEventListener(change, notify);
  };
}

export function useGraphInputMode() {
  return useSyncExternalStore(subscribe, read);
}

export function setGraphInputMode(mode: GraphInputMode) {
  try {
    localStorage.setItem(key, mode);
    temporary = undefined;
  } catch {
    temporary = mode;
  }
  window.dispatchEvent(new Event(change));
  return !temporary;
}
