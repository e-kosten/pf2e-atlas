import { hashKey } from "@tanstack/react-query";
import {
  progressionLocation,
  progressionSearch,
  type ProgressionMode,
  type ProgressionTarget,
} from "../../app/progressionLocation";
import type { RecordNavigationView } from "../../generated/atlas";

// The outer URL identifies a reader, never its nested progression. Persist
// enough to resolve the path after expiry, keeping the canvas in the cache.
export type EmbeddedBookmark = {
  visit: string;
  owner: string;
  reader: RecordNavigationView;
  generation: string;
  subject: ProgressionTarget;
  mode: ProgressionMode;
  previousIndex?: number;
  followed?: boolean;
};

export type EmbeddedPosition = Pick<
  EmbeddedBookmark,
  "subject" | "mode" | "previousIndex" | "followed"
> & {
  restored?: boolean;
};

export function restoreEmbeddedPosition({
  isInner,
  visit,
  owner,
  reader,
  generation,
  bookmark,
  mode,
}: {
  visit: string;
  owner: string;
  reader: RecordNavigationView;
  generation: string;
  bookmark?: EmbeddedBookmark;
  isInner?: boolean;
  mode: ProgressionMode;
}): EmbeddedPosition | undefined {
  if (!bookmark)
    return !isInner && visit === owner
      ? { subject: { kind: "record", record_key: reader.record_key }, mode }
      : undefined;
  if (
    visit !== bookmark.visit ||
    owner !== bookmark.owner ||
    generation !== bookmark.generation ||
    hashKey([reader]) !== hashKey([bookmark.reader]) ||
    (bookmark.mode !== "list" && bookmark.mode !== "graph")
  )
    return;
  try {
    const restored = progressionLocation(
      progressionSearch(bookmark.subject, bookmark.mode),
    );
    if (
      restored.invalid ||
      !restored.subject ||
      hashKey([restored.subject]) !== hashKey([bookmark.subject])
    )
      return;
    return {
      subject: restored.subject,
      mode: bookmark.mode,
      previousIndex: bookmark.previousIndex,
      followed: bookmark.followed,
      restored: true,
    };
  } catch {
    // A malformed history entry cannot stand in for a first visit.
    return;
  }
}
