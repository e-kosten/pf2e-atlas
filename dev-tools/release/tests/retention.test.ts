import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { nightlyLink, previousNightly } from '../src/nightly-channel.js';
import { nightlyRef, repoRoot, targets } from '../src/release-data.js';
import { collectRetentionReport, retentionReport, summarizeRetention } from '../src/retention.js';
import type { Release } from '../src/release-upload.js';

const now = new Date('2026-11-30T12:00:00Z');
const sha = 'abcdef123456';
const dates = Array.from({ length: 12 }, (_, index) => new Date(Date.UTC(2026, 9, index + 1)));
function dated(date: Date) {
  return 'nightly/' + date.toISOString().replace(/[-:T]/g, '').slice(0, 14) + '.g' + sha;
}
const nightlies = dates.map((date, index) => build(dated(date), index + 1, date.toISOString()));
const current = nightlies[11].tag_name, previous = nightlies[10].tag_name;

function build(tag_name: string, id: number, published_at: string, changes: Partial<Release> = {}): Release {
  return { tag_name, id, published_at, draft: false, prerelease: true, immutable: false, target_commitish: sha,
    assets: [{ id, name: 'example', size: id * 1024 }], ...changes };
}

function channel(body?: string) {
  return build('nightly/latest', 100, dates[0].toISOString(), { body });
}

function statuses(report: ReturnType<typeof retentionReport>) {
  return report.entries.filter((entry) => entry.eligible).map((entry) => entry.id);
}

test('the Windows upgrade rehearsal predecessor has an explicit retention hold', () => {
  const script = readFileSync(path.join(repoRoot, 'desktop/qualify-windows.ps1'), 'utf8');
  const tag = script.match(/^\s*\$priorTag\s*=\s*['"]([^'"]+)['"]/m)?.[1];
  assert.ok(tag && nightlyRef.test(tag), 'Expected a pinned Windows predecessor nightly');
  const holds = JSON.parse(readFileSync(path.join(repoRoot, 'dev-tools/release/retention-holds.json'), 'utf8'));
  assert.ok(holds.some((hold: { tag: string }) => hold.tag === tag), 'Missing retention hold for ' + tag);
});

test('uses the age and count floor and protects the exact live and previous verified targets', () => {
  const report = retentionReport([
    channel(nightlyLink(nightlies[1].tag_name) + '\n' + nightlyLink(nightlies[0].tag_name, true)),
    ...nightlies,
    build(dated(new Date('2026-11-30')), 200, '2026-11-30T00:00:00Z', { draft: true }),
    build('fixtures/a', 201, '2026-09-01T00:00:00Z'),
  ], nightlies[1].tag_name, new Map(), now);
  assert.deepEqual(statuses(report), []);
  assert.equal(report.entries.find(({ id }) => id === 1)?.reason, 'Previous verified nightly');
  assert.equal(report.entries.find(({ id }) => id === 2)?.reason, 'Current nightly');

  const normal = retentionReport([channel(nightlyLink(current) + '\n' + nightlyLink(previous, true)), ...nightlies],
    current, new Map([[nightlies[1].tag_name, 'Recovery bridge']]), now);
  assert.deepEqual(statuses(normal), [1]);
  assert.equal(normal.candidate_bytes, 1024);
  assert.match(summarizeRetention(normal), /Recovery bridge/);
  assert.deepEqual(statuses(retentionReport([channel(nightlyLink(current) + '\n' + nightlyLink(previous, true)),
    ...nightlies.map((item, index) => index < 2
      ? { ...item, published_at: '2026-10-31T12:00:00Z' }
      : { ...item, published_at: '2026-11-01T00:00:00Z' })], current, new Map(), now)), []);
});

test('protects unresolved nightlies while independently assessing release candidates', () => {
  const inventory = [
    ...nightlies,
    channel(nightlyLink(previous)),
    build('release/v1.2.3', 101, '2026-10-31T12:00:00Z', { prerelease: false }),
    build('rc/v1.2.3-rc.1', 102, '2026-10-01T00:00:00Z'),
    build('rc/v1.2.3-rc.2', 103, '2026-10-02T00:00:00Z', { immutable: true }),
    build('rc/v1.2.4-rc.1', 104, '2026-10-01T00:00:00Z'),
    build('release/v1.2.4', 105, '2026-10-31T12:00:01Z', { prerelease: false }),
    build('rc/v1.2.5-rc.1', 106, '2026-10-01T00:00:00Z'),
    build('release/v1.2.5', 107, '2026-10-01T00:00:00Z', { prerelease: false, draft: true }),
    build('rc/v1.2.6-rc.1', 108, '2026-10-01T00:00:00Z'),
  ];
  for (const pointer of [current, undefined, 'nightly/invalid']) {
    const report = retentionReport(inventory, pointer, new Map(), now);
    assert.deepEqual(statuses(report), [102]);
    assert.match(report.warnings.join(' '), /could not be reconciled/);
  }
  assert.deepEqual(statuses(retentionReport(inventory, current, new Map([['nightly/missing', 'Held']]), now)), []);
});

test('rolls back to the outgoing verified pointer and preserves the pair on interrupted retries', () => {
  const [a, b, c] = nightlies.map(({ tag_name }) => tag_name);
  assert.equal(previousNightly(b, a), a);
  const outgoing = '[Dated release notes and checksums](https://github.com/e-kosten/pf2e-atlas/releases/tag/nightly/20261001000000.gabcdef123456)';
  assert.equal(nightlyLink(a), outgoing);
  assert.equal(previousNightly(b, b, outgoing), a);
  assert.equal(previousNightly(b, b, nightlyLink(b) + '\n' + nightlyLink(a, true)), a);
  assert.equal(previousNightly(c, b, nightlyLink(a)), b);
  assert.equal(previousNightly(b, undefined, nightlyLink(a)), undefined);
  assert.equal(previousNightly(b, b, nightlyLink(b) + '\n' + nightlyLink(b, true)), undefined);
});

test('loads both release pages and refuses malformed pins or inventory', (t) => {
  const root = mkdtempSync(path.join(tmpdir(), 'atlas-retention-test-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const files = (relative: string, data: unknown) => {
    const file = path.join(root, relative);
    mkdirSync(path.dirname(file), { recursive: true });
    writeFileSync(file, JSON.stringify(data));
  };
  const held = nightlies[0];
  const pinned = { tag: held.tag_name };
  const profiles = (entry: object) => ({ 'bge-base': entry, embeddinggemma: entry });
  files('dev-tools/release/retention-holds.json', []);
  files('scripts/validation/schema-42-predecessor.json', pinned);
  files('scripts/validation/embedding-baseline.json', profiles({ tag: nightlies[1].tag_name }));
  files('scripts/validation/embedding-fixtures-v2.json', Object.fromEntries(Object.keys(targets)
    .map((target) => [target, profiles({ workspace: { tag: nightlies[2].tag_name }, numerical: { tag: nightlies[3].tag_name } })])));
  files('crates/atlas-runtime/embedding-seeds.json', { profiles: profiles({ base: { tag: nightlies[4].tag_name }, delta: { asset: { tag: nightlies[5].tag_name } } }) });
  const run = (program: string, args: string[]) => {
    assert.equal(program, 'gh');
    if (args[0] === 'release') {
      assert.deepEqual(args, ['release', 'download', 'nightly/latest', '--pattern', 'nightly-version.txt', '--output', '-']);
      return current + '\n';
    }
    assert.deepEqual(args, ['api', '--paginate', '--slurp', 'repos/{owner}/{repo}/releases?per_page=100']);
    return JSON.stringify([[channel(nightlyLink(current) + '\n' + nightlyLink(previous, true)), ...nightlies.slice(0, 3)],
      nightlies.slice(3)]);
  };
  const report = collectRetentionReport(root, run);
  assert.equal(report.entries.length, 13);
  assert.deepEqual(report.warnings, []);
  for (const [index, source] of [
    'scripts/validation/schema-42-predecessor.json', 'scripts/validation/embedding-baseline.json',
    'scripts/validation/embedding-fixtures-v2.json', 'scripts/validation/embedding-fixtures-v2.json',
    'crates/atlas-runtime/embedding-seeds.json', 'crates/atlas-runtime/embedding-seeds.json',
  ].entries()) {
    assert.equal(report.entries.find(({ id }) => id === nightlies[index].id)?.reason, 'Pinned by ' + source);
  }
  const unavailable = collectRetentionReport(root, (program, args) => {
    if (args[0] === 'release') throw new Error('download failed');
    return run(program, args);
  });
  assert.match(unavailable.warnings.join(' '), /could not be reconciled/);
  assert.deepEqual(statuses(unavailable), []);
  assert.throws(() => collectRetentionReport(root, () => { throw new Error('GitHub API error'); }), /GitHub API error/);
  assert.throws(() => retentionReport([build(current, -1, now.toISOString())], current, new Map(), now),
    /Invalid identity or status/);
  files('scripts/validation/embedding-baseline.json', profiles({ release: held.tag_name }));
  assert.throws(() => collectRetentionReport(root, run), /Missing or invalid release pin/);
});
