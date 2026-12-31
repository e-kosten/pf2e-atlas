import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { requireSelectedJobs, requireSelectedSteps } from "./ci-results.mjs";

const names = [
  "web-bundle",
  "browser-fixture",
  "browsers",
  "rust",
  "windows",
  "atlas-dev",
  "web-ui",
  "desktop",
  "windows-desktop",
  "release-tools",
  "embedding",
  "workspace",
  "repository-tooling",
];
const flags = [
  "rust",
  "web",
  "source",
  "release",
  "research",
  "skill",
  "browser",
  "dev",
  "tooling",
  "embedding",
  "workspace",
  "windows",
  "audit",
  "corpus",
  "desktop",
  "windows-desktop",
];
const selected = (surfaces = flags, required = names) =>
  Object.fromEntries([
    [
      "changes",
      {
        result: "success",
        outputs: Object.fromEntries(
          flags.map((key) => [key, String(surfaces.includes(key))]),
        ),
      },
    ],
    ...names.map((name) => [
      name,
      { result: required.includes(name) ? "success" : "skipped" },
    ]),
  ]);

test("all selected surfaces must succeed, including every browser prerequisite", () => {
  requireSelectedJobs(selected());
  for (const name of ["changes", ...names]) {
    for (const result of ["failure", "cancelled", "skipped"]) {
      const jobs = selected();
      jobs[name].result = result;
      assert.throws(
        () => requireSelectedJobs(jobs),
        name === "changes" ? /selection/ : new RegExp(name),
        `${name}: ${result}`,
      );
    }
  }
});

function expectRequired(surfaces, required) {
  requireSelectedJobs(selected(surfaces, required));
  for (const name of required) {
    const jobs = selected(surfaces, required);
    jobs[name].result = "skipped";
    assert.throws(() => requireSelectedJobs(jobs), new RegExp(name));
  }
}

const browserJobs = ["web-bundle", "browser-fixture", "browsers"];

test("UI and browser-only changes keep real-app browser gates without full Rust", () => {
  expectRequired(["web", "browser"], [...browserJobs, "web-ui"]);
  expectRequired(["browser"], browserJobs);
});

test("tooling-only changes require native Windows cancellation without application gates", () => {
  expectRequired(["tooling"], ["windows", "repository-tooling"]);
});

test("core Rust changes require browser prerequisites, but CLI-only Rust does not", () => {
  expectRequired(["rust", "browser"], [...browserJobs, "rust"]);
  expectRequired(["rust"], ["web-bundle", "rust"]);
});

test("docs-only selection permits only skipped gates and rejects malformed flags", () => {
  const jobs = selected([], []);
  requireSelectedJobs(jobs);
  jobs.rust.result = "success";
  assert.throws(() => requireSelectedJobs(jobs), /rust/);
  jobs.rust.result = "skipped";
  delete jobs.changes.outputs.web;
  assert.throws(() => requireSelectedJobs(jobs), /web/);
});

test("the production CLI enforces the selected gate results", () => {
  const jobs = selected();
  const run = () =>
    spawnSync(
      process.execPath,
      [fileURLToPath(new URL("./ci-results.mjs", import.meta.url))],
      {
        env: { ...process.env, NEEDS_JSON: JSON.stringify(jobs) },
        encoding: "utf8",
      },
    );
  assert.equal(run().status, 0);
  jobs.browsers.result = "skipped";
  const failed = run();
  assert.equal(failed.status, 1);
  assert.match(failed.stderr, /browsers/);
});

test("single-job selections require exactly their own gate", () => {
  for (const [surface, job] of [
    ["dev", "atlas-dev"],
    ["audit", "repository-tooling"],
    ["corpus", "repository-tooling"],
    ["desktop", "desktop"],
    ["windows-desktop", "windows-desktop"],
    ["windows", "windows"],
  ]) {
    const jobs = selected([surface], [job]);
    requireSelectedJobs(jobs);
    for (const result of ["failure", "cancelled", "skipped"]) {
      jobs[job].result = result;
      assert.throws(() => requireSelectedJobs(jobs), new RegExp(job));
    }
  }
});

test("grouped checks must run exactly their selected steps", () => {
  for (const [name, ids, selection, chosen] of [
    [
      "repository-tooling",
      [
        "embedding-receipt",
        "audit",
        "skill",
        "research",
        "tooling",
        "corpus",
        "source-tests",
        "source-generate",
        "release",
      ],
      { audit: "true" },
      ["embedding-receipt", "audit"],
    ],
    [
      "windows",
      ["storage", "publication", "cancellation", "release"],
      { windows: "true", release: "true" },
      ["storage", "publication", "release"],
    ],
    [
      "windows",
      ["storage", "publication", "cancellation", "release"],
      { tooling: "true" },
      ["cancellation"],
    ],
  ]) {
    const steps = Object.fromEntries(
      ids.map((id) => [
        id,
        { outcome: chosen.includes(id) ? "success" : "skipped" },
      ]),
    );
    requireSelectedSteps(name, selection, steps);
    for (const id of ids.filter((step) => !chosen.includes(step))) {
      assert.throws(
        () =>
          requireSelectedSteps(name, selection, {
            ...steps,
            [id]: { outcome: "success" },
          }),
        new RegExp(id),
      );
    }
    for (const id of chosen) {
      for (const outcome of ["failure", "skipped", "cancelled", undefined]) {
        assert.throws(
          () =>
            requireSelectedSteps(name, selection, {
              ...steps,
              [id]: outcome ? { outcome } : undefined,
            }),
          new RegExp(id),
        );
      }
    }
  }
});
