import { createMemoryHistory, type RouterHistory } from "@tanstack/react-router";

type Entry = Pick<RouterHistory["location"], "href" | "state">;
const tabEntries = new WeakMap<RouterHistory, Entry[]>();

/** A Windows GO checks the final target once. Prove every intervening step before allowing it. */
export function retainsContextualDraft(
  history: RouterHistory,
  from: Entry,
  to: Entry,
  owns: (from: Entry, to: Entry) => boolean,
) {
  const start = from.state.__TSR_index;
  const end = to.state.__TSR_index;
  if (Math.abs(end - start) === 1) return owns(from, to);
  const entries = tabEntries.get(history);
  const matches = (entry: Entry | undefined, other: Entry) =>
    entry?.href === other.href &&
    !!entry.state.__TSR_key &&
    entry.state.__TSR_key === other.state.__TSR_key;
  if (
    !entries ||
    !matches(entries[start], from) ||
    !matches(entries[end], to) ||
    start === end
  )
    return false;
  const direction = Math.sign(end - start);
  for (let i = start; i !== end; i += direction) {
    if (
      !entries[i] ||
      !entries[i + direction] ||
      !owns(
        i === start ? from : entries[i],
        i + direction === end ? to : entries[i + direction],
      )
    )
      return false;
  }
  return true;
}

/** TanStack's memory history runs its registered blockers for pushes and
 * replacements. Browser history also runs them for traversal via popstate;
 * a Windows tab has no browser popstate event. */
export function createDesktopTabHistory(
  href: string,
  activation: () => number | undefined = () => 0,
): RouterHistory {
  const history = createMemoryHistory({ initialEntries: [href] });
  const locations = [history.location];
  tabEntries.set(history, locations);
  history.subscribe(({ action, location }) => {
    if (action.type === "PUSH" || action.type === "REPLACE") {
      locations[location.state.__TSR_index] = location;
      locations.length = history.length;
    }
  });

  const { back, forward, go } = history;
  let checking = false;
  async function traverse(
    offset: number,
    action: "BACK" | "FORWARD" | "GO",
    move: () => void,
    ignoreBlocker = false,
  ) {
    const activeAtStart = activation();
    if (activeAtStart === undefined) return;
    const currentLocation = history.location;
    const index = currentLocation.state.__TSR_index;
    const target = Math.min(Math.max(index + offset, 0), history.length - 1);
    if (index === target) return;
    if (ignoreBlocker) {
      move();
      return;
    }
    if (checking) return;

    checking = true;
    try {
      for (const { blockerFn } of history._getBlockers()) {
        if (
          await blockerFn({ currentLocation, nextLocation: locations[target], action })
        )
          return;
        // A pending save can navigate while the decision is outstanding.
        if (history.location !== currentLocation || activation() !== activeAtStart)
          return;
      }
      move();
    } finally {
      checking = false;
    }
  }
  history.back = (opts) => void traverse(-1, "BACK", back, opts?.ignoreBlocker);
  history.forward = (opts) => void traverse(1, "FORWARD", forward, opts?.ignoreBlocker);
  history.go = (offset, opts) =>
    void traverse(offset, "GO", () => go(offset), opts?.ignoreBlocker);
  return history;
}
