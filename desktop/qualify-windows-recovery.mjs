// Exercise installed recovery with format-2 pending switches, as used by 0.1.0.
// The workspace files themselves are created by this candidate's bundled CLI.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, realpathSync, statSync, writeFileSync } from "node:fs";
import { get } from "node:https";
import { join } from "node:path";
import { reviewNightly } from "./qualify-windows-update.mjs";

const expired = {
  version: "99.0.1-nightly.20250101000000.gbbbbbbbbbbbb",
  tag: "nightly/20250101000000.gbbbbbbbbbbbb",
  commit: "b".repeat(40),
};
const manifestPath = "/releases/download/" + expired.tag + "/atlas-desktop-update.json";
const screenshots = {
  "missing-target": ["retry-failed", "cancelled", "review"],
  "missing-previous": ["choice", "recovered", "restarted"],
};
const scenarios = ["predecessor", "normal", "identity", "ledger", "late-lock", ...Object.keys(screenshots)];

export async function runScenarios(runCase, root) {
  const completed = [];
  for (const mode of scenarios) {
    await runCase(mode);
    if (screenshots[mode]) {
      for (const name of screenshots[mode]) assert(statSync(join(root, mode, name + ".png")).size > 0);
      const report = JSON.parse(readFileSync(join(root, mode, "recovery.json"), "utf8"));
      assert.equal(report.mode, mode);
      assert.equal(report.active, "separate");
      assert.equal(report.pending, null);
      assert.equal(report.missing.status, 404);
      assert.equal(report.missing.source, mode === "missing-target" ? "app" : "fixture");
      assert(report.before.original.archive && report.before.separate.archive);
      assert.deepEqual(report.after, report.before);
    }
    completed.push(mode);
  }
  assert.equal(new Set(completed).size, 7);
  return completed;
}

// Windows file IDs in admission are u64. Never round them through a JS Number.
export function parseSelection(text) {
  return JSON.parse(text, (key, value, context) =>
    typeof value === "number" && !Number.isSafeInteger(value) ? BigInt(context.source) : value);
}
export function encodeSelection(value) {
  return JSON.stringify(value, (key, item) => typeof item === "bigint" ? JSON.rawJSON(item.toString()) : item);
}

export function interruptedSwitch(mode, plan, config, admission) {
  assert.equal(config.format, 2);
  assert.equal(config.pending, null);
  assert.equal(config.returning, null);
  assert.equal(admission.role, "original");
  assert(admission.key && admission.schema && admission.file_id?.length === 2);
  const stable = { version: plan.stable, tag: "release/v" + plan.stable, commit: plan.commit };
  assert.match(stable.commit, /^[0-9a-f]{40}$/);
  assert.notEqual(plan.nightly, expired.version);
  assert.notEqual(plan.stable, plan.recoveryVersion);
  const returning = mode === "missing-previous";
  assert(returning || mode === "missing-target");
  return {
    ...config, active: "separate",
    pending: {
      before: returning ? expired : stable,
      target: returning ? stable : expired,
      admission, returning_to_stable: returning, initialization_key: null, previous_resumed: false,
    },
  };
}

export function observeRetry(server) {
  const requests = [];
  function observe(request, response) {
    response.once("finish", () => {
      if (request.method === "GET" && request.url === manifestPath) requests.push(response.statusCode);
    });
  }
  server.prependListener("request", observe);
  return () => {
    server.off("request", observe);
    assert(requests.length && requests.every((status) => status === 404), "Expected a fresh 404 for the exact pending manifest");
    return { source: "app", path: manifestPath, status: 404 };
  };
}

// The replacement checks its own identity locally. Probe before app launch,
// separately from product requests, to confirm the old build is unavailable.
async function probeExpired(plan) {
  const status = await new Promise((resolve, reject) => {
    const request = get({
      hostname: "127.0.0.1", port: plan.port, path: manifestPath,
      ca: readFileSync(plan.tlsCert), agent: false, timeout: 15_000,
    }, (response) => {
      response.resume();
      resolve(response.statusCode);
    });
    request.on("error", reject);
    request.on("timeout", () => request.destroy(new Error("Missing-build probe timed out")));
  });
  assert.equal(status, 404);
  return { source: "fixture", path: manifestPath, status };
}

export function checkList(cli, role, index) {
  const args = index ? ["--index", index] : [];
  const slug = role === "original" ? "handoff" : "separate-only";
  const record = role === "original" ? "actions:aaaaaaaaaaaaaaaa" : "actions:bbbbbbbbbbbbbbbb";
  const { lists } = cli(["lists", "ls", "--json", ...args]);
  assert.deepEqual(lists.map((item) => item.slug), [slug]);
  const { list, items } = cli(["lists", "show", slug, "--json", ...args]);
  assert(list.list_key);
  assert.deepEqual(items.map((item) => item.record_key), [record]);
  return list.list_key;
}

function prepareWorkspaces({ home, caseRoot, original, command, cli, setup, windowsPath }) {
  const separate = join(home, "pf2e-atlas/separate-workspace.sqlite");
  const paths = { original, separate };
  const privateDir = join(caseRoot, "exports");
  assert.equal(windowsPath(realpathSync(home)), windowsPath(join(caseRoot, "home")));
  assert.equal(windowsPath(realpathSync(original)), windowsPath(original));
  mkdirSync(privateDir);
  const probe = (intent) => {
    const answer = parseSelection(command(["desktop-probe"], encodeSelection({ protocol: 2, intent }) + "\n"));
    assert.equal(answer.status, "ok");
    return answer.data;
  };
  const { config, workspaces } = probe({ operation: "inventory" });
  assert.deepEqual(workspaces.map(({ role }) => role).sort(), ["original", "separate"]);
  for (const { role, path, exists } of workspaces) {
    assert.equal(windowsPath(path), windowsPath(paths[role]));
    assert.equal(exists, role === "original");
  }
  assert.equal(cli([...setup, "--index", separate]).ready, true);
  assert.equal(windowsPath(realpathSync(separate)), windowsPath(separate));
  cli(["lists", "create", "Separate saved work", "--slug", "separate-only", "--record",
    "actions:bbbbbbbbbbbbbbbb", "--index", separate, "--json"]);
  const ledger = probe({ operation: "descriptor" }).migrationLedger;
  function inspect(role) {
    const info = probe({ operation: "transition", role, ledger, action: { kind: "inspect" } });
    assert.equal(info.role, role);
    assert.equal(windowsPath(info.workspace), windowsPath(paths[role]));
    assert(info.key);
    return info;
  }
  function snapshot(stage) {
    const result = {};
    for (const [role, index] of Object.entries(paths)) {
      const file = join(privateDir, stage + "-" + role + ".json");
      command(["workspace", "export", file, "--index", index]);
      result[role] = {
        workspace: inspect(role).key, list: checkList(cli, role, index),
        archive: createHash("sha256").update(readFileSync(file)).digest("hex"),
      };
    }
    assert.notEqual(result.original.workspace, result.separate.workspace);
    assert.notEqual(result.original.list, result.separate.list);
    return result;
  }
  return { config, probe, separate, snapshot, admission: inspect("original") };
}

async function releaseChannel(page) {
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await page.getByRole("link", { name: /Release channel/ }).click();
  return page.getByRole("main").filter({ has: page.getByRole("heading", { name: "Release channel", exact: true }) });
}

export async function qualifyMissingBuild(fixture) {
  const { mode, plan, server, caseRoot, selectionPath, nativePage, product, expect, log,
    windowsPath, payloadHashes, cli, replaceStable, launch, exit } = fixture;
  const { config, probe, separate, snapshot, admission } = prepareWorkspaces(fixture);
  const before = snapshot("before");
  const interrupted = interruptedSwitch(mode, plan, config, admission);
  const seeded = probe({ operation: "save", config: interrupted });
  assert.deepEqual(seeded, { ...interrupted, revision: config.revision + 1 });
  const selection = () => parseSelection(readFileSync(selectionPath, "utf8"));
  assert.deepEqual(selection(), seeded);
  const screenshot = (page, name) => page.screenshot({ path: join(caseRoot, name + ".png") });
  const replacing = mode === "missing-previous";
  const version = replacing ? plan.recoveryVersion : plan.stable;
  let missing;
  if (replacing) {
    missing = await probeExpired(plan);
    log("previous-manifest-absent", missing);
    replaceStable();
    assert.deepEqual(selection(), seeded);
  }
  const installed = payloadHashes();
  assert.equal(installed["atlas-desktop.exe"], replacing ? plan.recoveryHostSha256 : plan.oldHostSha256);
  assert.equal(installed["atlas.exe"], replacing ? plan.targetCliSha256 : plan.oldCliSha256);
  const activePath = windowsPath(separate);
  async function opened() {
    const page = await product(version);
    await expect(page.getByRole("button", { name: "Settings", exact: true })).toBeVisible();
    assert.equal(windowsPath(await page.evaluate(() => window.__ATLAS_DESKTOP_SETUP__.channel.workspace_path)), activePath);
    assert.equal(windowsPath(cli(["desktop-probe"]).workspace), activePath);
    assert.equal(checkList(cli, "separate"), before.separate.list);
    return page;
  }
  const first = launch("recovery");
  const button = (page, name) => page.getByRole("button", { name, exact: true });
  const action = replacing ? "Open my separate workspace" : "Resume my previous workspace";
  const chooser = await nativePage((page) => button(page, action).isVisible());
  await expect(chooser.getByRole("heading", { name: "Choose a workspace", exact: true })).toBeVisible();
  await expect(button(chooser, "Set up Atlas")).not.toBeVisible();
  if (replacing) {
    await expect(button(chooser, "Open my original workspace")).toBeVisible();
    await expect(button(chooser, "Resume my previous workspace")).not.toBeVisible();
    await screenshot(chooser, "choice");
  }
  assert.deepEqual(selection(), seeded);
  await button(chooser, action).click();
  const page = await opened();
  if (replacing) {
    await screenshot(page, "recovered");
  } else {
    const resumed = selection();
    assert.deepEqual(resumed, { ...seeded, revision: seeded.revision + 1,
      pending: { ...seeded.pending, previous_resumed: true } });
    const channel = await releaseChannel(page);
    const retry = button(channel, "Retry pending install");
    await expect(retry).toBeEnabled();
    const finish = observeRetry(server);
    await retry.click();
    await expect(channel.getByText(/couldn’t (retrieve|verify) this release’s update information/)).toBeVisible();
    missing = finish();
    log("pending-manifest-absent", missing);
    await expect(retry).toBeEnabled();
    assert.deepEqual(selection(), resumed);
    assert.deepEqual(payloadHashes(), installed);
    await screenshot(page, "retry-failed");
    await button(channel, "Cancel pending switch").click();
    await expect(button(channel, "Switch to Nightly…")).toBeVisible();
    await screenshot(page, "cancelled");
  }
  const recovered = selection();
  assert.deepEqual(recovered, { ...seeded, pending: null, revision: seeded.revision + (replacing ? 1 : 2) });
  await exit(first);
  assert.deepEqual(snapshot("recovered"), before);
  const second = launch("restart");
  const restarted = await opened();
  if (replacing) {
    await screenshot(restarted, "restarted");
  } else {
    const channel = await releaseChannel(restarted);
    await reviewNightly(channel, expect, false);
    await expect(channel.getByText("Atlas will install Nightly " + plan.nightly, { exact: false })).toBeVisible();
    await screenshot(restarted, "review");
  }
  await exit(second);
  assert.deepEqual(selection(), recovered);
  assert.deepEqual(payloadHashes(), installed);
  const after = snapshot("restarted");
  assert.deepEqual(after, before);
  const report = { mode, commit: plan.commit, installed: version, missing, before, after,
    active: recovered.active, pending: recovered.pending, revision: recovered.revision };
  writeFileSync(join(caseRoot, "recovery.json"), JSON.stringify(report, null, 2));
  log(mode + "-complete", report);
}
