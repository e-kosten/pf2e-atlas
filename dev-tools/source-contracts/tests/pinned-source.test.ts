import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtemp, mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test, { type TestContext } from 'node:test';
import ts from 'typescript';
import { conditionSourceInputs } from '../src/generation/condition-definitions.js';
import { referencePackFolders, referenceSourceFiles, referenceSourceInputs } from '../src/generation/reference-definitions.js';
import { sourceIdentity } from '../src/discovery/source-identity.js';
import { assertSourcePin, preparePinnedSource, type SourcePin } from '../src/generation/pinned-source.js';

async function fixture(t: TestContext) {
  const directory = await mkdtemp(path.join(os.tmpdir(), 'atlas pinned source '));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const source = path.join(directory, 'input');
  for (const relative of ['src', 'types', 'static/lang', 'packs/pf2e/conditions']) await mkdir(path.join(source, relative), { recursive: true });
  for (const [relative, text] of Object.entries({
    'src/example.ts': 'export type Example = string;',
    'types/example.d.ts': 'declare type Example = string;',
    'package.json': '{"version":"fixture"}',
    'packs/pf2e/conditions/fixture.json': '{}',
    'tsconfig.json': '{}', 'system.pf2e.json': '{}', 'static/lang/en.json': '{}',
  })) await writeFile(path.join(source, relative), text);
  for (const relative of [...referenceSourceFiles,
    ...referencePackFolders.map(folder => 'packs/pf2e/' + folder + '/fixture.json')]) {
    const file = path.join(source, relative);
    await mkdir(path.dirname(file), { recursive: true });
    try { await readFile(file); } catch (error) {
      if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw error;
      await writeFile(file, relative.endsWith('.json') ? '{}' : 'export {};');
    }
  }
  const identity = await sourceIdentity(source);
  const pin: SourcePin = { repository: 'https://github.com/foundryvtt/pf2e.git', commit: 'a'.repeat(40),
    systemVersion: 'fixture', sourceDigest: identity.source_digest, inputFileCount: identity.input_file_count,
    conditionSourceDigest: (await conditionSourceInputs(source)).digest,
    referenceSourceDigest: (await referenceSourceInputs(source)).digest, typescriptVersion: ts.version, ruleKeys: [] };
  return { directory, source, pin, identity };
}

test('source admission checks bytes, file count and version independently', async t => {
  const { directory, identity, pin } = await fixture(t);
  assertSourcePin(identity, pin);
  for (const change of [{ source_digest: 'changed' }, { input_file_count: 1 }, { system_version: 'other' }])
    assert.throws(() => assertSourcePin({ ...identity, ...change }, pin), /do not match/);
});

test('local source is isolated, a warm cache works, and corrupt source never authorizes output', async t => {
  const { directory, source, pin } = await fixture(t);
  const cache = path.join(directory, 'cache');
  const { source: exported } = await preparePinnedSource(pin, cache, source);
  assert.equal((await sourceIdentity(exported)).source_digest, pin.sourceDigest);
  await assert.rejects(readFile(path.join(source, 'node_modules')), /ENOENT/);
  assert.equal((await preparePinnedSource(pin, cache)).source, exported);
  await assert.rejects(preparePinnedSource(pin, source, source), /separate/);
  await writeFile(path.join(exported, 'src/example.ts'), 'changed cached declaration');
  await assert.rejects(preparePinnedSource(pin, cache), /do not match/);
  await writeFile(path.join(source, 'src/example.ts'), 'changed caller declaration');
  await assert.rejects(preparePinnedSource(pin, path.join(directory, 'new cache'), source), /do not match/);
});

test('cold Git acquisition exports the exact pinned commit and reuses it without a remote', async t => {
  const { directory, source, pin } = await fixture(t);
  // Never let a hook's GIT_DIR or GIT_INDEX_FILE redirect fixture commits.
  const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.startsWith('GIT_')));
  const git = (...args: string[]) => execFileSync('git', ['-C', source,
    '-c', 'user.name=Atlas source fixture', '-c', 'user.email=source-fixture@example.invalid',
    '-c', 'commit.gpgsign=false', '-c', 'core.hooksPath=/dev/null', ...args], { encoding: 'utf8', env }).trim();
  git('init', '-b', 'main'); git('add', '.'); git('commit', '-m', 'fixture');
  pin.commit = git('rev-parse', 'HEAD'); pin.repository = source;
  await writeFile(path.join(source, 'src/example.ts'), 'export type Example = number;');
  git('commit', '-am', 'newer unpinned declaration');
  const cache = path.join(directory, 'cache');
  const { source: exported } = await preparePinnedSource(pin, cache);
  assert.equal((await sourceIdentity(exported)).source_digest, pin.sourceDigest);
  pin.repository = path.join(directory, 'absent remote');
  assert.equal((await preparePinnedSource(pin, cache)).source, exported);
});

test('condition-pack changes invalidate generation independently of declaration bytes', async t => {
  const { directory, source, pin, identity } = await fixture(t);
  await writeFile(path.join(source, 'packs/pf2e/conditions/fixture.json'), '{"changed":true}');
  assert.equal((await sourceIdentity(source)).source_digest, identity.source_digest);
  await assert.rejects(preparePinnedSource(pin, path.join(directory,'cache'), source), /Condition pack bytes/);
});

test('glossary pack changes invalidate only the separate reference-source identity', async t => {
  const { directory, source, pin, identity } = await fixture(t);
  const cache = path.join(directory, 'cache');
  const pack = 'packs/pf2e/bestiary-ability-glossary-srd/fixture.json';
  const prepared = await preparePinnedSource(pin, cache, source);
  assert.equal(prepared.referenceInputs.digest, pin.referenceSourceDigest);
  assert.equal(prepared.referenceInputs.documents.find(entry => entry.file === pack)?.bytes.toString(), '{}');
  assert.deepEqual((await preparePinnedSource(pin, cache)).referenceInputs, prepared.referenceInputs);
  await writeFile(path.join(source, pack), '{"changed":true}');
  assert.equal((await sourceIdentity(source)).source_digest, identity.source_digest);
  assert.equal((await conditionSourceInputs(source)).digest, pin.conditionSourceDigest);
  await assert.rejects(preparePinnedSource(pin, cache, source), /Reference pack bytes/);
  await writeFile(path.join(prepared.source, pack), '{"changed":true}');
  await assert.rejects(preparePinnedSource(pin, cache), /Reference pack bytes/);
});
