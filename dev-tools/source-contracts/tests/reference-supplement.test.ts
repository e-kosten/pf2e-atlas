import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtemp, readFile, rm, symlink, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { approvedReferenceData, extractReferenceSupplement, prepareReferenceSupplementCandidate, referenceSupplementDiff,
  type SupplementMappings } from '../src/comparison/reference-supplement.js';

const mapping: SupplementMappings = { schema: 'pc1-reference-mappings/v1',
  languages: { Common: 'common', Shadowtongue: 'shadowtongue', Wildsong: 'wildsong' },
  weapon_groups: { Crossbow: 'crossbow', Pick: 'pick' }, wildsong_existing_record: 'classfeatures:RiAGlnnp4S21BAG3', lowercase_first_speakers: ['Humans'] };
const language = (name: string, speakers: unknown = ['{@ancestry Human|PC1|Humans}']) => ({ name, source: 'PC1', remaster: true, page: 89,
  typicalSpeakers: speakers, entries: ['Long unrelated regional lore must not be imported.'] });
const group = (name: string, specialization: unknown = ['The target takes {@damage 1d8} bleed damage.']) => ({
  name, source: 'PC1', remaster: true, type: 'Weapon', page: 283, specialization,
});

test('exact PC1 selection retains context and excludes legacy, Wildsong and unrelated lore', () => {
  const payload = extractReferenceSupplement({ language: [language('Common'), language('Shadowtongue', ['Nidalese', 'Netherworld creatures']),
    language('Wildsong', ['{@unsupported Not a selected payload}']), { ...language('Common'), source: 'CRB' },
    { ...language('Common'), remaster: false },
    { name: 'Regional', source: 'PC1', remaster: true, page: 89, entries: ['Unselected lore'] }] },
  { group: [group('Crossbow'), group('Crossbow'), group('Pick'),
    { ...group('Crossbow', ['Legacy']), source: 'CRB' }, { ...group('Crossbow', ['Legacy']), remaster: false }] }, mapping);
  assert.deepEqual(payload.language_speakers, [
    ['common', ['humans']], ['shadowtongue', ['Nidalese', 'Netherworld creatures']],
  ]);
  assert.equal(payload.cup_language, 'shadowtongue');
  assert.deepEqual(payload.weapon_specializations, [
    ['crossbow', '<p>The target takes 1d8 bleed damage.</p>'],
    ['pick', '<p>The target takes 1d8 bleed damage.</p>'],
  ]);
  assert.ok(!JSON.stringify(payload).includes('regional lore'));
});

test('selection rejects conflicting duplicates, unknown fields/tags and malformed reachable payloads', () => {
  assert.throws(() => extractReferenceSupplement({ language: [language('Common'), language('Common')] }, { group: [] }, mapping), /Conflicting/);
  assert.throws(() => extractReferenceSupplement({ language: [language('Unreviewed')] }, { group: [] }, mapping), /Unreviewed/);
  assert.throws(() => extractReferenceSupplement({ language: [language('Shadowtongue')] }, { group: [] },
    { ...mapping, languages: { Shadowtongue: 'changed' } }), /Shadowtongue CUP mapping/);
  assert.throws(() => extractReferenceSupplement({ language: [language('Common', [['nested']])] }, { group: [] }, mapping), /flat/);
  assert.throws(() => extractReferenceSupplement({ language: [language('Common', ['{@spell unsupported}'])] }, { group: [] }, mapping), /Unsupported.*tag/);
  assert.throws(() => extractReferenceSupplement({ language: [] }, { group: [group('Crossbow'), group('Crossbow', ['Different'])] }, mapping), /Conflicting/);
  assert.throws(() => extractReferenceSupplement({ language: [] }, { group: [group('Pick'), group('Pick')] }, mapping), /unreviewed duplicate/);
  assert.throws(() => extractReferenceSupplement({ language: [] }, { group: [group('Pick', ['{@spell unapproved}'])] }, mapping), /Unsupported.*tag/);
  assert.throws(() => extractReferenceSupplement({ language: [] }, { group: [{ ...group('Pick'), page: 12 }] }, mapping), /source identity/);
  for (const markup of ['{@damage {@condition nested}}', '{@damage unterminated'])
    assert.throws(() => extractReferenceSupplement({ language: [] }, { group: [group('Pick', [markup])] }, mapping), /Nested|malformed/);
});

test('known tag text is literal and weapon prose escapes HTML while preserving quotes', () => {
  const payload = extractReferenceSupplement(
    { language: [language('Common', ['{@class Druid|PC1|Druids}', '{@trait Fey||}'])] },
    { group: [group('Pick', ['{@damage 1d8} & < > "quoted"'])] }, mapping);
  assert.deepEqual(payload.language_speakers, [['common', ['Druids', 'Fey']]]);
  assert.equal(payload.weapon_specializations[0][1], '<p>1d8 &amp; &lt; &gt; "quoted"</p>');
});

test('candidate diffs retain exact text, mapping/removal and notice evidence independently', () => {
  const before = extractReferenceSupplement({ language: [language('Common')] }, { group: [group('Crossbow')] }, mapping);
  const after = extractReferenceSupplement({ language: [language('Common', ['Changed speaker'])] }, { group: [] }, mapping);
  const diff = referenceSupplementDiff(before, after,
    { files: { 'notices.json': 'old-notice', 'payload.json': 'old-payload' }, mapping_recipe: 'mapping/v1', selection: { wildsong_existing_record: 'old' } },
    { files: { 'notices.json': 'new-notice', 'payload.json': 'new-payload' }, mapping_recipe: 'mapping/v2', selection: { wildsong_existing_record: 'new' } });
  assert.deepEqual(diff.removed.map(entry => entry.key), ['weapon_group:crossbow']);
  assert.deepEqual(diff.text_changes[0].before.speakers, ['humans']);
  assert.deepEqual(diff.text_changes[0].after.speakers, ['Changed speaker']);
  assert.equal(diff.mapping.before_recipe, 'mapping/v1');
  assert.deepEqual(diff.mapping.removed_targets, ['weapon_group:crossbow']);
  assert.deepEqual(diff.mapping.after_selection, { wildsong_existing_record: 'new' });
  assert.deepEqual(diff.notices, [{ file: 'notices.json', before_sha256: 'old-notice', after_sha256: 'new-notice' }]);
});

test('maintainer candidate writes a new review artifact without changing approved inputs', async t => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'atlas-reference-candidate-'));
  t.after(() => rm(root, { recursive: true, force: true }));
  const payload = extractReferenceSupplement({ language: [language('Common')] }, { group: [group('Crossbow')] }, mapping);
  const languages = path.join(root, 'languages.json'), groups = path.join(root, 'groups.json');
  await writeFile(languages, JSON.stringify({ language: [language('Common')] }));
  await writeFile(groups, JSON.stringify({ group: [group('Crossbow'), group('Crossbow')] }));
  const original = await readFile(path.join(approvedReferenceData, 'manifest.json'));
  const originalPayload = await readFile(path.join(approvedReferenceData, 'payload.json'));
  const args = { languages, groups, sourceCommit: 'b'.repeat(40), out: path.join(root, 'candidate') };
  const result = await prepareReferenceSupplementCandidate(args);
  assert.equal(result.entries, 2);
  assert.deepEqual(await readFile(path.join(approvedReferenceData, 'manifest.json')), original);
  assert.deepEqual(await readFile(path.join(approvedReferenceData, 'payload.json')), originalPayload);
  assert.deepEqual(JSON.parse(await readFile(path.join(args.out, 'payload.json'), 'utf8')), payload);
  assert.deepEqual(await readFile(path.join(args.out, 'orc-license.pdf')), await readFile(path.join(approvedReferenceData, 'orc-license.pdf')));
  const selected = JSON.parse(await readFile(path.join(args.out, 'manifest.json'), 'utf8'));
  assert.equal(selected.source_commit, 'b'.repeat(40));
  for (const file of [languages, groups]) {
    const digest = createHash('sha256').update(await readFile(file)).digest('hex');
    assert.equal(selected.source_files['data/' + path.basename(file)].sha256, digest);
  }
  const diff = JSON.parse(await readFile(path.join(args.out, 'changes.json'), 'utf8'));
  assert.equal(diff.source.after_commit, args.sourceCommit);
  assert.deepEqual(diff.mapping.after_selection, {
    language_contexts: 1, weapon_groups: 1, wildsong_existing_record: mapping.wildsong_existing_record,
  });
  await assert.rejects(prepareReferenceSupplementCandidate(args), /already exists/);
  await assert.rejects(prepareReferenceSupplementCandidate({ ...args, out: path.join(approvedReferenceData, 'nested') }), /separate/);
  if (process.platform !== 'win32') {
    const link = path.join(root, 'linked-approved'); await symlink(approvedReferenceData, link);
    await assert.rejects(prepareReferenceSupplementCandidate({ ...args, out: path.join(link, 'escaped') }), /separate/);
  }
});
