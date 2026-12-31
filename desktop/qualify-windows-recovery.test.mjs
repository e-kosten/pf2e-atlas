import assert from "node:assert/strict";
import { EventEmitter } from "node:events";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { checkList, encodeSelection, interruptedSwitch, observeRetry, parseSelection, runScenarios } from "./qualify-windows-recovery.mjs";

const plan = { stable: "99.0.0", recoveryVersion: "99.2.0", commit: "a".repeat(40),
  nightly: "99.1.0-nightly.20261231000000.gaaaaaaaaaaaa" };
const config = { format: 2, revision: 0, active: "original", returning: null, pending: null };
const admission = { role: "original", key: "original-key", workspace: "fixture.sqlite", schema: 60,
  file_id: [37, 18446744073709551615n] };

test("each interruption selects Separate while preserving the exact Original admission", () => {
  const stable = { version: plan.stable, tag: "release/v99.0.0", commit: plan.commit };
  const target = interruptedSwitch("missing-target", plan, config, admission);
  const previous = interruptedSwitch("missing-previous", plan, config, admission);
  assert.deepEqual(target.pending.before, stable);
  assert.deepEqual(previous.pending.target, stable);
  assert.deepEqual(target.pending.target, previous.pending.before);
  assert.equal(target.pending.returning_to_stable, false);
  assert.equal(previous.pending.returning_to_stable, true);
  for (const selection of [target, previous]) {
    assert.equal(selection.active, "separate");
    assert.equal(selection.pending.previous_resumed, false);
    const encoded = encodeSelection(selection);
    assert.match(encoded, /"file_id":\[37,18446744073709551615\]/);
    assert.deepEqual(parseSelection(encoded), selection);
  }
});

test("rejects an identical replacement, a mismatched role or a pending selection", () => {
  const seed = (build, cfg, info) => interruptedSwitch("missing-previous", build, cfg, info);
  assert.throws(() => seed({ ...plan, recoveryVersion: plan.stable }, config, admission));
  assert.throws(() => seed(plan, config, { ...admission, role: "separate" }));
  assert.throws(() => seed(plan, { ...config, pending: {} }, admission));
});

test("only an exact 404 during the retry counts", () => {
  const server = new EventEmitter();
  const tag = interruptedSwitch("missing-target", plan, config, admission).pending.target.tag;
  const path = "/releases/download/" + tag + "/atlas-desktop-update.json";
  function reply(url, statusCode) {
    const response = Object.assign(new EventEmitter(), { statusCode });
    server.emit("request", { method: "GET", url }, response);
    response.emit("finish");
  }
  reply(path, 404);
  const stale = observeRetry(server);
  reply(path + ".sig", 404);
  assert.throws(stale, /fresh 404/);
  const available = observeRetry(server);
  reply(path, 200);
  assert.throws(available, /fresh 404/);
  const exact = observeRetry(server);
  reply(path, 404);
  assert.deepEqual(exact(), { source: "app", path, status: 404 });
  assert.equal(server.listenerCount("request"), 0);
});

test("saved work in the wrong workspace or with a changed item is detected", () => {
  const lists = [{ slug: "separate-only" }];
  const view = { list: { list_key: "separate-key" }, items: [{ record_key: "actions:bbbbbbbbbbbbbbbb" }] };
  const cli = ([, action]) => action === "ls" ? { lists } : view;
  assert.equal(checkList(cli, "separate"), "separate-key");
  assert.throws(() => checkList(cli, "original"));
  lists.push({ slug: "handoff" });
  assert.throws(() => checkList(cli, "separate"));
  lists.pop();
  view.items[0].record_key = "actions:aaaaaaaaaaaaaaaa";
  assert.throws(() => checkList(cli, "separate"));
});

test("the result requires all seven completed cases and their recovery evidence", async (t) => {
  const root = mkdtempSync(join(tmpdir(), "atlas-recovery-test-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const expected = ["predecessor", "normal", "identity", "ledger", "late-lock", "missing-target", "missing-previous"];
  const seen = [];
  const record = (mode) => seen.push(mode);
  await assert.rejects(runScenarios(record, root), /retry-failed\.png/);
  assert.deepEqual(seen, expected.slice(0, 6));
  for (const mode of expected.slice(5)) {
    const dir = join(root, mode);
    mkdirSync(dir);
    const retry = mode === "missing-target";
    const before = { original: { archive: "original" }, separate: { archive: "separate" } };
    for (const image of retry ? ["retry-failed", "cancelled", "review"] : ["choice", "recovered", "restarted"]) {
      writeFileSync(join(dir, image + ".png"), "fixture");
    }
    writeFileSync(join(dir, "recovery.json"), JSON.stringify({ mode, before, after: before, active: "separate",
      pending: null, missing: { status: 404, source: retry ? "app" : "fixture" } }));
  }
  seen.length = 0;
  assert.deepEqual(await runScenarios(record, root), expected);
  assert.deepEqual(seen, expected);
  await assert.rejects(runScenarios((mode) => { if (mode === "missing-previous") throw Error("refused"); }, root), /refused/);
});
