import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const script = fileURLToPath(new URL("progression-audit.mjs", import.meta.url));
const key = "feats-srd:jM72TjJ965jocBV8";
const owner = "feats-srd:shield-user";
const invoke = (...args) =>
  execFileSync(process.execPath, [script, ...args], { encoding: "utf8" });

test("compares prerequisite links and notices new mapping competitors", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "atlas-progression-audit-"));
  const workspace = join(dir, "fixture.sqlite");
  const catalog = join(dir, "mappings.json");
  const db = new DatabaseSync(workspace);
  t.after(() => {
    db.close();
    rmSync(dir, { recursive: true, force: true });
  });
  writeFileSync(
    catalog,
    JSON.stringify({
      status: "ok",
      data: { mappings: { "shield block": key } },
    }),
  );
  db.exec(`
    CREATE TABLE artifact_context(singleton, context_json);
    CREATE TABLE records(
      record_id, key, name, name_lookup_key, pack_id, document_kind,
      source_type, source_path
    );
    CREATE TABLE record_progression(record_id, requirements_json);
    CREATE TABLE ability_projection(root_record_id, category);
    CREATE TABLE progression_edges(
      owner_record_id, field_path, occurrence_path, kind, source_record_id, referenced_record_id
    );
  `);
  const context = {
    source_fingerprint: "source",
    progression_recipe: "record-progression/v14",
    reference_preparation: { source_package: "pf2e" },
  };
  db.prepare("INSERT INTO artifact_context VALUES (1, ?)").run(
    JSON.stringify(context),
  );
  const record = db.prepare(
    "INSERT INTO records VALUES (?, ?, ?, ?, ?, 'Item', ?, ?)",
  );
  record.run(
    1,
    owner,
    "Defender",
    "defender",
    "feats-srd",
    "feat",
    "defender.json",
  );
  record.run(
    7,
    "feats-srd:older",
    "Older",
    "older",
    "feats-srd",
    "feat",
    "older.json",
  );
  const mapped = {
    kind: "record",
    record_key: key,
    label: "Shield Block",
    evidence: "reviewed_mapping",
  };
  const ordinary = {
    kind: "record",
    record_key: "feats-srd:older",
    label: "Older",
  };
  const prose = { kind: "unresolved", text: "Shield Block" };
  const leaf = (value) => ({ kind: "test", value });
  function prepare(...expressions) {
    db.exec("DELETE FROM record_progression; DELETE FROM progression_edges");
    db.prepare("INSERT INTO record_progression VALUES (1, ?)").run(
      JSON.stringify(
        expressions.map((expression, i) => ({
          locator: { field: `/system/prerequisites/value/${i}/value` },
          expression,
        })),
      ),
    );
  }
  function publish(index, { source = null, reference = null }, path = "") {
    db.prepare(
      "INSERT INTO progression_edges VALUES (1, ?, ?, 'prerequisite', ?, ?)",
    ).run(
      `/system/prerequisites/value/${index}/value`,
      `/requirements/${index}/expression${path}`,
      source,
      reference,
    );
  }
  function snapshot(name) {
    const output = join(dir, `${name}.json`);
    writeFileSync(output, invoke("snapshot", workspace, catalog));
    return output;
  }
  const compare = (before, after) =>
    JSON.parse(invoke("compare", before, after));

  prepare(leaf(prose), leaf(ordinary));
  publish(1, { source: 7 });
  const before = snapshot("before");
  const legacy = join(dir, "legacy.json");
  writeFileSync(legacy, JSON.stringify({ format: 2 }));
  assert.throws(
    () =>
      execFileSync(process.execPath, [script, "compare", legacy, before], {
        stdio: "pipe",
      }),
    /Regenerate both snapshots/,
  );
  record.run(
    2,
    key,
    "Shield Block",
    "shield block",
    "feats-srd",
    "feat",
    "shield-block.json",
  );
  prepare({ kind: "any", value: [leaf(mapped), leaf(prose)] }, leaf(prose));
  publish(0, { source: 2 }, "/children/0");
  const after = snapshot("after");
  const changes = compare(before, after);
  assert.deepEqual(changes.counts, { added: 1, removed: 1, changed: 0 });
  assert.ok(
    changes.links.some(
      ({ after }) => after?.target === key && after.path === "/children/0",
    ),
  );
  assert.equal(changes.mappingChanges[0].before.status, "missing");
  assert.equal(changes.mappingChanges[0].after.status, "present");
  assert.equal(changes.mappings[0].uses, 1);
  const unchanged = compare(after, after);
  assert.deepEqual(unchanged.links, []);
  assert.deepEqual(unchanged.expressions, []);
  assert.deepEqual(unchanged.mappingChanges, []);

  record.run(
    3,
    "classfeatures:shield-block",
    "Shield Block",
    "shield block",
    "classfeatures",
    "feat",
    "class-shield.json",
  );
  const competitor = compare(after, snapshot("competitor"));
  assert.deepEqual(competitor.links, []);
  assert.deepEqual(
    competitor.mappingChanges[0].after.candidates.map(({ key }) => key).sort(),
    ["classfeatures:shield-block", key],
  );

  const spell = "spells-srd:sxQZ6yqTn0czJxVd";
  record.run(
    8,
    spell,
    "Fireball",
    "fireball",
    "spells-srd",
    "spell",
    "fireball.json",
  );
  prepare(
    leaf({
      kind: "casting",
      requirement: { kind: "focus_pool" },
      evidence: { kind: "standard" },
    }),
    leaf({
      kind: "casting",
      requirement: {
        kind: "named_spell",
        record_key: spell,
        qualification: null,
      },
      evidence: {
        kind: "named_spell",
        name: "Fireball",
        label: null,
        operand_range: { start: 0, end: 8 },
        text_range: { start: 0, end: 8 },
      },
    }),
  );
  publish(1, { reference: 8 });
  const casting = compare(after, snapshot("casting"));
  assert.equal(casting.expressions.length, 2);
  assert.equal(
    casting.links.find(({ after }) => after?.target === spell)?.after.evidence,
    "named_spell",
  );

  const legacyName = "ancienne étincelle";
  const prefix = "peut lancer ";
  const offset = 19;
  const start = offset + Buffer.byteLength(prefix);
  const end = start + Buffer.byteLength(legacyName);
  writeFileSync(
    catalog,
    JSON.stringify({
      status: "ok",
      data: {
        mappings: { "shield block": key },
        scoped: {
          [owner]: { [legacyName]: { target: spell, title: "Fireball" } },
          "feats-srd:older": {
            [legacyName]: { target: spell, title: "Fireball" },
          },
        },
      },
    }),
  );
  prepare({
    kind: "any",
    value: [
      leaf(prose),
      leaf({
        kind: "casting",
        requirement: {
          kind: "named_spell",
          record_key: spell,
          qualification: null,
        },
        evidence: {
          kind: "named_spell",
          name: "Fireball",
          label: prefix + legacyName,
          operand_range: { start: offset, end },
          text_range: { start, end },
        },
      }),
    ],
  });
  publish(0, { reference: 8 }, "/children/1");
  const spellMappings = () =>
    JSON.parse(invoke("snapshot", workspace, catalog)).mappings.filter(
      (entry) => entry.target === spell,
    );
  assert.deepEqual(
    spellMappings().map(({ owner: scopedOwner, status, uses }) => [
      scopedOwner,
      status,
      uses,
    ]),
    [
      [owner, "present", 1],
      ["feats-srd:older", "present", 0],
    ].sort(),
  );
  db.exec("DELETE FROM progression_edges");
  assert.deepEqual(spellMappings().map(({ uses }) => uses), [0, 0]);
  db.exec("UPDATE records SET source_type = 'feat' WHERE record_id = 8");
  assert.deepEqual(
    spellMappings().map(({ status }) => status),
    ["ineligible", "ineligible"],
  );

  const deity = "deities:example";
  record.run(
    9,
    deity,
    "Example",
    "example",
    "deities",
    "deity",
    "example.json",
  );
  const worship = {
    kind: "build_condition",
    label: "worships Example",
    name_range: { start: 9, end: 16 },
    condition: {
      kind: "divine",
      requirement: { kind: "worships", deity: { record_key: deity } },
    },
  };
  const exclusion = {
    kind: "build_condition",
    label: "does not worship Example",
    condition: {
      kind: "divine",
      requirement: { kind: "does_not_worship", deity },
    },
  };
  prepare({ kind: "any", value: [leaf(worship), leaf(exclusion)] });
  publish(0, { reference: 9 }, "/children/0");
  const conditions = JSON.parse(invoke("snapshot", workspace, catalog));
  assert.deepEqual(conditions.clauses[0].links, [
    {
      path: "/children/0",
      target: deity,
      label: "worships Example",
      evidence: "worships",
    },
  ]);

  db.prepare("UPDATE records SET source_type = 'spell' WHERE key = ?").run(key);
  prepare({
    kind: "all",
    value: [{ kind: "not", value: leaf(prose) }, leaf(ordinary)],
  });
  publish(0, { source: 7 }, "/children/1");
  const nested = JSON.parse(invoke("snapshot", workspace, catalog));
  assert.deepEqual(nested.clauses[0].unresolved, ["Shield Block"]);
  assert.equal(nested.clauses[0].links[0].target, ordinary.record_key);
  prepare(leaf(prose), leaf(prose));
  assert.equal(
    compare(after, snapshot("ineligible")).mappings[0].status,
    "ineligible",
  );

  const action = "actionspf2e:QDW9H8XLIjuW2fE4";
  const wrongKind = "actionspf2e:wrong-kind";
  const wrongPack = "classfeatures:wrong-pack";
  writeFileSync(
    catalog,
    JSON.stringify({
      status: "ok",
      data: {
        mappings: {
          spellstrike: action,
          "wrong kind": wrongKind,
          "wrong pack": wrongPack,
        },
      },
    }),
  );
  record.run(
    4,
    action,
    "Spellstrike",
    "spellstrike",
    "actionspf2e",
    "action",
    "action.json",
  );
  record.run(
    5,
    wrongKind,
    "Wrong Kind",
    "wrong kind",
    "actionspf2e",
    "feat",
    "wrong-kind.json",
  );
  record.run(
    6,
    wrongPack,
    "Wrong Pack",
    "wrong pack",
    "classfeatures",
    "action",
    "wrong-pack.json",
  );
  const statuses = () =>
    Object.fromEntries(
      JSON.parse(invoke("snapshot", workspace, catalog)).mappings.map(
        ({ phrase, status }) => [phrase, status],
      ),
    );
  assert.deepEqual(statuses(), {
    spellstrike: "present",
    "wrong kind": "ineligible",
    "wrong pack": "ineligible",
  });
  db.prepare("UPDATE artifact_context SET context_json = ?").run(
    JSON.stringify({
      ...context,
      reference_preparation: {
        source_package: "pf2e",
        pack_systems: { actionspf2e: "other-system" },
      },
    }),
  );
  assert.equal(statuses().spellstrike, "ineligible");

  const secondOwner = "feats-srd:second-owner";
  for (const [id, recordKey, name] of [
    [10, secondOwner, "Second owner"],
    [11, "feats-srd:druid-companion", "Companion (Druid)"],
    [12, "feats-srd:ranger-companion", "Companion (Ranger)"],
  ]) {
    record.run(
      id,
      recordKey,
      name,
      name.toLowerCase(),
      "feats-srd",
      "feat",
      "companion.json",
    );
  }
  const scoped = {
    [owner]: {
      companion: {
        target: "feats-srd:druid-companion",
        title: "Companion (Druid)",
      },
    },
    [secondOwner]: {
      companion: {
        target: "feats-srd:ranger-companion",
        title: "Companion (Ranger)",
      },
    },
  };
  const writeScopedCatalog = (scoped) =>
    writeFileSync(
      catalog,
      JSON.stringify({ status: "ok", data: { mappings: {}, scoped } }),
    );
  writeScopedCatalog(scoped);
  const beforeScoped = snapshot("scoped-unused");

  prepare(
    leaf({
      kind: "record",
      record_key: scoped[owner].companion.target,
      label: "Companion",
      evidence: "qualified_title",
    }),
  );
  publish(0, { source: 11 });
  db.prepare(
    "UPDATE records SET name_lookup_key = 'renamed' WHERE record_id = 12",
  ).run();
  const afterScoped = snapshot("scoped-published");
  const changesByOwner = Object.fromEntries(
    compare(beforeScoped, afterScoped).mappingChanges.map(
      ({ before, after }) => [
        after.owner,
        [before.status, before.uses, after.status, after.uses],
      ],
    ),
  );
  assert.deepEqual(changesByOwner, {
    [owner]: ["present", 0, "present", 1],
    [secondOwner]: ["present", 0, "renamed", 0],
  });
  prepare(
    leaf({
      kind: "record",
      record_key: scoped[owner].companion.target,
      label: "Companion",
      evidence: "qualified_identity",
    }),
  );
  publish(0, { source: 11 });
  assert.deepEqual(
    compare(afterScoped, snapshot("scoped-identity")).mappingChanges,
    [],
  );
  writeScopedCatalog({
    [secondOwner]: scoped[secondOwner],
    [owner]: scoped[owner],
  });
  const reordered = compare(afterScoped, snapshot("scoped-reordered"));
  assert.equal(reordered.before.catalogSha256, reordered.after.catalogSha256);
  writeScopedCatalog({ [secondOwner]: scoped[secondOwner] });
  const removed = compare(afterScoped, snapshot("scoped-removed"));
  assert.notEqual(removed.before.catalogSha256, removed.after.catalogSha256);
  assert.equal(removed.mappingChanges[0].before.owner, owner);
  assert.equal(removed.mappingChanges[0].after, null);
});
