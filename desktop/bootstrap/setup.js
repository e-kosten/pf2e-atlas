const { invoke: nativeInvoke } = window.__TAURI__.core;
const pending = new Set();

function track(promise) {
  pending.add(promise);
  const settled = () => pending.delete(promise);
  promise.then(settled, settled);
  return promise;
}

function invoke(command, args) {
  return track(nativeInvoke(command, args));
}
const { listen } = window.__TAURI__.event;
const startupTarget = {
  kind: "WebviewWindow",
  label: window.__TAURI__.window.getCurrentWindow().label,
};
const workspaceTemplate = document.getElementById("workspace-template");
const workspaceContent = workspaceTemplate.content.cloneNode(true);
const ui = Object.fromEntries(
  [
    "opening-status",
    "workspace",
    "heading",
    "description",
    "activity",
    "progress",
    "phase",
    "count",
    "primary",
    "secondary",
    "diagnostic",
    "details",
    "result",
    "cancel",
    "bin",
    "terminal",
    "terminal-form",
    "terminal-result",
  ].map((id) => [
    id,
    document.getElementById(id) ?? workspaceContent.getElementById(id),
  ]),
);
let busy = false;
let cancelled = false;
let handingOff = false;
let navigating = false;
let inspection = 0;
let generation;
let nextOperation = 0;
let active;
let openingTimer;
const openingStarted = window.__atlasOpeningStarted ?? Date.now();

function showOpening() {
  ui.workspace.remove();
  if (openingTimer !== undefined || !ui["opening-status"].hidden) return;
  openingTimer = scheduleOpeningStatus(ui["opening-status"], openingStarted);
}

function showWorkspace() {
  clearTimeout(openingTimer);
  openingTimer = undefined;
  ui["opening-status"].hidden = true;
  workspaceTemplate.before(ui.workspace);
}

showOpening();

function showTerminal() {
  if (window.location.origin === "http://tauri.localhost" || navigating || handingOff) return;
  ui.terminal.hidden = false;
  ui.terminal.open = true;
  if (ui.workspace.isConnected) ui.bin.focus();
}

function action(button, title, handler) {
  button.hidden = !title;
  button.disabled = busy;
  button.textContent = title || "";
  button.onclick = handler || null;
}

function status(heading, description) {
  ui.heading.textContent = heading;
  ui.description.textContent = description;
  ui.description.hidden = !description;
}

function trace(source, error, force = false) {
  if (!window.__atlasStartupTrace) return;
  const entry = {
    source,
    operation: active?.id,
    navigating,
    busy,
    handingOff,
    message: error?.message || String(error),
    ...(typeof error?.code === "string" ? { code: error.code } : {}),
  };
  // Keep a Web Inspector copy if the document loses IPC while navigating.
  console.debug("[atlas-startup]", entry);
  if (force || !handingOff) {
    void invoke("desktop_startup_trace", { entry }).catch(() => {});
  }
}

if (window.__atlasStartupTrace) {
  const warn = console.warn.bind(console);
  let reportedFallback = false;
  console.warn = (message, ...args) => {
    warn(message, ...args);
    if (
      !reportedFallback &&
      typeof message === "string" &&
      message.startsWith("IPC custom protocol failed")
    ) {
      reportedFallback = true;
      trace("tauri-ipc-fallback", args[0]);
    }
  };
}

function failure(error, source) {
  trace(source, error);
  // The native host owns recovery after it starts replacing this document.
  // A late IPC rejection or event must not repaint setup over the handoff.
  if (navigating) return;
  inspection++;
  showWorkspace();
  busy = false;
  handingOff = false;
  active = undefined;
  ui.activity.hidden = true;
  ui.diagnostic.hidden = false;
  ui.details.textContent = error?.message || String(error);
  if (error?.code === "workspace_upgrade_busy") {
    ui.diagnostic.hidden = true;
    status(
      "Your Atlas data is in use",
      "If another Atlas window is open, quit Atlas there. If you’re running atlas web in a terminal, stop it with Ctrl+C.",
    );
    action(ui.primary, "Retry upgrade", () => work("Updating workspace", "", "prepare"));
    action(ui.secondary);
    return;
  }
  if (error?.code === "embedding_seed_unavailable") {
    status(
      "Precomputed embeddings are unavailable",
      "Try the download again, or generate embeddings on this computer. A local build can take an hour or more.",
    );
    action(ui.primary, "Retry download", () =>
      work("Preparing Atlas", "Retrying the download.", "prepare"),
    );
    action(ui.secondary, "Build embeddings locally", () =>
      work(
        "Preparing Atlas",
        "Generating missing embeddings on this computer.",
        "prepare",
        {
          buildEmbeddingsLocally: true,
        },
      ),
    );
    return;
  }
  status(
    "Atlas needs your attention",
    "Try again, or check the details for the next step.",
  );
  action(ui.primary, "Check workspace", () => refresh(false));
  action(ui.secondary);
}

async function work(heading, description, command, args) {
  if (busy || handingOff || generation === undefined) return;
  busy = true;
  const job = { id: ++nextOperation, generation, accepted: false, updates: [] };
  active = job;
  inspection++;
  if (command === "launch") showOpening();
  else showWorkspace();
  ui.diagnostic.hidden = true;
  ui.result.hidden = true;
  action(ui.primary);
  action(ui.secondary);
  status(heading, description);
  ui.phase.textContent = "";
  ui.count.hidden = true;
  ui.progress.removeAttribute("value");
  ui.activity.hidden = false;
  ui.cancel.hidden = command !== "prepare";
  ui.cancel.disabled = true;
  cancelled = false;
  ui.cancel.onclick = () => {
    if (handingOff || active !== job || !job.accepted) return;
    cancelled = true;
    ui.cancel.disabled = true;
    void invoke("cancel_setup", { generation, operation: job.id }).catch(
      (error) => trace("invoke:cancel_setup", error),
    );
  };
  try {
    await invoke(command, { ...args, generation, operation: job.id });
  } catch (error) {
    failure(error, `invoke:${command}`);
    return;
  }
  if (active !== job) return;
  job.accepted = true;
  trace("admission-reply-observed", command, true);
  for (const update of job.updates.splice(0)) receiveUpdate(job, update);
}

async function navigate(job, target) {
  if (job.navigating) return;
  job.navigating = true;
  // A matching Retry can already be queued behind this handoff.
  await Promise.resolve();
  if (active !== job) return;
  ui.cancel.hidden = true;
  const hadSetup = ui.workspace.isConnected;
  showOpening();
  if (hadSetup) {
    await Promise.race([
      new Promise((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(resolve)),
      ),
      new Promise((resolve) => setTimeout(resolve, 200)),
    ]);
  }
  while (active === job && pending.size) await Promise.allSettled([...pending]);
  if (active !== job) return;
  navigating = true;
  location.replace(target);
}

function receiveUpdate(job, { type, value }) {
  if (active !== job) return;
  switch (type) {
    case "progress":
      if (!handingOff) showProgress(value);
      break;
    case "navigate":
      handingOff = true;
      void navigate(job, value);
      break;
    case "completed":
      active = undefined;
      busy = false;
      ui.activity.hidden = true;
      void refresh(false).then(() => {
        if (value && !busy) {
          ui.result.textContent = value;
          ui.result.hidden = false;
        }
      });
      break;
    case "failed":
      failure(value, "bootstrap-job");
      break;
    case "retry":
      retryOpening();
      break;
  }
}

function retryOpening() {
  active = undefined;
  navigating = false;
  handingOff = false;
  busy = false;
  void refresh(false);
}

const launch = () =>
  work("Opening Atlas", "Connecting to the local Atlas workspace.", "launch");

function show(inspection, auto) {
  generation = inspection.generation;
  const { probe, running, recovery, opening_error: openingError } = inspection;
  ui.diagnostic.hidden = true;
  action(ui.primary);
  action(ui.secondary);
  const recoverWorkspace = async (action) => {
    try {
      await invoke("recover_workspace", { generation, action });
      await refresh(true);
    } catch (error) {
      failure(error, "workspace-selection");
    }
  };
  const pending = inspection.workspace_recovery;
  const revision = pending?.revision ?? null;
  const original = () => recoverWorkspace({ kind: "open_original", revision, review: inspection.original_review });
  const selected = () => recoverWorkspace({ kind: "open_selected", revision });
  const selectedLabel = pending?.role === "separate"
    ? "Open my separate workspace"
    : "Open my original workspace";
  if (inspection.terminal_requested) showTerminal();
  if (inspection.selection_error) {
    showWorkspace();
    if (inspection.terminal_requested) ui.bin.focus();
    status("Choose a workspace", inspection.selection_error);
    if (pending?.previous_installed) {
      action(ui.primary, "Resume my previous workspace", () =>
        recoverWorkspace({ kind: "resume_previous", revision }));
    } else if (pending) {
      action(ui.primary, selectedLabel, selected);
      if (pending.role === "separate") action(ui.secondary, "Open my original workspace", original);
    } else if (inspection.original_review) {
      action(ui.primary, "Open my original workspace", original);
    } else {
      action(ui.primary, "Try again", () => refresh(false));
    }
    return;
  }
  const setup = (heading, copy) => () => work(heading, copy, "prepare");
  const usable = probe.status === "ready" || probe.status === "browsable";
  if (usable && openingError) {
    failure(openingError, "persisted-retry");
    status(
      "Atlas couldn’t open",
      "Your workspace is ready. Try opening Atlas again.",
    );
    action(ui.primary, "Retry opening Atlas", launch);
    return;
  }
  if (usable && !running && !recovery && auto && ui.terminal.hidden) {
    void launch();
    return;
  }
  showWorkspace();
  if (inspection.terminal_requested) ui.bin.focus();
  if (pending && !pending.previous_installed && !running) {
    action(ui.secondary, selectedLabel, selected);
  }
  switch (probe.status) {
    case "ready":
    case "browsable": {
      const browsable = probe.status === "browsable";
      status(
        recovery ? "Reconnect to Atlas" : "Your workspace is ready",
        recovery
          ? "The local service stopped. Reconnect to open a fresh window. Existing windows stay open."
          : browsable
            ? "Your reference data is available. Prepare the search model to use semantic search."
            : "",
      );
      action(ui.primary, recovery ? "Reconnect" : "Open Atlas", launch);
      action(
        ui.secondary,
        browsable ? "Prepare semantic search" : null,
        setup(
          "Updating Atlas",
          "Preparing reference data and the search model.",
        ),
      );
      break;
    }
    case "needs_setup":
      status(
        "Set up Atlas",
        "Download Pathfinder reference data and prepare search on this computer.",
      );
      action(
        ui.primary,
        "Set up Atlas",
        setup(
          "Setting up Atlas",
          "",
        ),
      );
      break;
    case "upgrade_required":
      status(
        "Update your workspace",
        "Atlas will back up your saved work before upgrading.",
      );
      action(
        ui.primary,
        "Update workspace",
        setup(
          "Updating your workspace",
          "",
        ),
      );
      break;
    case "busy":
      status("Workspace in use", probe.message);
      action(ui.primary, "Check again", () => refresh(true));
      break;
    case "recovery_required":
      status(
        "Resume Atlas setup",
        "Atlas found an interrupted workspace operation. Run setup again to continue.",
      );
      action(
        ui.primary,
        "Resume setup",
        setup("Recovering Atlas", "Checking the existing workspace."),
      );
      break;
    default:
      failure(probe.message, `probe:${probe.status}`);
  }
}

async function refresh(auto) {
  if (busy || handingOff) return;
  const request = ++inspection;
  try {
    const result = await invoke("inspect");
    if (request === inspection) show(result, auto);
  } catch (error) {
    if (request === inspection) failure(error, "invoke:inspect");
    else trace("stale-invoke:inspect", error);
  }
}

function showProgress(payload) {
  if (!cancelled && active?.accepted) ui.cancel.disabled = false;
  ui.phase.textContent = payload.message || "Preparing Atlas.";
  const counted = Number.isFinite(payload.current);
  const hasTotal =
    counted && Number.isFinite(payload.total) && payload.total > 0;
  if (hasTotal) {
    ui.progress.max = payload.total;
    ui.progress.value = payload.current;
  } else {
    ui.progress.removeAttribute("value");
  }
  ui.count.hidden = !counted || !payload.unit;
  if (!ui.count.hidden) {
    const current = payload.current.toLocaleString();
    ui.count.textContent = hasTotal
      ? `${current} of ${payload.total.toLocaleString()} ${payload.unit}`
      : `${current} ${payload.unit} completed`;
  }
}

async function init() {
  await track(
    listen(
      "atlas-bootstrap-job",
      ({ payload }) => {
        const job = active;
        if (
          !job ||
          job.generation !== payload.generation ||
          job.id !== payload.operation
        )
          return;
        if (payload.update.type === "navigate") handingOff = true;
        if (!job.accepted) job.updates.push(payload.update);
        else receiveUpdate(job, payload.update);
      },
      { target: startupTarget },
    ),
  );
  await track(
    listen("atlas-error", ({ payload }) => {
      if (active) trace("native:atlas-error", payload);
      else failure(payload, "native:atlas-error");
    }),
  );
  await track(listen("atlas-terminal-access", () => {
    showTerminal();
    if (!ui.workspace.isConnected && !busy) void refresh(false);
  }));
  window.addEventListener("atlas-opening-retry", retryOpening);
  await track(listen("atlas-inspect", () => refresh(true)));
  ui["terminal-form"].onsubmit = async (event) => {
    event.preventDefault();
    if (handingOff || navigating) return;
    try {
      const path = await invoke("enable_cli", { directory: ui.bin.value });
      ui["terminal-result"].textContent =
        `Command linked at ${path}. In your terminal, run command -v atlas and compare the result with this path.`;
    } catch (error) {
      ui["terminal-result"].textContent = String(error);
    }
  };
  await refresh(true);
}

void init().catch((error) => failure(error, "bootstrap-init"));
