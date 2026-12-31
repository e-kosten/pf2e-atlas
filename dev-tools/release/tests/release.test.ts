import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test, { type TestContext } from 'node:test';
import { fileURLToPath } from 'node:url';
import { archiveEntries } from '../src/archives.js';
import { generateManifest } from '../src/generate-release-manifest.js';
import { notices } from '../src/generate-notices.js';
import { pruneManifest } from '../src/prune-dist-manifest.js';
import { fixture, windowsRuntimeFixture, writeUpdaterFixture, writeZip } from './release-fixtures.js';
import { jsonText, macosDmg, object, publicAssetNames, readJson, repoRoot, sha256, targets, variants, archiveName, windowsInstaller, writeJson } from '../src/release-data.js';
import { stageCliOnly } from '../src/stage-cli-only.js';
import { validateAssets } from '../src/validate-release-assets.js';

function temporary(t: TestContext): string {
  const root = mkdtempSync(path.join(os.tmpdir(), 'atlas release tools '));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  return root;
}
const rcTag = 'v9.9.9-rc.1';
const noticeFixturePin = { commit: 'fixture-pin', systemVersion: '1.0' };
const noticeFixture = 'Source commit: fixture-pin (PF2e 1.0)\n';
const command = (name: string) => fileURLToPath(new URL(`../src/cli/${name}.js`, import.meta.url));

test('assembly binds both desktop installers to their CLI archives, source and tag', async (t) => {
  const commit = 'a'.repeat(40);
  for (const tag of ['v1.2.3', 'v1.2.3-rc.1', `v1.2.3-nightly.20261115092300.g${commit.slice(0, 12)}`]) {
    const dist = temporary(t);
    const dmg = path.join(dist, macosDmg);
    const macCli = path.join(dist, archiveName('aarch64-apple-darwin', 'full'));
    const windowsCli = path.join(dist, archiveName('x86_64-pc-windows-msvc', 'full'));
    const installer = path.join(dist, windowsInstaller);
    for (const asset of [dmg, macCli, windowsCli, installer]) writeFileSync(asset, path.basename(asset));
    writeJson(`${dmg}.receipt.json`, { tag, commit, archive: await sha256(macCli), dmg: await sha256(dmg) });
    const check = (release = tag, source = commit) =>
      spawnSync(process.execPath, [command('verify-desktop-receipt'), release, source, dist], { encoding: 'utf8' });
    const refused = (error: RegExp, release = tag, source = commit) => {
      const result = check(release, source);
      assert.equal(result.status, 1, result.stderr);
      assert.match(result.stderr, error);
    };
    refused(/\.exe\.receipt\.json/);
    writeJson(`${installer}.receipt.json`, { tag, commit, archive: await sha256(windowsCli), installer: await sha256(installer) });
    const verified = check();
    assert.equal(verified.status, 0, verified.stderr);
    refused(/Desktop build receipt for .*\.dmg does not match/, 'v8.9.0');
    refused(/Desktop build receipt for .*\.dmg does not match/, tag, 'b'.repeat(40));
    for (const [file, error] of [
      [dmg, /Desktop build receipt for .*\.dmg does not match/],
      [macCli, /Desktop build receipt for .*\.dmg does not match/],
      [installer, /Desktop build receipt for .*\.exe does not match/],
      [windowsCli, /Desktop build receipt for .*\.exe does not match/],
    ] as const) {
      writeFileSync(file, 'substituted bytes');
      refused(error);
      writeFileSync(file, path.basename(file));
    }
  }
});

test('manifest and checksums cover supported packages and release extras deterministically', async (t) => {
  const packages = [
    { target: 'aarch64-apple-darwin', os: 'macos', arch: 'aarch64', name: 'atlas-cli-aarch64-apple-darwin.tar.xz' },
    { target: 'aarch64-unknown-linux-gnu', os: 'linux', arch: 'aarch64', name: 'atlas-cli-aarch64-unknown-linux-gnu.tar.xz' },
    { target: 'x86_64-pc-windows-msvc', os: 'windows', arch: 'x86_64', name: 'atlas-cli-x86_64-pc-windows-msvc.zip' },
    { target: 'x86_64-unknown-linux-gnu', os: 'linux', arch: 'x86_64', name: 'atlas-cli-x86_64-unknown-linux-gnu.tar.xz' },
  ];
  const bothPackages = (['full', 'cli-only'] as const).flatMap((variant) => packages.map((item) => ({
    ...item, variant, name: variant === 'full' ? item.name : item.name.replace('atlas-cli-', 'atlas-cli-only-'),
  })));
  const common = ['atlas-desktop-aarch64-apple-darwin.dmg', 'atlas-desktop-x86_64-pc-windows-msvc-setup.exe',
    'atlas-installer.sh', 'atlas-installer.ps1', 'THIRD-PARTY-NOTICES.md'];
  const mac = 'atlas-desktop-aarch64-apple-darwin.app.tar.gz';
  const updates = ['atlas-desktop-update.json', mac, ...[mac, 'atlas-desktop-x86_64-pc-windows-msvc-setup.exe']
    .flatMap((name) => [name + '.transition.json', name + '.transition.json.sig'])];
  for (const tag of [rcTag, 'v9.9.9', 'v9.9.9-nightly.20261115092300.gabcdef123456']) {
    const dist = temporary(t);
    for (const item of bothPackages) writeFileSync(path.join(dist, item.name), item.name);
    for (const name of common) writeFileSync(path.join(dist, name), 'installer\n');
    writeFileSync(path.join(dist, 'extra.txt'), 'CI output');
    if (tag !== rcTag) await writeUpdaterFixture(dist, tag);
    await generateManifest(tag, dist);
    const manifestText = readFileSync(path.join(dist, 'atlas-release-manifest.json'), 'utf8');
    const manifest = object(readJson(path.join(dist, 'atlas-release-manifest.json')));
    const expectedAssets = bothPackages.map((item) => ({ ...item, sha256: createHash('sha256').update(item.name).digest('hex') }));
    assert.equal(manifest.version, tag);
    assert.deepEqual(manifest.assets, expectedAssets);
    assert.ok(manifestText.indexOf('"arch"') < manifestText.indexOf('"target"'));
    const names = [...expectedAssets.map(({ name }) => name), ...common, 'atlas-release-manifest.json',
      ...(tag === rcTag ? [] : updates)];
    assert.equal(names.length + 1, tag === rcTag ? 15 : 21);
    const sums = readFileSync(path.join(dist, 'SHA256SUMS'), 'utf8');
    assert.deepEqual(publicAssetNames(tag).sort(), [...names, 'SHA256SUMS'].sort());
    const expectedSums = names.map((name) => {
      const digest = createHash('sha256').update(readFileSync(path.join(dist, name))).digest('hex');
      return `${digest}  ${name}`;
    }).sort().join('\n') + '\n';
    assert.equal(sums, expectedSums);
    await generateManifest(tag, dist);
    assert.equal(readFileSync(path.join(dist, 'atlas-release-manifest.json'), 'utf8'), manifestText);
    assert.equal(readFileSync(path.join(dist, 'SHA256SUMS'), 'utf8'), sums);
  }
});

test('hashing reads more than one chunk and handles binary bytes', async (t) => {
  const root = temporary(t);
  const bytes = Buffer.alloc(2 * 1024 * 1024 + 17, 0xa7);
  const file = path.join(root, 'binary.bin'); writeFileSync(file, bytes);
  assert.equal(await sha256(file), createHash('sha256').update(bytes).digest('hex'));
});

test('pruning keeps unknown metadata and removes missing package references', (t) => {
  const root = temporary(t), file = path.join(root, 'manifest.json');
  writeFileSync(path.join(root, 'keep.zip'), 'present');
  writeJson(file, { artifacts: { 'keep.zip': { kind: 'executable-zip', description: 'é' }, 'missing.zip': { kind: 'executable-zip' } },
    releases: [{ artifacts: ['missing.zip', 'keep.zip'], extra: true }], future: { retained: true } });
  pruneManifest(file, root);
  const result = object(readJson(file));
  assert.deepEqual(result.artifacts, { 'keep.zip': { kind: 'executable-zip', description: 'é' } });
  assert.deepEqual(result.releases, [{ artifacts: ['keep.zip'], extra: true }]);
  assert.deepEqual(result.future, { retained: true });
  assert.ok(readFileSync(file, 'utf8').includes('\\u00e9'));
  assert.equal(jsonText({ z: 1, a: 'é' }), '{\n  "a": "\\u00e9",\n  "z": 1\n}\n');
  assert.equal(jsonText({ '2': true, '10': false }), '{\n  "10": false,\n  "2": true\n}\n');
});

test('notices preserve dependency ordering, unknown licenses and native notices', () => {
  const content = notices({ packages: [
    { name: 'zeta', version: '1.0', license: null, source: null },
    { name: 'Alpha', version: '2.0', license: 'MIT', source: 'registry' },
    { name: 'Alpha', version: '1.0', license: 'Apache-2.0', source: null },
  ] }, noticeFixture, noticeFixturePin);
  const dependencies = content.split('## Rust Dependencies\n\n')[1].split('\n\n## Bundled Native Libraries')[0];
  assert.equal(dependencies, '- Alpha 1.0: Apache-2.0 (workspace)\n- Alpha 2.0: MIT (registry)\n- zeta 1.0: UNKNOWN (workspace)');
  assert.ok(content.includes('- PF2e Atlas: Apache-2.0'));
  assert.ok(content.includes('- ONNX Runtime: MIT'));
  assert.match(content, /x64 Microsoft Visual C\+\+ Redistributable/);
});

test('release notices preserve both PF2e provenances and the complete applicable license text', () => {
  const upstream = readFileSync(path.join(repoRoot, 'web/atlas-ui/public/third-party-notices.txt'), 'utf8');
  const pin = readJson(path.join(repoRoot, 'dev-tools/source-contracts/source-pin.json'));
  assert.ok(upstream.includes(`Source commit: ${object(pin).commit}`), 'generated-model attribution must track the source pin');
  assert.ok(upstream.includes('Copyright 2019 Hooking and contributors'));
  assert.ok(upstream.includes('extracts and transforms'));
  assert.ok(upstream.includes('localization-key mappings'));
  assert.ok(upstream.includes('does not cover separately acquired game rules descriptions'));
  assert.ok(upstream.includes('Source commit: 4cbdaa37d6c33e9519561bae2c59a23e0288cbce'), 'retain the distinct action-font source pin');
  assert.ok(upstream.includes('235ad1a4540736c4521e07d5c8d3445b68dbe1398e8b32b7d7a5b2551a15fcee'));
  assert.ok(upstream.includes('Version 2.0, January 2004'));
  assert.ok(upstream.includes('9. Accepting Warranty or Additional Liability.'));
  assert.ok(upstream.includes('END OF TERMS AND CONDITIONS'));
  const composed = notices({ packages: [] }, upstream, pin);
  assert.ok(composed.includes(upstream.trimEnd()), 'release recipients receive the entire committed upstream notice');
  assert.throws(() => notices({ packages: [] }, upstream, { ...object(pin), commit: 'different-pin' }), /does not match source-contracts/);
  assert.throws(() => notices({ packages: [] }, upstream, { ...object(pin), systemVersion: 'different-version' }), /does not match source-contracts/);
});

test('release notice composition rejects empty upstream notices', () => {
  assert.throws(() => notices({ packages: [] }, '', noticeFixturePin), /PF2e notices are empty/);
  assert.throws(() => notices({ packages: [] }, ' \n\t', noticeFixturePin), /PF2e notices are empty/);
});

test('notice CLI validates upstream notices and includes their source attribution', (t) => {
  const root = realpathSync(temporary(t)), modules = path.join(root, 'dev-tools/release/dist/src');
  mkdirSync(path.join(modules, 'cli'), { recursive: true });
  for (const name of ['generate-notices.js', 'release-data.js', 'cli/generate-notices.js']) {
    cpSync(fileURLToPath(new URL(`../src/${name}`, import.meta.url)), path.join(modules, name));
  }
  writeFileSync(path.join(root, 'package.json'), '{"type":"module"}');
  writeFileSync(path.join(root, 'Cargo.toml'), '[package]\nname = "notice-fixture"\nversion = "0.1.0"\nedition = "2024"\n');
  mkdirSync(path.join(root, 'src'));
  writeFileSync(path.join(root, 'src/main.rs'), 'fn main() {}\n');
  writeFileSync(path.join(root, 'Cargo.lock'), 'version = 4\n[[package]]\nname = "notice-fixture"\nversion = "0.1.0"\n');
  mkdirSync(path.join(root, 'dev-tools/source-contracts'), { recursive: true });
  writeFileSync(path.join(root, 'dev-tools/source-contracts/source-pin.json'), JSON.stringify(noticeFixturePin));
  const notice = path.join(root, 'web/atlas-ui/public/third-party-notices.txt');
  mkdirSync(path.dirname(notice), { recursive: true });
  const dictionaryNotice = path.join(root, 'crates/atlas-search/english-word-list/LICENSE.txt');
  mkdirSync(path.dirname(dictionaryNotice), { recursive: true });
  writeFileSync(dictionaryNotice, 'Bundled English dictionary notice\n');
  const bigramNotice = path.join(root, 'crates/atlas-search/english-novel-bigrams/LICENSE.md');
  mkdirSync(path.dirname(bigramNotice), { recursive: true });
  writeFileSync(bigramNotice, 'Bundled English novel bigram counts notice\n');
  const output = path.join(root, 'target/notices/THIRD-PARTY-NOTICES.md');
  const generate = () => spawnSync(process.execPath, [path.join(modules, 'cli/generate-notices.js'), '--output', output],
      { cwd: root, encoding: 'utf8', env: { ...process.env, CARGO_NET_OFFLINE: 'true' } });
  for (const empty of [false, true]) {
    if (empty) writeFileSync(notice, ' \n\t');
    const result = generate();
    assert.equal(result.status, 1, result.stderr);
    assert.match(result.stderr, empty ? /PF2e notices are empty/ : /ENOENT.*third-party-notices.txt/);
    assert.equal(existsSync(output), false);
  }
  writeFileSync(notice, `Source commit: ${noticeFixturePin.commit} (PF2e ${noticeFixturePin.systemVersion})\n`);
  const result = generate();
  assert.equal(result.status, 0, result.stderr);
  const artifact = readFileSync(output, 'utf8');
  assert.ok(artifact.includes(`Source commit: ${noticeFixturePin.commit} (PF2e ${noticeFixturePin.systemVersion})`));
  assert.match(artifact, /## English Speller Database\n\nBundled English dictionary notice/);
  assert.match(artifact, /## English novel bigram counts\n\nBundled English novel bigram counts notice/);
});

test('commands preserve usage exit 2 and fatal-input exit 1', (t) => {
  const root = temporary(t);
  for (const name of ['generate-notices', 'generate-release-manifest', 'prune-dist-manifest', 'validate-release-assets']) {
    const result = spawnSync(process.execPath, [command(name), '--bad-argument'], { encoding: 'utf8' });
    assert.equal(result.status, 2, result.stderr);
    assert.match(result.stderr, /usage:/);
  }
  const malformed = path.join(root, 'malformed.json'); writeFileSync(malformed, '{oops');
  assert.equal(spawnSync(process.execPath, [command('prune-dist-manifest'), malformed, root]).status, 1);
  assert.equal(spawnSync(process.execPath, [command('validate-release-assets'), 'v9.9.9', root]).status, 1);
  const dist = path.join(root, 'relative dist'); mkdirSync(dist);
  for (const name of publicAssetNames(rcTag)) writeFileSync(path.join(dist, name), 'fixture');
  execFileSync(process.execPath, [command('generate-release-manifest'), rcTag, 'relative dist'],
    { env: { ...process.env, INIT_CWD: root } });
  assert.equal(object(readJson(path.join(dist, 'atlas-release-manifest.json'))).version, rcTag);
});

test('ZIP names are inspected without extraction; malformed ZIP fails', async (t) => {
  const root = temporary(t), file = path.join(root, 'with spaces.zip');
  await writeZip(file, { 'atlas/name with spaces': 'contents', 'atlas/é.txt': 'text' });
  assert.deepEqual(await archiveEntries(file), ['atlas/name with spaces', 'atlas/é.txt']);
  assert.equal(existsSync(path.join(root, 'atlas')), false);
  writeFileSync(file, 'not a ZIP');
  await assert.rejects(archiveEntries(file));
});

async function validRelease(t: TestContext) {
  const root = temporary(t), dist = path.join(root, 'dist'); mkdirSync(dist);
  const archiveRoot = path.join(root, 'atlas'); mkdirSync(archiveRoot); writeFileSync(path.join(archiveRoot, 'atlas'), 'stub');
  writeFileSync(path.join(archiveRoot, 'THIRD-PARTY-NOTICES.md'), 'fixture\n');
  for (const [target, variant] of Object.keys(targets).flatMap((target) => variants.map((variant) => [target, variant] as const))) {
    const file = path.join(dist, archiveName(target, variant));
    if (target.includes('windows')) await writeZip(file, { ...windowsRuntimeFixture('atlas'), 'atlas/atlas.exe': 'stub', 'atlas/THIRD-PARTY-NOTICES.md': 'fixture\n' });
    else await fixture(['unix-archive', file, archiveRoot]);
  }
  for (const name of [macosDmg, 'atlas-installer.sh', 'atlas-installer.ps1', 'THIRD-PARTY-NOTICES.md']) writeFileSync(path.join(dist, name), 'fixture\n');
  writeJson(path.join(dist, 'dist-manifest.json'), {});
  const installer = path.join(dist, windowsInstaller);
  writeFileSync(installer, 'verified installer');
  await generateManifest(rcTag, dist);
  await validateAssets(dist, rcTag);
  return { root, dist, archiveRoot, installer };
}

test('asset checks reject missing metadata, bad hashes, runtime data in archives and loose files', async (t) => {
  const { root, dist, archiveRoot, installer } = await validRelease(t);
  await assert.rejects(validateAssets(dist, 'v9.9.9-rc.2'), /version mismatch/i);
  for (const tag of ['v9.9.9', 'v9.9.9-nightly.20261115092300.gabcdef123456']) {
    const missing = temporary(t);
    cpSync(dist, missing, { recursive: true });
    const manifestPath = path.join(missing, 'atlas-release-manifest.json');
    writeJson(manifestPath, { ...object(readJson(manifestPath)), version: tag });
    await assert.rejects(generateManifest(tag, missing), /atlas-desktop/);
    await assert.rejects(validateAssets(missing, tag), /atlas-desktop/);
    await writeUpdaterFixture(missing, tag);
    await generateManifest(tag, missing);
    await validateAssets(missing, tag);
  }
  rmSync(installer);
  await assert.rejects(validateAssets(dist, rcTag), /missing required release asset: .*\.exe/i);
  writeFileSync(installer, 'substituted installer');
  await assert.rejects(validateAssets(dist, rcTag), /checksum metadata mismatch for .*\.exe/);
  writeFileSync(installer, 'verified installer');
  const dmg = path.join(dist, macosDmg);
  rmSync(dmg);
  await assert.rejects(validateAssets(dist, rcTag), /missing required release asset: .*\.dmg/);
  writeFileSync(dmg, 'changed');
  await assert.rejects(validateAssets(dist, rcTag), /checksum metadata mismatch for .*\.dmg/);
  writeFileSync(dmg, 'fixture\n');
  const sumFile = path.join(dist, 'SHA256SUMS');
  const sums = readFileSync(sumFile, 'utf8');
  writeFileSync(sumFile, sums + sums.split('\n').find((line) => line.endsWith(macosDmg)) + '\n');
  await assert.rejects(validateAssets(dist, rcTag), /checksum metadata mismatch for .*\.dmg/);
  writeFileSync(sumFile, sums + '0'.repeat(64) + '  extra.txt\n');
  await assert.rejects(validateAssets(dist, rcTag), /checksum metadata mismatch for extra\.txt/);
  writeFileSync(sumFile, sums.replace(/^.*  atlas-installer\.sh\n/m, ''));
  await assert.rejects(validateAssets(dist, rcTag), /checksum metadata mismatch for atlas-installer\.sh/);
  writeFileSync(sumFile, sums);
  const bad = path.join(root, 'bad');
  function reset(): void { rmSync(bad, { recursive: true, force: true }); cpSync(dist, bad, { recursive: true }); }
  reset(); await fixture(['remove-target', path.join(bad, 'atlas-release-manifest.json')]);
  await assert.rejects(validateAssets(bad, rcTag), /missing required target/);
  reset(); await fixture(['bad-manifest-checksum', path.join(bad, 'atlas-release-manifest.json')]);
  await assert.rejects(validateAssets(bad, rcTag), /checksum metadata mismatch/);
  reset(); writeJson(path.join(bad, 'dist-manifest.json'), { artifacts: { 'missing.zip': { kind: 'executable-zip' } } });
  await assert.rejects(validateAssets(bad, rcTag), /references missing asset/);
  reset(); await fixture(['bad-zip', path.join(bad, 'atlas-cli-x86_64-pc-windows-msvc.zip')]);
  await generateManifest(rcTag, bad); // Hashes must pass before testing archive contents.
  await assert.rejects(validateAssets(bad, rcTag), /release archive contains runtime data.*zip/);
  reset(); writeFileSync(path.join(archiveRoot, 'model.onnx'), 'forbidden');
  await fixture(['unix-archive', path.join(bad, 'atlas-cli-aarch64-apple-darwin.tar.xz'), archiveRoot]);
  await generateManifest(rcTag, bad);
  await assert.rejects(validateAssets(bad, rcTag), /release archive contains runtime data.*model.onnx/);
  reset(); writeFileSync(path.join(bad, 'pf2e-index.sqlite'), 'forbidden');
  await assert.rejects(validateAssets(bad, rcTag), /release assets contain runtime data/);
  reset(); writeFileSync(path.join(bad, 'THIRD-PARTY-NOTICES.md'), 'stale');
  await assert.rejects(validateAssets(bad, rcTag), /checksum metadata mismatch for THIRD-PARTY-NOTICES/);
  reset();
  await writeZip(path.join(bad, 'atlas-cli-x86_64-pc-windows-msvc.zip'), { 'atlas/atlas.exe': 'stub' });
  await generateManifest(rcTag, bad);
  await assert.rejects(validateAssets(bad, rcTag), /release archive is missing THIRD-PARTY-NOTICES/);
  reset();
  await writeZip(path.join(bad, 'atlas-cli-only-x86_64-pc-windows-msvc.zip'), {
    'atlas/atlas.exe': 'stub', 'atlas/THIRD-PARTY-NOTICES.md': 'fixture', ...windowsRuntimeFixture('wrong-directory'),
  });
  await generateManifest(rcTag, bad);
  await assert.rejects(validateAssets(bad, rcTag), /expected msvcp140.dll beside atlas.exe/);
});


test('CLI-only staging preserves cargo-dist archive contents and merges distinct build metadata', async (t) => {
  const dist = temporary(t), target = 'aarch64-apple-darwin';
  const original = archiveName(target, 'full'), renamed = archiveName(target, 'cli-only');
  writeFileSync(path.join(dist, original), 'CLI-only binary archive');
  writeFileSync(path.join(dist, `${original}.sha256`), 'old-name');
  const extra = path.join(dist, 'build.json');
  const executableId = `atlas-cli-${target}-exe-atlas`;
  writeJson(extra, {
    artifacts: { [original]: { kind: 'executable-zip', name: original, checksum: `${original}.sha256`, assets: [{ id: executableId }] },
      [`${original}.sha256`]: { kind: 'checksum', name: `${original}.sha256` } },
    assets: { [executableId]: { id: executableId, name: 'atlas', system: 'build:local:host', target_triples: [target], linkage: { system: [], other: ['native-inference'] } } },
    systems: { 'build:local:host': { id: 'build:local:host', cargo_version_line: 'cargo fixture' } },
    linkage: [{ binary: 'atlas', target: target, system: [], other: ['native-inference'] }],
    releases: [{ app_name: 'atlas-cli', app_version: '9.9.9', artifacts: [original, `${original}.sha256`] }],
  });
  await stageCliOnly(target, dist, extra);
  assert.equal(readFileSync(path.join(dist, renamed), 'utf8'), 'CLI-only binary archive');
  assert.equal(existsSync(path.join(dist, original)), false);
  assert.equal(existsSync(path.join(dist, `${original}.sha256`)), false);
  const digest = createHash('sha256').update('CLI-only binary archive').digest('hex');
  assert.equal(readFileSync(path.join(dist, `${renamed}.sha256`), 'utf8'), `${digest}  ${renamed}\n`);
  writeFileSync(path.join(dist, original), 'full binary archive');
  const full = path.join(dist, 'full.json');
  writeJson(full, { artifacts: { [original]: { kind: 'executable-zip', name: original } },
    releases: [{ app_name: 'atlas-cli', app_version: '9.9.9', artifacts: [original] }] });
  pruneManifest(full, dist);
  const merged = object(readJson(full));
  assert.ok(object(merged.artifacts)[original]);
  const cliArtifact = object(object(merged.artifacts)[renamed]);
  assert.equal(cliArtifact.checksum, `${renamed}.sha256`);
  assert.deepEqual(cliArtifact.assets, [{ id: `atlas-cli-only-${target}-exe-atlas` }]);
  const cliAsset = object(object(merged.assets)[`atlas-cli-only-${target}-exe-atlas`]);
  const systemId = `cli-only:${target}:build:local:host`;
  assert.equal(cliAsset.system, systemId);
  assert.equal(object(object(merged.systems)[systemId]).id, systemId);
  assert.deepEqual(merged.linkage, [{ binary: 'atlas', target: target, system: [], other: ['native-inference'] }]);
  assert.equal(existsSync(path.join(dist, `cli-only-${target}.json`)), false);
  assert.deepEqual(object((merged.releases as import('../src/release-data.js').Json[])[0]).artifacts, [original, renamed, `${renamed}.sha256`]);
});

test('asset validation requires one correctly named package per variant and legacy-compatible ordering', async (t) => {
  const { dist } = await validRelease(t);
  const file = path.join(dist, 'atlas-release-manifest.json');
  const manifest = object(readJson(file));
  const assets = manifest.assets as import('../src/release-data.js').Json[];
  const original = assets[0];
  assets[0] = { ...object(original), name: 'unrelated.tar.xz' };
  writeJson(file, manifest);
  await assert.rejects(validateAssets(dist, rcTag), /missing required target asset/);
  assets[0] = original;
  assets.push(assets[0]); writeJson(file, manifest);
  await assert.rejects(validateAssets(dist, rcTag), /duplicates/);
  assets.pop(); assets.reverse(); writeJson(file, manifest);
  await assert.rejects(validateAssets(dist, rcTag), /must precede/);
});
