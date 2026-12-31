import { QueryClient } from "@tanstack/react-query";
import { createMemoryHistory } from "@tanstack/react-router";
import { createAtlasRouter } from "../../app/router";
import {
  restoreEmbeddedPosition,
  type EmbeddedBookmark,
} from "./embeddedProgressionVisit";
import {
  progressionVisitKey,
  retainProgressionVisit,
  scopeProgressionVisit,
  discardProgressionVisits,
} from "./progressionVisit";
import { rootNavigation } from "./useReferenceReading";

const reader = rootNavigation("feats:Adopted");
const input = {
  owner: "reader1",
  visit: "inner2",
  generation: "generation",
  mode: "list" as const,
  reader,
};
const bookmark: EmbeddedBookmark = {
  ...input,
  subject: { kind: "pool", key: "pool:elf", visit_scope: "path:a" },
  mode: "graph",
};

it("distinguishes a first entry from an expired inner visit with no valid bookmark", () => {
  expect(restoreEmbeddedPosition({ ...input, visit: input.owner })).toEqual({
    mode: "list",
    subject: { kind: "record", record_key: reader.record_key },
  });
  expect(
    restoreEmbeddedPosition({ ...input, visit: input.owner, isInner: true }),
  ).toBeUndefined();
  expect(restoreEmbeddedPosition(input)).toBeUndefined();
  for (const mismatch of [
    { generation: "another" },
    { owner: "another" },
    { visit: "another" },
    { reader: rootNavigation("feats:Other") },
    { subject: { ...bookmark.subject, visit_scope: "oversized".repeat(512) } },
    { subject: { ...bookmark.subject, record_key: "extra:identity" } },
  ]) {
    expect(
      restoreEmbeddedPosition({ ...input, bookmark: { ...bookmark, ...mismatch } }),
    ).toBeUndefined();
  }
});

it.each(["reader", "ability"])(
  "rehydrates only the scoped %s path and mode after eviction",
  (host) => {
    const router = createAtlasRouter(createMemoryHistory());
    const duplicate = createAtlasRouter(createMemoryHistory());
    const client = new QueryClient();
    const owner = host + "-instance";
    const reader =
      host === "reader"
        ? input.reader
        : {
            ...input.reader,
            embedded_path: [
              { collection: "items", identity: { SnapshotLocal: { index: 3 } } },
            ],
            source_fingerprint: "ability-copy",
          };
    const scoped = scopeProgressionVisit(router, input.visit);
    const key = progressionVisitKey(scoped, input.generation, reader, "position");
    const saved = { ...bookmark, owner, reader };
    const release = retainProgressionVisit(
      router,
      client,
      scoped,
      input.generation,
      reader,
    );
    client.setQueryData(key, saved);
    release();
    expect(
      client.getQueryData(
        progressionVisitKey(
          scopeProgressionVisit(duplicate, input.visit),
          input.generation,
          reader,
          "position",
        ),
      ),
    ).toBeUndefined();
    for (let n = 0; n < 18; n++) {
      const visit = scopeProgressionVisit(router, "later-" + n);
      retainProgressionVisit(router, client, visit, input.generation, reader)();
    }
    expect(client.getQueryData(key)).toBeUndefined();
    const restored = restoreEmbeddedPosition({
      ...input,
      owner,
      reader,
      bookmark: structuredClone(saved),
    });
    expect(restored).toEqual({
      subject: bookmark.subject,
      mode: "graph",
      restored: true,
    });
    if (host === "ability")
      expect(
        restoreEmbeddedPosition({ ...input, owner, bookmark: saved }),
      ).toBeUndefined();
    discardProgressionVisits(router, client);
  },
);
