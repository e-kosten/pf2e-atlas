import type { ProgressionBrowseCategory, ProgressionSubject } from "../generated/atlas";
import type { AtlasSearchParams } from "./urlState";

export type ProgressionFocus = {
  provider: string;
  contributor: string;
  decision: string;
  role: "offers" | "conditional_grants";
  target: string;
};

export type ProgressionMode = "list" | "graph";

export type ProgressionResults = { text: string; category: ProgressionBrowseCategory };
export type ProgressionResultsOrigin = { visit: string; results: ProgressionResults };

export const browseCategories = [
  "skills",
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
      subject?: ProgressionSubject;
      mode?: ProgressionMode;
      focus?: ProgressionFocus;
      results?: ProgressionResults;
      invalid?: false;
    }
  | { invalid: true };

const subjectByteLimit = 4096;
const urlAlphabet = /^[A-Za-z0-9_-]+$/;

function encodeRequirement(key: string) {
  const bytes = new TextEncoder().encode(key);
  return btoa(String.fromCharCode(...bytes))
    .replace(/\+/g, "-")
    .replace(/\//g, "_")
    .replace(/=+$/, "");
}

export function progressionSearch(
  subject: ProgressionSubject,
  mode?: ProgressionMode,
  focus?: ProgressionFocus,
): AtlasSearchParams {
  return {
    ...(subject.kind === "record"
      ? { record: subject.record_key }
      : { requirement: encodeRequirement(subject.key) }),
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
  const { record, requirement, view, decision, contributor, role, target } = search;
  let focus: ProgressionFocus | undefined;
  if ([decision, contributor, role, target].some((value) => value !== undefined)) {
    const validKey = (key: unknown): key is string =>
      typeof key === "string" &&
      key.length <= subjectByteLimit &&
      /^[^:/\s]+:[^:/\s]+$/.test(key);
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
  if (view !== undefined && view !== "graph" && view !== "list")
    return { invalid: true };
  if (record !== undefined) {
    if (
      requirement !== undefined ||
      typeof record !== "string" ||
      !/^[^:/\s]+:[^:/\s]+$/.test(record)
    )
      return { invalid: true };
    return {
      subject: { kind: "record", record_key: record },
      mode: view,
      ...(focus ? { focus } : {}),
    };
  }
  if (requirement === undefined) return { results: progressionResults(search) };
  if (
    typeof requirement !== "string" ||
    requirement.length > Math.ceil((subjectByteLimit * 4) / 3) ||
    !urlAlphabet.test(requirement)
  )
    return { invalid: true };
  try {
    const raw = atob(requirement.replace(/-/g, "+").replace(/_/g, "/"));
    if (raw.length > subjectByteLimit) return { invalid: true };
    const key = new TextDecoder("utf-8", { fatal: true }).decode(
      Uint8Array.from(raw, (character) => character.charCodeAt(0)),
    );
    if (encodeRequirement(key) !== requirement) return { invalid: true };
    return { subject: { kind: "requirement", key }, mode: view };
  } catch {
    return { invalid: true };
  }
}
