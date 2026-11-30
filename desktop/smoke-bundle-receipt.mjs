import { execFile } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { createReadStream } from "node:fs";
import { open, readFile, rename, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { promisify } from "node:util";

const executables = ["atlas-desktop", "atlas"];
const capability = "atlas-background-smoke-v2";

async function verifyBackgroundCapability(host) {
  const { stdout } = await promisify(execFile)("/usr/bin/otool", ["-arch", "arm64", "-l", host]);
  const section = /^\s*sectname __atlas_smoke\s*\n\s*segname __TEXT\s*\n\s*addr 0x[0-9a-f]+\s*\n\s*size (0x[0-9a-f]+)\s*\n\s*offset (\d+)$/mu.exec(stdout);
  const length = Buffer.byteLength(capability);
  if (!section || Number(section[1]) !== length) {
    throw new Error("The desktop executable does not provide background smoke capability.");
  }
  const bytes = Buffer.alloc(length);
  const file = await open(host);
  try {
    const { bytesRead } = await file.read(bytes, 0, length, Number(section[2]));
    if (bytesRead !== length || bytes.toString("utf8") !== capability) {
      throw new Error("The desktop executable does not provide background smoke capability.");
    }
  } finally {
    await file.close();
  }
}

async function bundleIdentity(bundle) {
  await verifyBackgroundCapability(join(bundle, "Contents/MacOS/atlas-desktop"));
  return {
    version: 1,
    backgroundSmoke: capability,
    executables: Object.fromEntries(await Promise.all(executables.map(async (name) => {
      const digest = createHash("sha256");
      for await (const chunk of createReadStream(join(bundle, "Contents/MacOS", name))) {
        digest.update(chunk);
      }
      return [name, digest.digest("hex")];
    }))),
  };
}

export async function readSmokeReceipt(bundle) {
  const path = `${bundle}.smoke.json`;
  try {
    const receipt = JSON.parse(await readFile(path, "utf8"));
    await verifySmokeBundle(bundle, receipt);
    return receipt;
  } catch (error) {
    throw new Error(`Background smoke needs a verified debug bundle. Run sh desktop/bundle-macos.sh. ${error.message}`);
  }
}

export async function verifySmokeBundle(bundle, receipt) {
  const actual = await bundleIdentity(bundle);
  if (receipt?.version !== actual.version || receipt.backgroundSmoke !== actual.backgroundSmoke ||
      !executables.every((name) => receipt.executables?.[name] === actual.executables[name])) {
    throw new Error("The background smoke receipt does not match the bundled executables.");
  }
}

async function writeSmokeReceipt(bundle) {
  const path = `${bundle}.smoke.json`;
  const pending = `${path}.${randomUUID()}.tmp`;
  try {
    await writeFile(pending, `${JSON.stringify(await bundleIdentity(bundle), null, 2)}\n`, { flag: "wx" });
    await rename(pending, path);
  } finally {
    await rm(pending, { force: true });
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  await writeSmokeReceipt(process.argv[2]);
}
