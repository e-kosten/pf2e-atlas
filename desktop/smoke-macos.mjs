import { execFileSync, spawnSync } from "node:child_process";
import { randomUUID } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { setTimeout as delay } from "node:timers/promises";
import { readSmokeReceipt, verifySmokeBundle } from "./smoke-bundle-receipt.mjs";

if (process.platform !== "darwin") {
  throw new Error("Run the native smoke test in a macOS desktop session.");
}

const defaultBundle = fileURLToPath(
  new URL("../target/debug/bundle/macos/PF2e Atlas.app", import.meta.url),
);
const [first, ...rest] = process.argv.slice(2);
const presentation = first === "--background" ? "background" : "foreground";
const args = first === "--background" || first === "--foreground" ? rest : process.argv.slice(2);
const observe = presentation === "background" && args[0] === "--observe-window-order";
if (observe) args.shift();
const [bundleArgument, selected] = args;
const bundle = resolve(bundleArgument ?? defaultBundle);

const pin = JSON.parse(readFileSync(new URL("../dev-tools/source-contracts/source-pin.json", import.meta.url))).commit;
const modes = ["normal", "retry", "preflight", "reference", "selector", "links", "history"];
const backgroundModes = ["selector", "normal", "retry", "preflight", "reference"];
const supported = presentation === "background" ? backgroundModes : modes;
if (args.length > 2 || args.some((argument) => argument.startsWith("--"))) {
  throw new Error("Usage: node desktop/smoke-macos.mjs [--background [--observe-window-order]|--foreground] [bundle [scenario]]");
}
if (selected && !supported.includes(selected)) {
  throw new Error(`Unknown or unsupported ${presentation} smoke scenario: ${selected}`);
}
const receipt = presentation === "background" ? await readSmokeReceipt(bundle) : null;
const toolsDirectory = observe ? mkdtempSync(join(tmpdir(), "atlas-smoke-observer-")) : null;
try {
  const observer = toolsDirectory ? join(toolsDirectory, "observe") : null;
  if (observer) {
    execFileSync("/usr/bin/swiftc", [
      "-module-cache-path", join(toolsDirectory, "modules"),
      fileURLToPath(new URL("observe-smoke-window-order.swift", import.meta.url)),
      "-o", observer,
    ], { stdio: "inherit" });
  }
  for (const mode of selected ? [selected] : supported) {
    await run(mode, observer);
  }
} finally {
  if (toolsDirectory) rmSync(toolsDirectory, { recursive: true, force: true });
}

async function run(mode, observer) {
  const home = mkdtempSync(join(realpathSync(tmpdir()), "atlas-native-smoke-"));
  const source = mode === "reference"
    ? join(home, "Library/Caches/pf2e-atlas/pf2e", pin)
    : join(home, "source");
  const env = {
    ...process.env,
    HOME: home,
    PATH: "/nonexistent",
    ATLAS_PILOT_HOME: home,
    ATLAS_PILOT_SMOKE: mode,
  };

  // An inherited smoke mode must not change an explicitly foreground invocation.
  delete env.ATLAS_PILOT_SMOKE_PRESENTATION;
  let isolated;

  function writeFixture(path, value) {
    writeFileSync(join(source, path), JSON.stringify(value));
  }

  try {
    mkdirSync(join(source, "packs/actions"), { recursive: true });
    mkdirSync(join(source, "static/lang"), { recursive: true });
    writeFixture("module.json", {
      packs: [{ name: "actions", label: "Actions", type: "Item", path: "packs/actions" }],
    });
    writeFixture("static/lang/en.json", {});
    writeFixture("packs/actions/handoff.json", {
      _id: "aaaaaaaaaaaaaaaa",
      name: "Handoff Test Action",
      type: "action",
      system: {
        description: { value: "A fixture for the native setup handoff." },
        traits: { value: [] },
      },
    });
    if (receipt) {
      isolated = await isolateBundle(home, "background", receipt);
      env.ATLAS_PILOT_SMOKE_PRESENTATION = "background";
    }
    const caseBundle = isolated ?? bundle;
    if (mode === "reference" || mode === "selector" || mode === "links" || mode === "history") {
      const seeded = spawnSync(join(caseBundle, "Contents/MacOS/atlas"), [
        "setup", "--offline", "--no-embeddings", "--json",
        ...(mode !== "reference" ? ["--source", source] : []),
      ], { cwd: home, env, encoding: "utf8", timeout: 8_000 });
      if (seeded.status !== 0) {
        throw new Error(`Could not seed the reference refresh fixture: ${seeded.stdout}${seeded.stderr}`);
      }
      if (mode === "reference") writeFixture(".hold-reference", true);
    }
    process.stdout.write(`Atlas native smoke scenario: ${mode} (${presentation})\n`);
    const host = join(caseBundle, "Contents/MacOS/atlas-desktop");
    // Reference maintenance creates a second workspace and recreates Settings.
    const observerArgs = observer ? [host, mode === "reference" ? "4" : "2"] : [];
    const result = mode === "links" ? await runLinks(home, env) : spawnSync(observer ?? host, observerArgs, {
      cwd: home,
      env,
      encoding: "utf8",
      timeout: observer ? 23_000 : 15_000,
      killSignal: "SIGKILL",
    });
    process.stdout.write(result.stdout ?? "");
    process.stderr.write(result.stderr ?? "");
    if (result.error) throw result.error;
    if (result.status !== 0 || !result.stdout.includes("Atlas native smoke passed")) {
      throw new Error(`Native smoke did not pass for ${mode} (${presentation}). See the diagnostics above.`);
    }
    if (receipt && !result.stdout.split("\n")
      .includes(`Atlas native smoke presentation: background (${receipt.backgroundSmoke})`)) {
      throw new Error("The desktop app did not report background presentation.");
    }
  } finally {
    if (isolated) await waitForBundleExit(isolated);
    rmSync(home, { recursive: true, force: true });
  }
}

async function waitForBundleExit(isolated) {
  const binaries = new Set(["atlas", "atlas-desktop"].map((name) =>
    realpathSync(join(isolated, "Contents/MacOS", name))));
  const owned = () => execFileSync("/bin/ps", ["-ww", "-axo", "pid=,comm="], { encoding: "utf8" })
    .split("\n").flatMap((line) => {
      const match = /^\s*(\d+)\s+(.+)$/u.exec(line);
      if (!match || !/\/Contents\/MacOS\/atlas(?:-desktop)?$/u.test(match[2])) return [];
      try {
        return binaries.has(realpathSync(match[2])) ? [Number(match[1])] : [];
      } catch (error) {
        if (error.code !== "ENOENT") throw error;
        return [];
      }
    });
  // Allow ordinary lease shutdown, then stop an isolated host that outlived
  // its observer or a child that failed to notice the lease closing.
  for (let attempt = 0; attempt < 60; attempt += 1) {
    const pids = owned();
    if (pids.length === 0) return;
    const signal = attempt === 30 ? "SIGTERM" : attempt === 50 ? "SIGKILL" : null;
    if (signal) {
      for (const pid of pids) {
        try {
          process.kill(pid, signal);
        } catch (error) {
          if (error.code !== "ESRCH") throw error;
        }
      }
    }
    await delay(100);
  }
  throw new Error(`Smoke processes still use ${isolated}. The fixture was retained.`);
}

async function isolateBundle(home, purpose, receipt) {
  const isolated = join(home, purpose === "link" ? "Atlas Link Smoke.app" : "Atlas Smoke.app");
  const plist = join(isolated, "Contents/Info.plist");
  execFileSync("/usr/bin/ditto", [bundle, isolated]);
  if (receipt) await verifySmokeBundle(isolated, receipt);
  // Address only this app by path without registering another default handler for the scheme.
  execFileSync("/usr/libexec/PlistBuddy", [
    "-c", `Set :CFBundleIdentifier com.ekosten.pf2e-atlas.${purpose}-smoke-${randomUUID()}`,
    "-c", "Delete :CFBundleURLTypes",
    ...(purpose === "background" ? ["-c", "Add :LSUIElement bool true"] : []),
    plist,
  ]);
  execFileSync("/usr/bin/codesign", ["--force", "--sign", "-", isolated]);
  return isolated;
}

async function runLinks(home, env) {
  const isolated = await isolateBundle(home, "link");
  const pidPath = join(home, "link-smoke.pid");
  const stdout = join(home, "link-smoke.stdout");
  const stderr = join(home, "link-smoke.stderr");
  const result = spawnSync("/usr/bin/open", [
    "-W", "-n", "-a", isolated,
    "--stdout", stdout, "--stderr", stderr,
    ...["HOME", "PATH", "ATLAS_PILOT_HOME", "ATLAS_PILOT_SMOKE"]
      .flatMap((key) => ["--env", `${key}=${env[key]}`]),
    "-u", "pf2e-atlas://v1/record/actions%3Aaaaaaaaaaaaaaaaa",
  ], { encoding: "utf8", timeout: 25_000 });
  if (result.error?.code === "ETIMEDOUT" && existsSync(pidPath)) {
    // A hung app can outlive the launcher. Stop only the process from this test bundle.
    const pid = Number(readFileSync(pidPath, "utf8"));
    if (Number.isSafeInteger(pid) && pid > 0) {
      const processInfo = spawnSync("/bin/ps", ["-ww", "-p", String(pid), "-o", "comm="], {
        encoding: "utf8",
      });
      if (processInfo.status === 0
        && processInfo.stdout.trim() === join(isolated, "Contents/MacOS/atlas-desktop")) {
        try {
          process.kill(pid, "SIGKILL");
        } catch (error) {
          if (error.code !== "ESRCH") throw error;
        }
      }
    }
  }
  return {
    ...result,
    stdout: (result.stdout ?? "") + (existsSync(stdout) ? readFileSync(stdout, "utf8") : ""),
    stderr: (result.stderr ?? "") + (existsSync(stderr) ? readFileSync(stderr, "utf8") : ""),
  };
}
