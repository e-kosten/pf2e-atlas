import type { ProgressionBrowseCategory, ProgressionSubject } from "../generated/atlas";
import type { AtlasSearchParams } from "./urlState";

export type ProgressionFocus =
  | {
      provider: string;
      contributor: string;
      decision: string;
      role: "offers" | "conditional_grants";
      target: string;
    }
  | {
      provider: string;
      contributor?: undefined;
      decision: string;
      role: "offers" | "grants" | "conditional_grants";
      target: string;
    };

export type ProgressionMode = "list" | "graph";

// The same scoped target is used by both views and both hosts.
export type ProgressionTarget = ProgressionSubject & { visit_scope?: string };

export type ProgressionResults = { text: string; category: ProgressionBrowseCategory };
export type ProgressionResultsOrigin = { visit: string; results: ProgressionResults };

export const browseCategories = [
  "skills",
  "feats",
  "classes",
  "archetypes",
  "ancestries",
  "companions",
] as const;

export function limitProgressionText(value: string): string {
  return Array.from(value).slice(0, 180).join("");
}

export function progressionResults(search: AtlasSearchParams): ProgressionResults {
  return {
    text:
      typeof search.q === "string"
        ? limitProgressionText(search.q.trim()).trimEnd()
        : "",
    category:
      browseCategories.find((category) => category === search.browse) ?? "skills",
  };
}

export function progressionResultsSearch(
  results?: ProgressionResults,
): AtlasSearchParams {
  return {
    ...(results?.text ? { q: results.text } : {}),
    ...(results && results.category !== "skills" ? { browse: results.category } : {}),
  };
}

export type ProgressionLocation =
  | {
      subject?: ProgressionTarget;
      mode?: ProgressionMode;
      focus?: ProgressionFocus;
      results?: ProgressionResults;
      invalid?: false;
    }
  | { invalid: true };

const subjectByteLimit = 4096;
const urlAlphabet = /^[A-Za-z0-9_-]+$/;

function encodeKey(key: string) {
  const bytes = new TextEncoder().encode(key);
  if (!bytes.length || bytes.length > subjectByteLimit)
    throw new RangeError("Invalid progression key length");
  return btoa(String.fromCharCode(...bytes))
    .replace(/\+/g, "-")
    .replace(/\//g, "_")
    .replace(/=+$/, "");
}

function decodeKey(encoded: unknown) {
  if (
    typeof encoded !== "string" ||
    encoded.length > Math.ceil((subjectByteLimit * 4) / 3) ||
    !urlAlphabet.test(encoded)
  )
    return;
  try {
    const raw = atob(encoded.replace(/-/g, "+").replace(/_/g, "/"));
    if (raw.length > subjectByteLimit) return;
    const key = new TextDecoder("utf-8", { fatal: true }).decode(
      Uint8Array.from(raw, (character) => character.charCodeAt(0)),
    );
    if (encodeKey(key) === encoded) return key;
  } catch {
    return;
  }
}

export function progressionSearch(
  subject: ProgressionTarget,
  mode?: ProgressionMode,
  focus?: ProgressionFocus,
): AtlasSearchParams {
  return {
    ...(subject.kind === "record"
      ? { record: subject.record_key }
      : { [subject.kind]: encodeKey(subject.key) }),
    ...(subject.visit_scope ? { scope: encodeKey(subject.visit_scope) } : {}),
    ...(mode ? { view: mode } : {}),
    ...(focus && subject.kind === "record" && subject.record_key === focus.provider
      ? {
          contributor: focus.contributor,
          decision: focus.decision,
          role: focus.role,
          target: focus.target,
        }
      : {}),
  };
}

export function progressionLocation(search: AtlasSearchParams): ProgressionLocation {
  const {
    record,
    requirement,
    choice,
    pool,
    scope,
    view,
    decision,
    contributor,
    role,
    target,
  } = search;
  let focus: ProgressionFocus | undefined;
  if ([decision, contributor, role, target].some((value) => value !== undefined)) {
    const validKey = (key: unknown): key is string =>
      typeof key === "string" &&
      key.length <= subjectByteLimit &&
      /^[^:/\s]+:[^:/\s]+$/.test(key);
    if (
      contributor === undefined &&
      validKey(record) &&
      validKey(target) &&
      record !== target &&
      typeof decision === "string" &&
      decision.length <= subjectByteLimit &&
      /^spell\/[a-zA-Z0-9_:.-]+\/\[\d+,\d+,\d+,-1\]$/.test(decision) &&
      (role === "grants" || role === "offers" || role === "conditional_grants")
    ) {
      focus = { provider: record, decision, role, target };
    } else {
      if (
        !validKey(record) ||
        !validKey(contributor) ||
        !validKey(target) ||
        new Set([record, contributor, target]).size !== 3 ||
        typeof decision !== "string" ||
        decision.length > subjectByteLimit ||
        !/^\/[A-Za-z0-9_/-]+$/.test(decision) ||
        (role !== "offers" && role !== "conditional_grants")
      )
        return { invalid: true };
      focus = { provider: record, contributor, target, decision, role };
    }
  }
  if (view !== undefined && view !== "graph" && view !== "list")
    return { invalid: true };
  const subjects = [record, requirement, choice, pool].filter(
    (value) => value !== undefined,
  );
  if (!subjects.length && scope === undefined)
    return { results: progressionResults(search) };
  if (subjects.length !== 1) return { invalid: true };
  const context = scope === undefined ? undefined : decodeKey(scope);
  if (scope !== undefined && !context) return { invalid: true };
  const binding = context ? { visit_scope: context } : {};
  if (record !== undefined) {
    if (
      typeof record !== "string" ||
      !/^[^:/\s]+:[^:/\s]+$/.test(record) ||
      new TextEncoder().encode(record).length > subjectByteLimit
    )
      return { invalid: true };
    return {
      subject: { kind: "record", record_key: record, ...binding },
      mode: view,
      ...(focus ? { focus } : {}),
    };
  }
  const key = decodeKey(subjects[0]);
  if (!key) return { invalid: true };
  if (pool !== undefined)
    return { subject: { kind: "pool", key, ...binding }, mode: view };
  if (choice !== undefined)
    return { subject: { kind: "choice", key, ...binding }, mode: view };
  return { subject: { kind: "requirement", key, ...binding }, mode: view };
}
