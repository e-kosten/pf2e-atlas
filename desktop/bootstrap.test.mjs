import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { setImmediate } from "node:timers/promises";
import { runInNewContext } from "node:vm";
import { test } from "node:test";

const requireWeb = createRequire(
  new URL("../web/atlas-ui/package.json", import.meta.url),
);
const { JSDOM } = requireWeb("jsdom");
const script = readFileSync(
  new URL("./bootstrap/setup.js", import.meta.url),
  "utf8",
);
const html = readFileSync(
  new URL("./bootstrap/index.html", import.meta.url),
  "utf8",
).replace(
  "<!-- opening-status -->",
  '<p id="opening-status" hidden>Opening Atlas</p>',
);

const target = "http://127.0.0.1:4732/search";

async function fixture({ trace = true } = {}) {
  const { window } = new JSDOM(html);
  const listeners = new Map();
  const calls = [];
  const navigations = [];
  const post = (update, { generation = 4, operation = 1 } = {}) =>
    listeners.get("atlas-bootstrap-job")({
      payload: { generation, operation, update },
    });
  window.__TAURI__ = {
    event: { listen: async (name, listener) => listeners.set(name, listener) },
    window: { getCurrentWindow: () => ({ label: "atlas-primary" }) },
    core: {
      invoke(command, args) {
        return new Promise((resolve, reject) =>
          calls.push({ command, args, resolve, reject }),
        );
      },
    },
  };
  window.__atlasStartupTrace = trace;
  runInNewContext(script, {
    window,
    document: window.document,
    location: { replace: (value) => navigations.push(value) },
    console: { debug() {}, warn() {} },
    requestAnimationFrame: (resolve) => resolve(),
    setTimeout,
    clearTimeout,
    scheduleOpeningStatus() {},
  });
  await setImmediate();
  function take(command) {
    const index = calls.findIndex((call) => call.command === command);
    assert.notEqual(index, -1, `Missing ${command}`);
    return calls.splice(index, 1)[0];
  }
  return {
    window,
    post,
    listeners,
    calls,
    take,
    navigations,
    close: () => window.close(),
  };
}

test("armed navigation waits for acceptance, terminal work and diagnostic IPC", async () => {
  for (const traceFirst of [false, true]) {
    const f = await fixture();
    try {
      f.take("inspect").resolve({
        generation: 4,
        probe: { status: "needs_setup" },
      });
      await setImmediate();
      f.window.document
        .getElementById("terminal-form")
        .dispatchEvent(new f.window.Event("submit", { cancelable: true }));
      f.window.document.getElementById("primary").click();
      const terminal = f.take("enable_cli");
      const prepare = f.take("prepare");
      assert.equal(prepare.args.generation, 4);
      assert.equal(prepare.args.operation, 1);
      f.post({ type: "navigate", value: target });
      await setImmediate();
      assert.deepEqual(f.navigations, []);
      prepare.resolve();
      await setImmediate();
      const trace = f.take("desktop_startup_trace");
      assert.equal(trace.args.entry.source, "admission-reply-observed");
      const finishTerminal = () => terminal.resolve("/disposable/atlas");
      const finishTrace = () => trace.resolve();
      const [first, last] = traceFirst
        ? [finishTrace, finishTerminal]
        : [finishTerminal, finishTrace];
      first();
      await setImmediate();
      assert.deepEqual(f.navigations, []);
      // Unrelated startup events must not orphan the scoped operation.
      f.listeners.get("atlas-error")({
        payload: "An unrelated menu action failed.",
      });
      f.post({ type: "navigate", value: target });
      last();
      await setImmediate();
      assert.deepEqual(f.navigations, [target]);
    } finally {
      f.close();
    }
  }
});

test("setup shows completed work while the native progress bar is indeterminate", async () => {
  const f = await fixture({ trace: false });
  try {
    f.take("inspect").resolve({
      generation: 4,
      probe: { status: "needs_setup" },
    });
    await setImmediate();
    const doc = f.window.document;
    doc.getElementById("primary").click();
    f.take("prepare").resolve();
    await setImmediate();

    f.post({
      type: "progress",
      value: {
        message: "Checking cached Foundry source files",
        current: 42,
        total: null,
        unit: "files",
      },
    });
    const bar = doc.getElementById("progress");
    const count = doc.getElementById("count");
    assert.equal(
      doc.getElementById("phase").textContent,
      "Checking cached Foundry source files",
    );
    assert.equal(bar.hasAttribute("value"), false);
    assert.equal(count.hidden, false);
    assert.equal(count.textContent, "42 files completed");

    f.post({
      type: "progress",
      value: { current: 5, total: 20, unit: "passages" },
    });
    assert.equal(bar.value, 5);
    assert.equal(bar.max, 20);
    assert.equal(count.textContent, "5 of 20 passages");
  } finally {
    f.close();
  }
});

test("an expired handoff restores Retry and ignores later navigation for the old attempt", async () => {
  const f = await fixture();
  try {
    f.take("inspect").resolve({ generation: 4, probe: { status: "ready" } });
    await setImmediate();
    f.take("launch").resolve();
    await setImmediate();
    const trace = f.take("desktop_startup_trace");
    f.post({ type: "navigate", value: target });
    f.post({ type: "retry" });
    trace.resolve();
    await setImmediate();
    f.take("inspect").resolve({
      generation: 4,
      probe: { status: "ready" },
      opening_error: "The startup page did not open the verified Atlas view.",
    });
    await setImmediate();
    f.post({ type: "navigate", value: target });
    await setImmediate();
    assert.deepEqual(f.navigations, []);
    assert.equal(
      f.window.document.getElementById("primary").textContent,
      "Retry opening Atlas",
    );
  } finally {
    f.close();
  }
});

test("a Retry buffered with the handoff wins when admission settles", async () => {
  const f = await fixture({ trace: false });
  try {
    f.take("inspect").resolve({ generation: 4, probe: { status: "ready" } });
    await setImmediate();
    f.post({ type: "navigate", value: target });
    f.post({ type: "retry" });
    f.take("launch").resolve();
    await setImmediate();
    f.take("inspect").resolve({
      generation: 4,
      probe: { status: "ready" },
      opening_error: "The startup page changed.",
    });
    await setImmediate();
    assert.deepEqual(f.navigations, []);
    assert.equal(
      f.window.document.getElementById("primary").textContent,
      "Retry opening Atlas",
    );
  } finally {
    f.close();
  }
});

test("the opening cover follows the resolved product scheme over the native fallback", () => {
  for (const saved of ["dark", "light"]) {
    const { window } = new JSDOM("", { url: target });
    try {
      const { document } = window;
      const prepaint = readFileSync(
        new URL("./src-tauri/src/tab_links.js", import.meta.url),
        "utf8",
      );
      const cover = readFileSync(
        new URL("./bootstrap/opening-handoff.js", import.meta.url),
        "utf8",
      ).replace(
        "/* status markup */ null",
        JSON.stringify("<p hidden>Opening Atlas</p>"),
      );
      window.localStorage.setItem("atlas-ui-color-scheme", saved);
      window.__atlasOpeningDark = saved === "light";
      window.__atlasPrimaryOpening = true;
      runInNewContext(`${prepaint}\n${cover}`, {
        window,
        document,
        location: window.location,
        navigator: { platform: "MacIntel" },
        localStorage: window.localStorage,
        sessionStorage: window.sessionStorage,
        performance: { getEntriesByType: () => [] },
        MutationObserver: window.MutationObserver,
        scheduleOpeningStatus() {},
        clearTimeout,
      });
      assert.equal(
        document.getElementById("atlas-opening-cover").style.colorScheme,
        saved,
      );
    } finally {
      window.close();
    }
  }
});

test("product links targeting another tab open in front and modified clicks stay in the background", () => {
  const { window } = new JSDOM("", { url: target });
  try {
    const { document } = window;
    const listeners = new Map();
    const calls = [];
    window.addEventListener = (name, listener) => listeners.set(name, listener);
    window.__TAURI_INTERNALS__ = {
      invoke: async (command, args) => calls.push([command, args.url, args.foreground]),
    };
    const bridge = readFileSync(
      new URL("./src-tauri/src/tab_links.js", import.meta.url), "utf8",
    );
    runInNewContext(bridge, {
      window,
      document,
      location: window.location,
      localStorage: window.localStorage,
      matchMedia: () => ({ matches: false }),
      navigator: { platform: "MacIntel" },
      HTMLAnchorElement: window.HTMLAnchorElement,
    });
    const anchor = document.createElement("a");
    anchor.href = "/lists/archived-plans";
    const click = (metaKey = false) => {
      let prevented = false;
      listeners.get("click")({
        isTrusted: true,
        button: 0,
        metaKey,
        composedPath: () => [anchor],
        preventDefault() { prevented = true; },
        stopImmediatePropagation() {},
      });
      return prevented;
    };
    assert.equal(click(), false);
    anchor.target = "_blank";
    assert.equal(click(), true);
    assert.equal(click(true), true);
    const href = anchor.href;
    anchor.href = "https://example.com/";
    assert.equal(click(), false);
    assert.deepEqual(calls, [
      ["desktop_tab_link", href, true],
      ["desktop_tab_link", href, false],
    ]);
  } finally {
    window.close();
  }
});

for (const [name, pending, label, expected] of [
  ["missing selected data", null, "Open my original workspace",
    { kind: "open_original", revision: null, review: "review-token" }],
  ["interrupted channel switch", { revision: "11", role: "original", previous_installed: true },
    "Resume my previous workspace", { kind: "resume_previous", revision: "11" }],
  ["missing previous build", { revision: "12", role: "separate", previous_installed: false },
    "Open my separate workspace", { kind: "open_selected", revision: "12" }],
]) {
  test(`${name} displays selection recovery instead of leaving the opening screen`, async () => {
    const f = await fixture({ trace: false });
    try {
      f.take("inspect").resolve({
        generation: 4,
        probe: { status: "recovery_required" },
        selection_error: "The selected data cannot be opened.",
        workspace_recovery: pending,
        original_review: pending ? null : "review-token",
      });
      await setImmediate();
      const doc = f.window.document;
      assert.ok(doc.getElementById("workspace")?.isConnected);
      assert.equal(doc.getElementById("opening-status").hidden, true);
      assert.equal(doc.getElementById("heading").textContent, "Choose a workspace");
      const button = doc.getElementById("primary");
      assert.equal(button.hidden, false);
      assert.equal(button.textContent, label);
      if (pending?.role === "separate") {
        assert.equal(doc.getElementById("secondary").textContent, "Open my original workspace");
      }
      button.click();
      const { args } = f.take("recover_workspace");
      assert.equal(args.generation, 4);
      assert.deepEqual(JSON.parse(JSON.stringify(args.action)), expected);
    } finally {
      f.close();
    }
  });
}

test("an unreadable selection offers another inspection without authorizing recovery", async () => {
  const f = await fixture({ trace: false });
  try {
    f.take("inspect").resolve({
      generation: 4,
      probe: { status: "recovery_required" },
      selection_error: "The selection could not be read.",
    });
    await setImmediate();
    const button = f.window.document.getElementById("primary");
    assert.equal(button.textContent, "Try again");
    button.click();
    f.take("inspect");
    assert.ok(!f.calls.some(({ command }) => command === "recover_workspace"));
  } finally {
    f.close();
  }
});

test("terminal access is requested from the menu and does not hide workspace setup", async () => {
  const f = await fixture({ trace: false });
  try {
    f.take("inspect").resolve({ generation: 4, probe: { status: "needs_setup" } });
    await setImmediate();
    const doc = f.window.document;
    assert.equal(doc.getElementById("terminal").hidden, true);
    f.listeners.get("atlas-terminal-access")();
    assert.equal(doc.getElementById("terminal").hidden, false);
    assert.equal(doc.getElementById("terminal").open, true);
    assert.equal(doc.getElementById("primary").textContent, "Set up Atlas");
    assert.equal(doc.activeElement.id, "bin");
  } finally {
    f.close();
  }
});

test("a busy workspace upgrade shows the remedy and retries preparation", async () => {
  const f = await fixture({ trace: false });
  try {
    f.take("inspect").resolve({ generation: 4, probe: { status: "upgrade_required" } });
    await setImmediate();
    const doc = f.window.document;
    const primary = doc.getElementById("primary");
    primary.click();
    f.take("prepare").resolve();
    await setImmediate();
    f.post({ type: "failed", value: { code: "workspace_upgrade_busy" } });
    assert.equal(doc.getElementById("heading").textContent, "Your Atlas data is in use");
    assert.match(doc.getElementById("description").textContent, /another Atlas window is open, quit Atlas there/);
    assert.match(doc.getElementById("description").textContent, /atlas web in a terminal, stop it with Ctrl\+C/);
    assert.equal(primary.textContent, "Retry upgrade");
    primary.click();
    assert.equal(f.take("prepare").args.operation, 2);
  } finally {
    f.close();
  }
});

test("generated setup and opening cover share both authored palettes", async () => {
  await import("./prepare-bootstrap.mjs");
  const read = (name) => readFileSync(
    new URL(`./.generated/bootstrap/${name}`, import.meta.url), "utf8",
  );
  const branding = read("branding.css");
  const handoff = read("opening-handoff.js");
  const setup = read("setup.css");
  const opening = read("opening.css");
  const { atlasPalettes } = await import("../web/atlas-ui/src/shared/theme/themeDefinitions.ts");
  const native = readFileSync(new URL("./src-tauri/src/appearance.rs", import.meta.url), "utf8");
  const tab = readFileSync(new URL("./src-tauri/src/tab_links.js", import.meta.url), "utf8");
  const { window } = new JSDOM(`<style>${branding}</style>`);
  const rules = [...window.document.styleSheets[0].cssRules];
  const dark = rules.find((rule) => rule.conditionText === "(prefers-color-scheme: dark)");
  const root = (rules) => [...rules].find((rule) => rule.selectorText === ":root").style;
  const colors = { light: root(rules), dark: root(dark.cssRules) };
  window.close();
  for (const scheme of ["light", "dark"]) {
    const { background, action, focus, control, brand } = atlasPalettes[scheme];
    const check = (name, expected) =>
      assert.equal(colors[scheme].getPropertyValue(name).trim(), expected, `${scheme} ${name}`);
    const rgb = background.slice(1).match(/../g).map(channel => parseInt(channel, 16));
    assert.ok(native.includes(`Color(${rgb.join(", ")}, 255)`));
    assert.ok(tab.includes(background.toLowerCase()));
    assert.ok(opening.includes(background.toLowerCase()));
    check("--brand-text", brand.text);
    for (const [role, color] of Object.entries({
      primary: action.fill, "on-primary": action.text, "primary-border": action.border, focus,
      "primary-hover": action.hover, "primary-active": action.pressed, progress: control.accent,
    })) {
      check(`--setup-${role}`, color);
      assert.ok(setup.includes(`var(--setup-${role})`));
    }
    const declaration = `--opening-accent: ${control.accent};`;
    check("--opening-accent", control.accent);
    assert.ok(handoff.includes(declaration));
  }
  assert.ok(opening.includes("var(--opening-accent)"));
  assert.doesNotMatch(branding, /: undefined;/);
});
