#!/usr/bin/env node
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";

// Older snapshots could omit published links and report zero alias uses.
const snapshotFormat = 3;

const targetTypes = new Set([
  "feat",
  "heritage",
  "ancestry",
  "class",
  "background",
  "deity",
]);

function readClauses(db) {
  // A prerequisite points to the owner. Its source is either a record or
  // a requirement that can itself name a record, such as a specific spell.
  const published = new Map(
    db
      .prepare(
        `
    SELECT r.key AS owner, o.field_path AS field, o.occurrence_path AS path,
           target.key AS target
    FROM progression_edges o
    JOIN records r ON r.record_id = o.owner_record_id
    JOIN records target
      ON target.record_id = coalesce(o.source_record_id, o.referenced_record_id)
    WHERE o.kind = 'prerequisite'
  `,
      )
      .all()
      .map(({ owner, field, path, target }) => [
        JSON.stringify([owner, field, path]),
        target,
      ]),
  );
  const clauses = db
    .prepare(
      `
    SELECT r.key AS owner, r.name, r.source_path AS sourcePath,
           json_extract(clause.value, '$.locator.field') AS field,
           json_extract(clause.value, '$.expression') AS expression,
           CAST(clause.key AS INTEGER) AS requirementIndex
    FROM record_progression p
    JOIN records r USING (record_id), json_each(p.requirements_json) clause
    ORDER BY r.key, CAST(clause.key AS INTEGER)
  `,
    )
    .all()
    .map(({ expression, requirementIndex, ...owner }) => {
      const tree = JSON.parse(expression);
      const links = [];
      const unresolved = [];
      const prefix = `/requirements/${requirementIndex}/expression`;
      function visit(condition, path) {
        if (condition.kind === "all" || condition.kind === "any") {
          condition.value.forEach((child, i) =>
            visit(child, `${path}/children/${i}`),
          );
          return;
        }
        if (condition.kind === "not") {
          visit(condition.value, `${path}/children/0`);
          return;
        }
        if (condition.kind !== "test")
          throw new Error("Expected a prepared prerequisite condition");
        const node = condition.value;
        if (node.kind === "casting" && !node.evidence)
          throw new Error("Missing prepared casting evidence");
        const key = JSON.stringify([owner.owner, owner.field, prefix + path]);
        const target = published.get(key);
        if (target !== undefined) {
          published.delete(key);
          const casting = node.kind === "casting" ? node.evidence : null;
          const authoredName = casting
            ? castingOperandName(casting)
            : undefined;
          links.push({
            path,
            target,
            label: casting ? casting.name : node.label,
            ...(authoredName === undefined ? {} : { authoredName }),
            evidence:
              node.requirement?.kind ??
              node.evidence ??
              node.condition?.requirement?.kind ??
              node.kind,
          });
        }
        if (node.kind === "unresolved") unresolved.push(node.text);
      }
      visit(tree, "");
      return { ...owner, expression: tree, links, unresolved };
    });
  if (published.size > 0)
    throw new Error(
      "Published prerequisite occurrence has no matching expression",
    );
  return clauses;
}

function castingOperandName(evidence) {
  const { label, operand_range: operand, text_range: name } = evidence;
  if (
    typeof label !== "string" ||
    !operand ||
    !name ||
    name.start < operand.start ||
    name.end > operand.end ||
    name.start >= name.end
  )
    return undefined;
  const bytes = Buffer.from(label, "utf8");
  if (bytes.length !== operand.end - operand.start) return undefined;
  return bytes
    .subarray(name.start - operand.start, name.end - operand.start)
    .toString("utf8");
}

function normalizeTitle(text) {
  return Array.from(text.replaceAll("’", "'").normalize("NFC"), (character) =>
    character.toLowerCase(),
  )
    .join("")
    .trim()
    .replace(/\s+/gu, " ")
    .normalize("NFC");
}

function mappingIdentity({ owner, phrase }) {
  return JSON.stringify([owner ?? null, phrase]);
}

function readMappings(db, context, clauses, pairs) {
  const records = db
    .prepare(
      `
    SELECT r.key, r.name, replace(r.name_lookup_key, '’', '''') AS title,
           r.pack_id AS pack, r.document_kind AS documentKind,
           r.source_type AS type, a.category, r.source_path AS sourcePath
    FROM records r LEFT JOIN ability_projection a ON a.root_record_id = r.record_id
    ORDER BY r.key
  `,
    )
    .all();
  const byKey = new Map(records.map((record) => [record.key, record]));
  const globalUses = new Map();
  const scopedUses = new Map();
  for (const clause of clauses) {
    for (const { target, evidence, label, authoredName } of clause.links) {
      if (evidence === "reviewed_mapping") {
        globalUses.set(target, (globalUses.get(target) ?? 0) + 1);
      }
      const scope =
        evidence === "qualified_title" || evidence === "qualified_identity"
          ? label
          : evidence === "named_spell"
            ? authoredName
            : undefined;
      if (typeof scope === "string") {
        const key = JSON.stringify([
          clause.owner,
          normalizeTitle(scope),
          target,
        ]);
        scopedUses.set(key, (scopedUses.get(key) ?? 0) + 1);
      }
    }
  }
  const reference = context.reference_preparation;
  const applies = (record) =>
    record.documentKind === "Item" &&
    record.pack !== "bestiary-ability-glossary-srd" &&
    reference?.source_package === "pf2e" &&
    (!Object.hasOwn(reference.pack_systems ?? {}, record.pack) ||
      reference.pack_systems[record.pack] === "pf2e");
  const scopedFeat = (record) => applies(record) && record.type === "feat";
  const scopedTarget = (record) =>
    (record.pack === "spells-srd" &&
      applies(record) &&
      record.type === "spell") ||
    (scopedFeat(record) &&
      (record.pack === "feats-srd" ||
        (record.pack === "classfeatures" &&
          record.category === "classfeature")));

  return pairs.map(([phrase, target, owner, title]) => {
    const record = byKey.get(target) ?? null;
    const ownerRecord = owner ? byKey.get(owner) : undefined;
    const expectedTitle = title ? normalizeTitle(title) : phrase;
    let status = "present";
    if (!record || (owner && !ownerRecord)) status = "missing";
    else if (record.title !== expectedTitle) status = "renamed";
    else if (
      owner
        ? !scopedTarget(record) ||
          !scopedFeat(ownerRecord) ||
          ownerRecord.pack !== "feats-srd"
        : !applies(record) ||
          !(record.pack === "actionspf2e"
            ? record.type === "action"
            : targetTypes.has(record.type))
    )
      status = "ineligible";
    return {
      ...(owner ? { owner, title } : {}),
      phrase,
      target,
      status,
      record,
      uses:
        (owner
          ? scopedUses.get(JSON.stringify([owner, phrase, target]))
          : globalUses.get(target)) ?? 0,
      candidates: records.filter(
        ({ title }) => title === phrase || title === expectedTitle,
      ),
    };
  });
}

function isObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function sortedEntries(object) {
  return Object.entries(object).sort(([left], [right]) =>
    left < right ? -1 : left > right ? 1 : 0,
  );
}

function snapshot(path, catalogPath) {
  const catalog = JSON.parse(readFileSync(catalogPath, "utf8"));
  const mappingsByPhrase = catalog.data?.mappings;
  const scoped = catalog.data?.scoped === undefined ? {} : catalog.data.scoped;
  if (
    catalog.status !== "ok" ||
    !isObject(mappingsByPhrase) ||
    !Object.values(mappingsByPhrase).every((key) => typeof key === "string") ||
    !isObject(scoped) ||
    !Object.values(scoped).every(
      (entries) =>
        isObject(entries) &&
        Object.values(entries).every(
          (entry) =>
            isObject(entry) &&
            typeof entry.target === "string" &&
            typeof entry.title === "string",
        ),
    )
  )
    throw new Error(
      "Expected a catalog from atlas-dev source prerequisite-mappings",
    );
  const entries = [
    ...sortedEntries(mappingsByPhrase),
    ...sortedEntries(scoped).flatMap(([owner, entries]) =>
      sortedEntries(entries).map(([phrase, { target, title }]) => [
        phrase,
        target,
        owner,
        title,
      ]),
    ),
  ];
  const db = new DatabaseSync(path, { readOnly: true });
  try {
    db.exec("BEGIN");
    const contextRow = db
      .prepare("SELECT context_json FROM artifact_context WHERE singleton = 1")
      .get();
    if (!contextRow)
      throw new Error("Workspace has no published reference artifact");
    const context = JSON.parse(contextRow.context_json);
    const clauses = readClauses(db);
    const mappings = readMappings(db, context, clauses, entries);
    db.exec("COMMIT");
    return {
      format: snapshotFormat,
      source: {
        revision: context.source_revision ?? null,
        fingerprint: context.source_fingerprint,
        progressionRecipe: context.progression_recipe,
      },
      catalogSha256: createHash("sha256")
        .update(JSON.stringify(entries))
        .digest("hex"),
      mappings,
      clauses,
    };
  } finally {
    db.close();
  }
}

function diff(before, after, identity, equal) {
  const previous = new Map(before.map((entry) => [identity(entry), entry]));
  const current = new Map(after.map((entry) => [identity(entry), entry]));
  return [...new Set([...previous.keys(), ...current.keys()])]
    .sort()
    .flatMap((key) => {
      const left = previous.get(key) ?? null;
      const right = current.get(key) ?? null;
      return equal(left, right) ? [] : [{ before: left, after: right }];
    });
}

function linkRows(clauses) {
  return clauses.flatMap(({ owner, name, sourcePath, field, links }) =>
    links.map((link) => ({ owner, name, sourcePath, field, ...link })),
  );
}

function compare(beforePath, afterPath) {
  const [before, after] = [beforePath, afterPath].map((path) =>
    JSON.parse(readFileSync(path, "utf8")),
  );
  if (before.format !== snapshotFormat || after.format !== snapshotFormat)
    throw new Error(
      "Unsupported progression audit snapshot format. Regenerate both snapshots with the script from each checkout.",
    );
  const links = diff(
    linkRows(before.clauses),
    linkRows(after.clauses),
    ({ owner, field, path }) => JSON.stringify([owner, field, path]),
    (left, right) => left?.target === right?.target,
  );
  return {
    before: { ...before.source, catalogSha256: before.catalogSha256 },
    after: { ...after.source, catalogSha256: after.catalogSha256 },
    counts: {
      added: links.filter(({ before }) => before === null).length,
      removed: links.filter(({ after }) => after === null).length,
      changed: links.filter(({ before, after }) => before && after).length,
    },
    links,
    expressions: diff(
      before.clauses,
      after.clauses,
      ({ owner, field }) => JSON.stringify([owner, field]),
      (left, right) =>
        JSON.stringify(left?.expression) === JSON.stringify(right?.expression),
    ),
    mappings: after.mappings,
    mappingChanges: diff(
      before.mappings,
      after.mappings,
      mappingIdentity,
      (left, right) => JSON.stringify(left) === JSON.stringify(right),
    ),
  };
}

const [command, ...args] = process.argv.slice(2);
try {
  let result;
  if (command === "snapshot" && args.length === 2) result = snapshot(...args);
  else if (command === "compare" && args.length === 2)
    result = compare(...args);
  else
    throw new Error(
      "Usage: progression-audit.mjs snapshot WORKSPACE MAPPINGS.json | compare BEFORE.json AFTER.json",
    );
  process.stdout.write(`${JSON.stringify(result, null, 2)}\n`);
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
