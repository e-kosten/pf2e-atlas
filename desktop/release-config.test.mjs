import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { releaseConfig } from "./release-config.mjs";

const sha = "abcdef123456" + "0".repeat(28);

test("nightly, RC and stable tags map to numeric macOS versions", () => {
  for (const tag of ["v1.2.3-nightly.20261113000000.gabcdef123456", "v1.2.3-rc.1", "v1.2.3"]) {
    const config = releaseConfig(tag, sha, "12345678901", "/tmp");
    assert.equal(config.version, "1.2.3");
    assert.equal(config.bundle.macOS.bundleVersion, "12345678901");
    assert.equal(config.bundle.macOS.signingIdentity, "-");
  }
  assert.throws(() => releaseConfig("v1.2.3-nightly.20261113000000.g000000000000", sha, "1", "/tmp"), /does not match the source commit/);
  assert.throws(() => releaseConfig("v1.2.3", sha, "attempt.1", "/tmp"), /numeric build ID/);
});

test("the Windows installer template tracks the locked Tauri CLI", () => {
  const read = (file) => readFileSync(new URL(file, import.meta.url), "utf8");
  const version = JSON.parse(read("./package-lock.json")).packages["node_modules/@tauri-apps/cli"].version;
  assert.ok(read("./src-tauri/installer.nsi").startsWith("; Adapted from Tauri CLI " + version + "'s "));
});

test("background smoke refuses unsupported cases and unverified bundles before launch",
  { skip: process.platform !== "darwin" }, () => {
    const home = mkdtempSync(join(tmpdir(), "atlas-receipt-test-"));
    try {
      const bundle = join(home, "Test.app");
      const binaries = join(bundle, "Contents/MacOS");
      mkdirSync(binaries, { recursive: true });
      for (const name of ["atlas", "atlas-desktop"]) {
        writeFileSync(join(binaries, name), "#!/bin/sh\nprintf 'unexpected child launch'\n", { mode: 0o755 });
      }

      const script = (name, ...args) => spawnSync(process.execPath, [
        fileURLToPath(new URL(name, import.meta.url)), ...args,
      ], { encoding: "utf8" });
      const smoke = (scenario) => script("./smoke-macos.mjs", "--background", bundle, scenario);
      const missing = smoke("selector");
      assert.equal(missing.status, 1);
      assert.match(missing.stderr, /needs a verified debug bundle/);
      assert.equal(missing.stdout, "");

      const unsupportedBinary = script("./smoke-bundle-receipt.mjs", bundle);
      assert.equal(unsupportedBinary.status, 1);
      const receiptPath = `${bundle}.smoke.json`;
      assert.equal(existsSync(receiptPath), false);
      const host = spawnSync("/usr/bin/clang", ["-x", "c", "-o", join(binaries, "atlas-desktop"), "-"], {
        encoding: "utf8",
        input: [
          '__attribute__((used, section("__TEXT,__atlas_smoke")))',
          'static const char capability[25] = "atlas-background-smoke-v2";',
          'int main(void) { return 1; }',
        ].join("\n"),
      });
      assert.equal(host.status, 0, host.stderr);
      const receipt = script("./smoke-bundle-receipt.mjs", bundle);
      assert.equal(receipt.status, 0, receipt.stderr);
      const { executables } = JSON.parse(readFileSync(receiptPath, "utf8"));
      for (const name of ["atlas", "atlas-desktop"]) {
        assert.match(executables[name], /^[a-f0-9]{64}$/);
      }
      const unsupported = smoke("history");
      assert.equal(unsupported.status, 1);
      assert.match(unsupported.stderr, /unsupported background smoke scenario/);
      assert.equal(unsupported.stdout, "");

      writeFileSync(join(binaries, "atlas"), "#!/bin/sh\nexit 1\n");
      const stale = smoke("selector");
      assert.equal(stale.status, 1);
      assert.match(stale.stderr, /receipt does not match/);
      assert.equal(stale.stdout, "");
    } finally {
      rmSync(home, { recursive: true, force: true });
    }
  },
);
