import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { generateRustModules } from '../src/generation/source-generation.js';
import { validateInput, nodeReferences } from '../src/generation/generation-input.js';
import { formatRust, preparePortfolio } from '../src/generation/generate.js';
import { readSourcePin } from '../src/generation/pinned-source.js';
import { artifactFiles } from '../src/generation/generated-files.js';


const outputPath = fileURLToPath(new URL('../../../../crates/atlas-foundry-model/src/source_model/generated/', import.meta.url));
const { input, source } = await preparePortfolio();

test('pinned modular output is fresh and equipment imports the single physical owner', async () => {
  assert.ok(input.unionOrder, 'pinned generation requires reviewed persisted naming policy');
  const files = Object.fromEntries(Object.entries(generateRustModules(input)).map(([file, text]) => [file, formatRust(text)]));
  assert.deepEqual(Object.keys(files).sort(), await artifactFiles(outputPath));
  for (const [file, text] of Object.entries(files)) assert.equal(text, await readFile(path.join(outputPath, file), 'utf8'));
  assert.equal((Object.values(files).join('').match(/pub struct EquippedData \{/g) ?? []).length, 1);
  assert.equal((Object.values(files).join('').match(/pub struct RawCoins \{/g) ?? []).length, 1);
  assert.match(files['items/equipment.rs'], /generated::physical/);
  assert.match(files['items/equipment.rs'], /pub type EquipmentFields = PhysicalEquipmentFields/);
  assert.doesNotMatch(files['items/equipment.rs'], /pub struct/);
  assert.match(files['physical.rs'], /SourcePresence<Number>/);
  assert.match(files['physical.rs'], /additional_fields: SourceObject/);
  assert.equal(input.selection.find(root => root.name === 'PhysicalEquipmentFields')!.fields.find(field => field.name === 'usage')!.optional, true);
  assert.equal(input.selection.find(root => root.name === 'EquipmentFields')!.fields.find(field => field.name === 'usage')!.optional, false);
});

test('fresh generation input stores nodes once and resolves every reference', () => {
  const ids = new Set(input.nodes.map(node => node.id));
  assert.equal(ids.size, input.nodes.length);
  for (const root of input.selection) {
    for (const ref of [root.valueRef, root.sourceRef, ...root.fields.map(field => field.ref)]) {
      if (ref !== undefined) assert.ok(ids.has(ref), root.name + ' → ' + ref);
    }
  }
  for (const node of input.nodes) {
    const refs = nodeReferences(node);
    if (node.kind === 'template') refs.push(...node.parameters);
    if ('indexSignatures' in node) for (const index of node.indexSignatures ?? []) refs.push(index.key);
    for (const ref of refs) assert.ok(ids.has(ref), node.id + ' → ' + ref);
  }
  const interleaved = structuredClone(input);
  interleaved.selection.push({...interleaved.selection[0],name:'InterleavedFields'});
  assert.throws(()=>validateInput(interleaved),/group each module/);
});

test('reference metadata reconciles the full census for the checked DTO contract', async () => {
  const catalog = input.referenceCatalog!;
  assert.ok(catalog);
  assert.equal(catalog.definitions.length, 603);
  assert.equal(input.traitDefinitions!.length, 787);
  const included = catalog.definitions.filter(definition => !definition.excluded);
  const rows = (namespace: string) => included.filter(definition => definition.namespace === namespace);
  assert.equal(rows('language').length, 119);
  assert.equal(rows('sense').length, 17);
  assert.equal(rows('domain').length, 74);
  assert.equal(rows('weapon_group').length, 29);
  assert.equal(rows('rule').length, 54);
  assert.equal(rows('rule').filter(definition => definition.recordKey !== null).length, 53);
  assert.deepEqual(catalog.definitions.filter(definition => definition.excluded).map(definition => definition.identifier).sort(),
    ['hearing', 'pf2e:PF2E.NPC.Abilities.Glossary.Hover', 'pf2e:PF2E.NPC.Abilities.Glossary.NoBreath', 'vision'].sort());
  assert.equal(rows('sense').find(definition => definition.identifier === 'darkvision')!.recordKey,
    'bestiary-ability-glossary-srd:qCCLZhnp2HhP3Ex6');
  assert.equal(rows('sense').find(definition => definition.identifier === 'darkvision')!.descriptionKey, null);
  assert.equal(rows('language').find(definition => definition.identifier === 'wildsong')!.recordKey,
    'classfeatures:RiAGlnnp4S21BAG3');
  assert.equal(rows('rule').find(definition => definition.identifier.endsWith('.GolemAntimagic'))!.recordKey, 'bestiary-family-ability-glossary:r34QDwKiWZoVymJa');
  assert.equal(rows('rule').find(definition => definition.identifier.endsWith('.WindUp'))!.recordKey, 'bestiary-family-ability-glossary:xS8ybzuqPSi3Jb8k');
  assert.ok(rows('rule').every(definition => Boolean(definition.displayLabel)));
  assert.ok(rows('domain').some(definition => definition.identifier === 'airapocryphal'));
  assert.ok(!rows('domain').some(definition => definition.identifier === 'air-apocryphal'));
  const pin = await readSourcePin();
  assert.equal(input.source.source_digest, pin.sourceDigest);
  const en = JSON.parse(await readFile(path.join(source, 'static/lang/en.json'), 'utf8'));
  const prose = en.PF2E.NPC.Abilities.Glossary.Darkvision;
  assert.ok(prose.length > 20);
  assert.ok(!generateRustModules(input)['reference_definitions.rs'].includes(prose));
});

test('maintained portfolio covers every document, family and specific rule with reserved family owners', () => {
  const roots = input.selection.filter(root => root.documentKind || root.ruleKey);
  assert.equal(roots.length, 45);
  assert.equal(roots.filter(root => root.ruleKey).length, 40);
  assert.deepEqual(roots.flatMap(root => root.documentKind ? [root.documentKind] : []).sort(), ['Actor', 'Item', 'JournalEntry', 'Macro', 'RollTable']);
  assert.equal(new Set(input.selection.filter(root => root.module.startsWith('items/families/')).map(root => root.module)).size, 25);
  assert.equal(new Set(input.selection.filter(root => root.module.startsWith('actors/families/')).map(root => root.module)).size, 8);
  const files = generateRustModules(input);
  for (const root of input.selection.filter(root => root.module.includes('/families/'))) {
    assert.match(files[`${root.module}.rs`], new RegExp(`pub fn parse_${root.name.replace(/([a-z0-9])([A-Z])/g, '$1_$2').toLowerCase()}\\(`));
  }
  assert.equal((Object.values(files).join('').match(/pub struct SpellSource \{/g) ?? []).length, 1);
  assert.match(files['rules/source.rs'], /FlatModifier\(Box<FlatModifierRule>\)/);
  assert.match(files['rules/adjust_modifier.rs'], /String\(String\)/);
  assert.match(files['rules/flat_modifier.rs'], /selector: SourcePresence<SourceFromSchemaAdjustModifierSchemaSelectors>/); // Foundry ArrayField accepts authored scalar selectors.
  assert.match(files['items/source.rs'], /SpellSource\(Box<SpellSource>\)/);
});

test('corpus baseline identifies the maintained source pin and retains zero measured value loss', async () => {
  const baseline = JSON.parse(await readFile(new URL('../../fixtures/portfolio-corpus-baseline.json', import.meta.url), 'utf8'));
  assert.equal(baseline.sourceDigest, input.source.source_digest);
  assert.ok(baseline.counts.occurrences > 0);
  assert.equal(baseline.counts.occurrences, baseline.counts.accepted + baseline.counts.rejected);
  assert.equal(baseline.counts.fidelityFailures, 0);
  assert.match(baseline.corpusDigest, /^[0-9a-f]{64}$/);
  assert.match(baseline.rejectionDigest, /^[0-9a-f]{64}$/);
  const admission = JSON.parse(await readFile(new URL('../../fixtures/portfolio-admission-baseline.json', import.meta.url), 'utf8'));
  assert.equal(admission.sourceDigest,input.source.source_digest);
  assert.equal(admission.corpusDigest,baseline.corpusDigest);
  assert.equal(admission.counts.occurrences, baseline.counts.occurrences);
  assert.equal(admission.counts.modeled, admission.counts.fullyTyped + admission.counts.partial);
  assert.equal(admission.counts.retained,admission.counts.occurrences);
  assert.equal(admission.counts.fidelityFailures,0);
  assert.equal(admission.counts.rejected,0);
  assert.equal(admission.counts.occurrences,admission.counts.fullyTyped+admission.counts.partial+admission.counts.rawOnly);
  assert.match(admission.outcomeDigest,/^[0-9a-f]{64}$/);
});

test('field and literal drift change generated types and preserve shared ownership', () => {
  const changed = structuredClone(input);
  const hp = changed.nodes.find(node => node.name === 'PhysicalItemHPSource');
  assert.ok(hp && hp.kind === 'object');
  hp.fields.push({ ...hp.fields[0], name: 'repairable', ref: 'primitive:string' });
  assert.throws(() => generateRustModules(changed), /Unreviewed union/);
  // Exercise the emitter independently on an intentionally unreviewed synthetic
  // schema; normal pinned generation never removes its required policy.
  delete changed.unionOrder;
  const files = generateRustModules(changed);
  assert.match(files['physical.rs'], /pub repairable: SourcePresence<String>/);
  assert.match(files['physical.rs'], /repairable: f.presence\("repairable", string\)/);
  assert.equal(files['items/equipment.rs'], generateRustModules(input)['items/equipment.rs']);
  const literal = changed.nodes.find(node => node.kind === 'literal' && node.value === 'held');
  assert.ok(literal && literal.kind === 'literal');
  literal.value = 'floating';
  assert.match(generateRustModules(changed)['physical.rs'], /Floating/);
});

test('arrays, keyed objects and explicit trait policy retain distinct constraints', () => {
  const files = generateRustModules(input);
  assert.equal(input.selection.filter(root => root.family).length,25);
  assert.match(files['items/flags.rs'], /crate::source_model::SourceMap<ItemGranterSource>/);
  assert.match(files['items/traits.rs'], /pub type TreasureTraitsFields = AmmoTraitsFields/);
  assert.match(files['items/traits.rs'], /Explicit trait-array policies keep identifiers as strings/);
  assert.match(files['items/traits.rs'], /Deity\(DeityTraitsFields\)/);
  assert.equal((Object.values(files).join('').match(/pub struct ItemDescriptionSource \{/g)??[]).length,1);
  const bad = structuredClone(input);
  bad.openTraitArrays = ['primitive:number'];
  assert.throws(() => generateRustModules(bad),/string vocabulary array/);
  const changed = structuredClone(input);
  const ref = changed.openTraitArrays![0];
  const array = changed.nodes.find(node=>node.id===ref);
  assert.ok(array?.kind==='array');
  array.element='primitive:number';
  assert.throws(() => generateRustModules(changed),/string vocabulary array/);
  const nullable = structuredClone(input);
  nullable.nodes.push({id:'nullable-string',kind:'union',members:['primitive:string','primitive:null']},
    {id:'nullable-array',kind:'array',element:'nullable-string',readonly:false},
    {id:'primitive:null',kind:'primitive',value:'null'});
  nullable.nodes = [...new Map(nullable.nodes.map(node=>[node.id,node])).values()];
  nullable.selection.push({name:'NullableArrayFields',declaration:'fixture:nullable',module:'extra',deferred:[],
    fields:[{name:'values',ref:'nullable-array',optional:false,nullable:false,undefinedAllowed:false,forbidden:false,declaredAt:[]}]});
  const generated = generateRustModules(nullable);
  // The actor model also contains a nullable string array. Resolve this field's actual alias.
  const alias = /pub values: SourcePresence<(\w+)>/.exec(generated['extra.rs']);
  assert.ok(alias);
  assert.ok(Object.values(generated).some(file => file.includes('pub type ' + alias[1] + ' = Vec<Option<String>>;')));
});

test('shared numeric literal parsers import their function while Number stays locally imported', () => {
  const changed = structuredClone(input);
  const equipped = changed.nodes.find(node => node.name === 'EquippedData');
  assert.ok(equipped && equipped.kind === 'object');
  const hands = equipped.fields.find(field => field.name === 'handsHeld');
  assert.ok(hands);
  changed.selection.push({ name: 'CountFields', declaration: 'fixture#CountFields', module: 'items/counts',
    fields: [{ ...hands, name: 'count' }], deferred: [] });
  const rust = formatRust(generateRustModules(changed)['items/counts.rs']);
  assert.match(rust, /use serde_json::Number/);
  assert.match(rust, /generated::physical::read_/);
  assert.doesNotMatch(rust, /generated::physical::\{[^}]*\bNumber\b/);
});

test('unsupported shapes, unsupported indices, dangling refs and naming collisions reject', () => {
  for (const kind of ['unsupported', 'unresolved'] as const) {
    const changed = structuredClone(input);
    const hp = changed.nodes.findIndex(node => node.name === 'PhysicalItemHPSource');
    const id = changed.nodes[hp].id;
    changed.nodes[hp] = kind === 'unsupported' ? { id, kind, reason: 'fixture' } : { id, kind };
    assert.throws(() => generateRustModules(changed), /Unsupported .*PhysicalItemHPSource/);
  }
  const missing = structuredClone(input);
  missing.nodes = missing.nodes.filter(node => node.name !== 'PhysicalItemHPSource');
  assert.throws(() => generateRustModules(missing), /Missing generation node: .*PhysicalItemHPSource/);
  const duplicate = structuredClone(input);
  duplicate.nodes.push(duplicate.nodes[0]);
  assert.throws(() => generateRustModules(duplicate), /Duplicate generation node identities/);
  const indexed = structuredClone(input);
  const hp = indexed.nodes.find(node => node.name === 'PhysicalItemHPSource');
  assert.ok(hp && hp.kind === 'object');
  const indexSignatures = [{ key: 'primitive:boolean', value: 'primitive:number', readonly: false }];
  indexed.nodes.push({ id: 'indexed', kind: 'object', fields: [], indexSignatures });
  indexed.nodes[indexed.nodes.indexOf(hp)] = { ...hp, kind: 'intersection', members: ['indexed'], fields: hp.fields, indexSignatures };
  assert.throws(() => generateRustModules(indexed), /Unreviewed union/);
  delete indexed.unionOrder; // Keep the independent unsupported-index regression.
  assert.throws(() => generateRustModules(indexed), /index signature/);
  const collision = structuredClone(input);
  collision.selection.find(root => root.name === 'EquipmentFields')!.name = 'RawCoins';
  assert.throws(() => generateRustModules(collision), /collision/);
  const unsafePath = structuredClone(input);
  unsafePath.selection[1].module = '../escape';
  assert.throws(() => generateRustModules(unsafePath), /Invalid Rust module/);
});


test('runtime acquisition identity comes from the same canonical declaration pin', async () => {
  const pin = await readSourcePin();
  assert.deepEqual(input.referenceSource, { repository: pin.repository, commit: pin.commit, systemVersion: pin.systemVersion });
  const root = formatRust(generateRustModules(input)['mod.rs']);
  for (const [name, value] of Object.entries({ REPOSITORY: pin.repository, COMMIT: pin.commit, VERSION: pin.systemVersion })) {
    assert.ok(root.includes('pub const REFERENCE_SOURCE_' + name + ': &str = ' + JSON.stringify(value) + ';'), name);
  }
});

test('immunity reading covers exactly the reviewed glossary, conditions and traits', () => {
  const reading = input.immunityReading!;
  assert.equal(reading.swarmRuleKey, 'rule:pf2e:PF2E.NPC.Abilities.Glossary.SwarmMind');
  assert.equal(reading.swarmRecordKey, 'bestiary-ability-glossary-srd:baA0nSMhQyFyJIia');
  assert.deepEqual([...reading.conditions].sort(), [
    'blinded', 'clumsy', 'confused', 'controlled', 'dazzled', 'deafened', 'doomed', 'drained', 'enfeebled',
    'fascinated', 'fatigued', 'fleeing', 'frightened', 'grabbed', 'immobilized', 'off-guard', 'paralyzed',
    'persistent-damage', 'petrified', 'prone', 'restrained', 'sickened', 'slowed', 'stunned', 'stupefied',
    'unconscious', 'wounded',
  ]);
  const sameName = [
    'air', 'alchemical', 'arcane', 'auditory', 'disease', 'divine', 'earth', 'emotion', 'holy', 'light',
    'metal', 'occult', 'olfactory', 'prediction', 'primal', 'radiation', 'unholy', 'visual', 'water', 'wood',
  ];
  assert.equal(reading.traits.length, sameName.length + 2);
  assert.deepEqual(Object.fromEntries(reading.traits.map(({ immunity, trait }) => [immunity, trait])), {
    ...Object.fromEntries(sameName.map(trait => [trait, trait])),
    'death-effects': 'death', 'fear-effects': 'fear',
  });
  const sources = new Set(['swarm-mind', ...reading.conditions, ...reading.traits.map(target => target.immunity)]);
  const immunityTypes = input.referenceCatalog!.definitions.filter(entry => entry.namespace === 'immunity_type');
  assert.equal(sources.size, 50);
  assert.equal(immunityTypes.filter(entry => !sources.has(entry.identifier)).length, 56);
});

test('condition facts cover the full pinned pack and retain all native relationship inputs', () => {
  const catalog = input.conditionCatalog;
  assert.ok(catalog);
  assert.equal(catalog.conditions.length,43);
  assert.equal(catalog.conditions.flatMap(condition=>condition.modifiers).length,15);
  assert.equal(catalog.conditions.flatMap(condition=>condition.grants).length,12);
  assert.equal(catalog.conditions.flatMap(condition=>condition.overrides).length,23);
  assert.equal(catalog.immunities.length,19);
  assert.equal(catalog.conditions.filter(condition=>condition.hpLoss).length,1);
  assert.match(catalog.digest,/^[a-f0-9]{64}$/);
  assert.match(generateRustModules(input)['condition_definitions.rs'], /pub enum ConditionId/);
});

test('PF2e action registry contains source-backed labels, costs and variants', () => {
  assert.equal(input.actionDefinitions?.length, 72);
  const seek = input.actionDefinitions!.find(action => action.slug === 'seek')!;
  assert.equal(seek.name, 'PF2E.Actions.Seek.Title');
  assert.equal(seek.cost, '1');
  assert.ok(seek.file.endsWith('/basic/seek.ts'));
  assert.equal(input.actionDefinitions!.find(action => action.slug === 'administer-first-aid')!.variants[1].slug, 'stop-bleeding');
  assert.ok(!input.actionDefinitions!.some(action => action.slug === 'plot-course'));
});
