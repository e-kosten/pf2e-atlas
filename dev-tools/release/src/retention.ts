import path from 'node:path';
import { channelTargets } from './nightly-channel.js';
import { nightlyChannel, nightlyRef, object, readJson, targets, type Json } from './release-data.js';
import { releases, type Release, type Run } from './release-upload.js';

const rcRef = /^rc\/(v\d+\.\d+\.\d+)-rc\.\d+$/;
const day = 24 * 60 * 60 * 1000;
const minAge = 30 * day;
const keepNightlies = 10;

function publishedTime(release: Release): number {
  const time = Date.parse(release.published_at ?? '');
  if (!Number.isFinite(time)) throw new Error('Invalid publication date for ' + release.tag_name);
  return time;
}

function bytes(release: Release): number {
  if (!Array.isArray(release.assets)) throw new Error('Missing assets for ' + release.tag_name);
  return release.assets.reduce((sum, asset) => {
    if (typeof asset.size !== 'number' || !Number.isSafeInteger(asset.size) || asset.size < 0) {
      throw new Error('Invalid asset size for ' + release.tag_name);
    }
    return sum + asset.size;
  }, 0);
}

function publishedPrerelease(release?: Release): release is Release {
  return release?.draft === false && release.prerelease === true;
}

function pin(holds: Map<string, string>, record: Json | undefined, source: string): void {
  const tag = object(record).tag;
  if (typeof tag !== 'string' || !tag || /\s/.test(tag)) {
    throw new Error('Missing or invalid release pin in ' + source);
  }
  if (!holds.has(tag)) holds.set(tag, 'Pinned by ' + source);
}

function readHolds(root: string): Map<string, string> {
  const holds = new Map<string, string>();
  const manual = readJson(path.join(root, 'dev-tools/release/retention-holds.json'));
  if (!Array.isArray(manual)) throw new Error('Invalid release retention holds');
  for (const hold of manual) {
    if (!hold || typeof hold !== 'object' || Array.isArray(hold)
      || typeof hold.tag !== 'string' || !hold.tag || holds.has(hold.tag)
      || typeof hold.reason !== 'string' || !hold.reason.trim()
      || typeof hold.remove_when !== 'string' || !hold.remove_when.trim()) {
      throw new Error('Invalid or duplicate release retention hold');
    }
    holds.set(hold.tag, hold.reason + ' (remove when ' + hold.remove_when + ')');
  }
  const predecessor = 'scripts/validation/schema-42-predecessor.json';
  pin(holds, readJson(path.join(root, predecessor)), predecessor);
  const baselines = 'scripts/validation/embedding-baseline.json';
  const baselinePins = object(readJson(path.join(root, baselines)));
  const fixtures = 'scripts/validation/embedding-fixtures-v2.json';
  const fixturePins = object(readJson(path.join(root, fixtures)));
  const seeds = 'crates/atlas-runtime/embedding-seeds.json';
  const seedPins = object(object(readJson(path.join(root, seeds))).profiles);
  for (const profile of ['bge-base', 'embeddinggemma']) {
    pin(holds, baselinePins[profile], baselines);
    const seed = object(seedPins[profile]);
    pin(holds, seed.base, seeds);
    if (seed.delta !== undefined) pin(holds, object(seed.delta).asset, seeds);
    for (const target of Object.keys(targets)) {
      const entry = object(object(fixturePins[target])[profile]);
      pin(holds, entry.workspace, fixtures);
      pin(holds, entry.numerical, fixtures);
    }
  }
  return holds;
}

export function retentionReport(inventory: Release[], pointer: string | undefined, holds: ReadonlyMap<string, string>, now = new Date()) {
  for (const release of inventory) {
    if (!Number.isSafeInteger(release.id) || release.id < 1
      || typeof release.tag_name !== 'string' || !release.tag_name || /\s/.test(release.tag_name)
      || typeof release.draft !== 'boolean' || typeof release.prerelease !== 'boolean') {
      throw new Error('Invalid identity or status in release inventory');
    }
    if (!release.draft) publishedTime(release);
  }
  const byTag = new Map(inventory.map((release) => [release.tag_name, release]));
  if (byTag.size !== inventory.length || new Set(inventory.map(({ id }) => id)).size !== inventory.length) {
    throw new Error('Duplicate releases in inventory');
  }
  const channel = byTag.get(nightlyChannel);
  const notes = channelTargets(channel?.body);
  const channelReady = publishedPrerelease(channel)
    && pointer && nightlyRef.test(pointer) && publishedPrerelease(byTag.get(pointer))
    && notes.current === pointer && notes.previous && notes.previous < pointer
    && publishedPrerelease(byTag.get(notes.previous));
  const nightlyWarning = channelReady ? undefined : 'Nightly channel and previous verified build could not be reconciled.';
  const missingHolds = [...holds.keys()].filter((tag) => byTag.get(tag)?.draft !== false);
  const holdWarning = missingHolds.length ? 'Missing held or pinned releases: ' + missingHolds.join(', ') : undefined;
  const recent = new Set(inventory.filter((release) => nightlyRef.test(release.tag_name) && publishedPrerelease(release))
    .sort((a, b) => publishedTime(b) - publishedTime(a) || b.id - a.id)
    .slice(0, keepNightlies).map(({ id }) => id));
  const entries = inventory.map((release) => {
    const tag = release.tag_name;
    const matchesNightly = nightlyRef.test(tag);
    const rc = rcRef.exec(tag);
    let reason: string | undefined;
    if (release.draft) reason = 'Draft release';
    else if (tag === nightlyChannel) reason = 'Nightly channel';
    else if (!matchesNightly && !rc) reason = 'Outside retention scope';
    else if (!publishedPrerelease(release)) reason = 'Requires a published prerelease';
    else if (release.immutable !== false) reason = 'Immutable release or unknown immutability';
    else if (holds.has(tag)) reason = holds.get(tag);
    else if (holdWarning) reason = 'Check missing retention holds';
    else if (matchesNightly) {
      if (tag === pointer) reason = 'Current nightly';
      else if (tag === notes.previous) reason = 'Previous verified nightly';
      else if (nightlyWarning) reason = 'Check nightly channel state';
      else if (recent.has(release.id)) reason = 'One of the newest ' + keepNightlies + ' nightlies';
      else if (now.getTime() - publishedTime(release) <= minAge) reason = 'Published within the last 30 days';
    } else if (rc) {
      const final = byTag.get('release/' + rc[1]);
      if (final?.draft !== false || final.prerelease !== false) reason = 'Matching final release is unpublished';
      else if (now.getTime() - publishedTime(final) < minAge) reason = 'Matching final release is under 30 days old';
    }
    return { id: release.id, tag, bytes: bytes(release), eligible: reason === undefined, reason: reason ?? 'Past retention window' };
  });
  return {
    as_of: now.toISOString(),
    warnings: [holdWarning, nightlyWarning].filter((warning): warning is string => !!warning),
    candidate_bytes: entries.reduce((total, item) => total + (item.eligible ? item.bytes : 0), 0),
    entries,
  };
}

export function collectRetentionReport(root: string, run: Run) {
  const inventory = releases(run);
  let pointer: string | undefined;
  if (inventory.some((release) => release.tag_name === nightlyChannel && publishedPrerelease(release))) {
    try {
      pointer = run('gh', ['release', 'download', nightlyChannel, '--pattern', 'nightly-version.txt', '--output', '-']).trim();
    } catch {
      // A report can still show RCs and the reason dated nightlies were held.
    }
  }
  return retentionReport(inventory, pointer, readHolds(root));
}

export function summarizeRetention(report: ReturnType<typeof retentionReport>): string {
  const clean = (value: string) => value.replace(/[&<>|\r\n]/g, (char) => {
    switch (char) {
      case '&': return '&amp;';
      case '<': return '&lt;';
      case '>': return '&gt;';
      case '|': return '&#124;';
      default: return ' ';
    }
  });
  return [
    '## Release retention report',
    '',
    'Eligible releases: ' + report.entries.filter((entry) => entry.eligible).length
      + ' · Reclaimable asset bytes: ' + report.candidate_bytes.toLocaleString('en-US'),
    '',
    ...report.warnings.map((warning) => '> ' + clean(warning)),
    '',
    '| Release | Status | Reason | Asset bytes |',
    '| --- | --- | --- | ---: |',
    ...report.entries.map(({ tag, eligible, reason, bytes }) =>
      '| ' + clean(tag) + ' | ' + (eligible ? 'Eligible' : 'Protected') + ' | ' + clean(reason) + ' | ' + bytes + ' |'),
    '',
  ].join('\n');
}
