import { QueryClient } from "@tanstack/react-query";
import {
  captureWorkspaceOpener,
  restoreWorkspaceOpener,
} from "./progressionWorkspaceOpener";

it.each([false, true])(
  "restores the exact link on Back after a late page (focus moved: %s)",
  async (moved) => {
    const client = new QueryClient();
    const key = ["options", "visit"];
    const saved = { pages: ["initial", "continuation"], pageParams: [0, 72] };
    client.setQueryData(key, saved);
    const pane = document.createElement("section");
    const heading = document.createElement("h2");
    heading.tabIndex = -1;
    const rows = document.createElement("div");
    rows.dataset.progressionPages = JSON.stringify(key);
    const earlier = document.createElement("a");
    earlier.href = "/progression";
    const opener = document.createElement("a");
    opener.href = earlier.href;
    rows.append(earlier, opener);
    pane.append(heading, rows);
    document.body.append(pane);
    let stop;
    try {
      const captured = captureWorkspaceOpener(client, "entry", opener, pane);
      expect(captured).toMatchObject({ occurrence: 1, entry: "entry" });
      opener.remove();
      client.setQueryData(key, { pages: ["initial"], pageParams: [0] });
      stop = restoreWorkspaceOpener(client, captured!, pane, heading);
      expect(client.getQueryData(key)).toEqual(saved);
      expect(document.activeElement).toBe(heading);
      if (moved) earlier.focus();
      rows.append(opener);
      await Promise.resolve();
      expect(document.activeElement).toBe(moved ? earlier : opener);
    } finally {
      stop?.();
      pane.remove();
      client.clear();
    }
  },
);
