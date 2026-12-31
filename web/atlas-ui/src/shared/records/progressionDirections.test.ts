import { QueryClient } from "@tanstack/react-query";
import { expect, it, vi } from "vitest";
import { getProgressionDirections } from "../../api/atlasApi";
import { DirectionDemand, loadDirections } from "./progressionDirections";
import { isArtifactGenerationChanged } from "../queries/referenceQueries";
import type { ProgressionDirectionVisit } from "../../generated/atlas";

vi.mock("../../api/atlasApi", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../api/atlasApi")>()),
  getProgressionDirections: vi.fn(),
}));

const read = { queryKey: ["full-page"], fetch: vi.fn() };
const target = {
  kind: "record",
  record_key: "feats:one",
  visit_scope: "slot1",
} as const;
const second = { ...target, visit_scope: "slot2" };
const page = {
  links: [],
  contributions: [],
  facts: [],
  record_routes: [],
  next_offset: null,
};
const direct = {
  id: "answer",
  title: "Answer",
  context: [],
  navigation: {
    record_key: "answer",
    embedded_path: [],
    field: null,
    passage: null,
    source_fingerprint: null,
  },
  routes: [
    {
      kind: "offer",
      id: "offer",
      label: "Offer",
      provider: target.record_key,
      target: "answer",
      mechanism: { kind: "build_choice", picks: 1 },
    },
  ],
  requirements: { kind: "included", tree: [], witnesses: [] },
} satisfies import("../../generated/atlas").ProgressionAccessEntryView;
function setup() {
  const client = new QueryClient();
  const demand = new DirectionDemand(client, "g");
  const failed = new Set<string>();
  function respond(...visits: ProgressionDirectionVisit[]) {
    vi.mocked(getProgressionDirections).mockResolvedValueOnce({
      artifact_generation: "g",
      visits,
    });
    return loadDirections(client, demand.next(failed), () => true, failed);
  }
  return { client, demand, failed, respond };
}
it("deduplicates exact record visits, keeps distinct slots, and chunks on count and encoded bytes", () => {
  const { client, demand, failed } = setup();
  for (const t of [target, second, target])
    for (const dir of ["up", "down"] as const) demand.page(t, "graph", dir, read);
  expect(demand.visits.size).toBe(2);
  const bytes = new DirectionDemand(client, "g");
  for (let i = 0; i < 60; i++) {
    demand.page({ ...target, record_key: String(i) }, "graph", "up", read);
    bytes.page(
      { ...target, visit_scope: String(i) + '"'.repeat(4094) },
      "graph",
      "up",
      read,
    );
  }
  expect(demand.next(failed).visits).toHaveLength(32);
  const batch = bytes.next(failed);
  expect(batch.visits.length).toBeGreaterThan(0);
  expect(batch.visits.length).toBeLessThan(32);
  const overLimit = {
    ...batch,
    visits: [...bytes.visits.values()].slice(0, batch.visits.length + 1),
  };
  expect(new TextEncoder().encode(JSON.stringify(overLimit)).length).toBeGreaterThan(
    192 * 1024,
  );
  expect(new TextEncoder().encode(JSON.stringify(batch)).length).toBeLessThanOrEqual(
    192 * 1024,
  );
});
it("reuses a covered first page with an independent nested continuation and only repairs omitted families", async () => {
  const { client, demand, respond } = setup();
  demand.page(target, "graph", "down", read);
  demand.page(second, "graph", "down", read);
  await respond(
    {
      ...target,
      evidence: {
        outgoing: {
          ...page,
          decisions: { direct_options: { entries: [direct], next_offset: 1 } },
        },
      },
    },
    { ...second, evidence: {} },
  );
  const next = new DirectionDemand(client, "g");
  expect(next.page(target, "graph", "down", read)).toMatchObject({
    kind: "graph",
    page: { decisions: { direct_options: { entries: [direct], next_offset: 1 } } },
  });
  expect(next.repairs.size).toBe(0);
  for (let i = 0; i < 2; i++) next.page(second, "graph", "down", read);
  expect([...next.repairs.values()]).toEqual([read]);
  expect(next.visits.size).toBe(0);
  expect(client.getQueryState(read.queryKey)).toBeUndefined();
});
it("keeps unavailable separate from verified empty and never reuses another generation", async () => {
  const { client, demand, respond } = setup();
  for (const t of [target, second]) demand.page(t, "requirements", "up", read);
  await respond({ ...target, evidence: { prerequisites: [] } }, second);
  const next = new DirectionDemand(client, "g");
  expect(next.page(target, "requirements", "up", read)).toEqual({
    kind: "prerequisites",
    prerequisites: [],
  });
  expect(next.page(second, "requirements", "up", read)).toBeUndefined();
  expect(next.repairs.size + next.visits.size).toBe(0);
  const retired = new DirectionDemand(client, "new");
  expect(retired.page(target, "requirements", "up", read)).toBeUndefined();
  expect(retired.visits.size).toBe(1);
});
it("discards detached replies and rejects stale or mismatched visits without automatic retry", async () => {
  for (const mode of ["detached", "stale", "different"]) {
    const { client, demand, failed } = setup();
    demand.page(target, "graph", "up", read);
    vi.mocked(getProgressionDirections).mockResolvedValueOnce({
      artifact_generation: mode === "stale" ? "old" : "g",
      visits: [
        { ...(mode === "different" ? second : target), evidence: { incoming: page } },
      ],
    });
    const load = loadDirections(
      client,
      demand.next(failed),
      () => mode !== "detached",
      failed,
    );
    if (mode === "detached") await load;
    else {
      const error = await load.catch((error: unknown) => error);
      expect(error).toBeInstanceOf(Error);
      expect(isArtifactGenerationChanged(error)).toBe(mode === "stale");
      expect(demand.next(failed).visits).toHaveLength(0);
    }
    const next = new DirectionDemand(client, "g");
    expect(next.page(target, "graph", "up", read)).toBeUndefined();
    expect(next.visits.size).toBe(1);
  }
});

function option(change: object) {
  return {
    outgoing: {
      ...page,
      decisions: {
        direct_options: { entries: [{ ...direct, ...change }], next_offset: null },
      },
    },
  };
}
function malformedRoute(change: object) {
  return option({ routes: [{ ...direct.routes[0], ...change }] });
}
it.each([
  ["missing links", { outgoing: { ...page, links: undefined } }],
  [
    "offset beyond empty options",
    {
      outgoing: {
        ...page,
        decisions: { direct_options: { entries: [], next_offset: 12 } },
      },
    },
  ],
  ["non-array option qualifications", option({ qualifications: {} })],
  ["null option qualification", option({ qualifications: [null] })],
  ["non-text route note", malformedRoute({ notes: [{}] })],
  ["missing mechanism", malformedRoute({ mechanism: undefined })],
  [
    "selectable without selection",
    malformedRoute({ mechanism: { kind: "selectable" } }),
  ],
  [
    "multiclass without selector",
    malformedRoute({ mechanism: { kind: "multiclass_feat" } }),
  ],
  ["unknown mechanism", malformedRoute({ mechanism: { kind: "unexpected" } })],
  [
    "non-array record qualifications",
    {
      incoming: {
        ...page,
        record_routes: [
          { ...direct, requirements: [], witnesses: [], qualifications: {} },
        ],
      },
    },
  ],
  [
    "neighbor without subject",
    {
      incoming: {
        ...page,
        links: [
          {
            neighbor: { label: "Fast Recovery" },
            route: { kind: "reference", id: "one", label: "Link" },
          },
        ],
      },
    },
  ],
  [
    "record contribution without key",
    {
      incoming: {
        ...page,
        contributions: [
          {
            neighbor: { subject: { kind: "record" } },
            route: { kind: "reference", id: "two", label: "Link" },
          },
        ],
      },
    },
  ],
  [
    "choice fact without key",
    {
      outgoing: { ...page, facts: [{ subject: { kind: "choice" }, witness: "three" }] },
    },
  ],
  ["null record routes", { incoming: { ...page, record_routes: null } }],
  [
    "missing direct options entries",
    { outgoing: { ...page, decisions: { direct_options: {} } } },
  ],
  ["incomplete prerequisite", { prerequisites: [{}] }],
  ["null dependent entries", { required_by: { entries: null } }],
  ["negative offset", { incoming: { ...page, next_offset: -1 } }],
] as const)("rejects malformed graph evidence (%s)", async (_case, evidence) => {
  const { client, demand, respond, failed } = setup();
  demand.page(target, "graph", "up", read);
  await expect(
    respond({ ...target, evidence } as ProgressionDirectionVisit),
  ).rejects.toMatchObject({
    name: "AtlasApiError",
    status: 200,
    message: "Invalid progression response",
  });
  expect(demand.next(failed).visits).toHaveLength(0);
  const next = new DirectionDemand(client, "g");
  expect(next.page(target, "graph", "up", read)).toBeUndefined();
  expect(next.visits.size).toBe(1);
  expect(next.repairs.size).toBe(0);
});
