#!/usr/bin/env node
import { readFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import { gunzipSync } from "node:zlib";

// These are review leads. Reading a spell link or a matching sentence does not establish a grant.
const leads =
  /\b(?:you\s+(?:can\s+cast|(?:gain|learn|add)\b.{0,110}\b(?:spells?|cantrips?|rituals?|repertoire|spellbook))|\b(?:choose|add)\s+(?:one|two|three|an? additional)\b.{0,60}\b(?:cantrips?|spells?)|granted spells|standard psi cantrips|unique psi cantrips|bloodline spells|sorcerous gifts|muse spell|initial revelation)\b/iu;

function snapshot(path) {
  const db = new DatabaseSync(path, { readOnly: true });
  try {
    db.exec("BEGIN");
    const context = db.prepare("SELECT context_json FROM artifact_context WHERE singleton=1").get();
    if (!context) throw new Error("Workspace has no published references");
    const reference = JSON.parse(context.context_json);
    const occurrences = db.prepare(`
      SELECT r.key AS owner, o.owners_json AS owners, o.field_path AS field,
             o.kind, o.origin, o.authored_target AS authoredTarget,
             t.key AS target
      FROM relationship_occurrences o JOIN records r USING (record_id)
      LEFT JOIN records t ON t.record_id=o.target_record_id
      WHERE (t.source_type='spell' OR o.authored_target LIKE '%pf2e.spells-srd.%')
        AND (o.origin='content' OR o.kind='DeclaredGrant')
        AND (r.source_type IN ('feat','heritage','ancestry','class','background') OR r.pack_id='journals')
      ORDER BY r.key, o.owners_json, o.field_path, o.ordinal
    `).all();
    const byField = new Map();
    const byOwner = new Map();
    for (const hit of occurrences) {
      const identity = JSON.stringify([hit.owner, hit.owners, hit.field]);
      if (hit.origin === "structured") {
        group(byOwner, hit.owner, hit);
      } else {
        group(byField, identity, hit);
      }
    }
    const candidates = [];
    const reportedStructured = new Set();
    const fields = db.prepare(`
      SELECT r.key AS owner, r.name, r.source_path AS sourcePath,
             r.publication_title AS publication, r.publication_remaster AS remaster,
             c.owners_json AS owners, c.field_path AS field, c.authored_markup_sha256 AS fingerprint,
             c.html_gzip AS gzip
      FROM prepared_content c JOIN records r USING(record_id)
      WHERE c.published=1 AND c.html_gzip IS NOT NULL AND
            (r.source_type IN ('feat','heritage','ancestry','class','background') OR r.pack_id='journals')
        AND c.field_path IN ('/system/description/value','/text/content')
      ORDER BY r.key,c.owners_json,c.field_path
    `);
    for (const { gzip, ...field } of fields.iterate()) {
      const links = byField.get(JSON.stringify([field.owner, field.owners, field.field])) ?? [];
      const paragraphs = gunzipSync(gzip).toString("utf8")
        .split(/<\/(?:p|li|h[1-6]|tr)>/iu)
        .map((text) => text.replace(/<[^>]+>/gu, " ").replace(/\s+/gu, " ").trim())
        .filter((text) => leads.test(text));
      const structured = byOwner.get(field.owner) ?? [];
      if (!links.length && !paragraphs.length && !structured.length) continue;
      if (structured.length) reportedStructured.add(field.owner);
      candidates.push({ ...field, owners: JSON.parse(field.owners), paragraphs, links, structured });
    }
    const metadata = db.prepare(`
      SELECT key AS owner, name, source_path AS sourcePath, publication_title AS publication,
             publication_remaster AS remaster
      FROM records WHERE key=?
    `);
    for (const [owner, structured] of byOwner) {
      if (reportedStructured.has(owner)) continue;
      const fields = new Map();
      for (const hit of structured) group(fields, JSON.stringify([hit.owners, hit.field]), hit);
      for (const hits of fields.values()) {
        const [{ owners, field }] = hits;
        candidates.push({
          ...metadata.get(owner), owners: JSON.parse(owners), field,
          fingerprint: null, paragraphs: [], links: [], structured: hits,
        });
      }
    }
    db.exec("COMMIT");
    return { source: reference.source_revision ?? reference.source_fingerprint, candidates };
  } finally {
    db.close();
  }
}

function group(groups, key, entry) {
  const values = groups.get(key);
  if (values) values.push(entry);
  else groups.set(key, [entry]);
}

function compare(beforeFile, afterFile) {
  const before = JSON.parse(readFileSync(beforeFile, "utf8"));
  const after = JSON.parse(readFileSync(afterFile, "utf8"));
  const byField = (report) => new Map(report.candidates.map((entry) =>
    [JSON.stringify([entry.owner, entry.owners, entry.field]), entry]));
  const prior = byField(before);
  const current = byField(after);
  const changes = [];
  for (const key of [...new Set([...prior.keys(), ...current.keys()])].sort()) {
    const left = prior.get(key) ?? null;
    const right = current.get(key) ?? null;
    if (JSON.stringify(left) !== JSON.stringify(right)) changes.push({ before: left, after: right });
  }
  return { before: before.source, after: after.source, changes };
}

const [command, ...args] = process.argv.slice(2);
try {
  let report;
  if (command === "snapshot" && args.length === 1) report = snapshot(args[0]);
  else if (command === "compare" && args.length === 2) report = compare(...args);
  else throw new Error("Usage: spell-access-audit.mjs snapshot WORKSPACE | compare BEFORE.json AFTER.json");
  process.stdout.write(`${JSON.stringify(report, null, 2)}\n`);
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
