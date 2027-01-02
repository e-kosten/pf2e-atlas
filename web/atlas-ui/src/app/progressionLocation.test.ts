import { canonicalRouteSearch } from "./routeSearch";
import {
  progressionLocation,
  progressionResults,
  progressionSearch,
} from "./progressionLocation";

it("preserves a qualified requirement's UTF-8 key and selected view", () => {
  const subject = { kind: "requirement", key: '{"name":"Émigré Lore"}' } as const;
  const search = progressionSearch(subject, "graph");
  expect(search.requirement).toMatch(/^[A-Za-z0-9_-]+$/);
  expect(progressionLocation(search)).toEqual({ subject, mode: "graph" });
});

it("keeps conflicting or malformed subject links recoverable in Progression", () => {
  expect(progressionLocation({ record: "a:b", requirement: "e30" })).toEqual({
    invalid: true,
  });
  expect(progressionLocation({ requirement: "?" })).toEqual({ invalid: true });
  expect(progressionLocation({ requirement: "_w" })).toEqual({ invalid: true });
});

it("keeps complete Unicode characters at the Finder URL limit", () => {
  const text = "𐐷".repeat(179) + "é";
  expect(progressionResults({ q: `  ${text}界  ` }).text).toBe(text);
});

it("preserves one complete provider, contributor and result across canonicalization", () => {
  const focus = {
    provider: "feats-srd:HkbP5zbN2meRiP7w",
    contributor: "classfeatures:8dAm3ULUqaK4N5a7",
    decision: "/system/rules/1/choices",
    role: "offers",
    target: "spells-srd:sUr5KCpeE6AXfvPp",
  } as const;
  const subject = { kind: "record", record_key: focus.provider } as const;
  const search = progressionSearch(subject, "graph", focus);
  expect(progressionLocation(canonicalRouteSearch("progression", search))).toEqual({
    subject,
    mode: "graph",
    focus,
  });
  for (const change of [
    { decision: undefined },
    { role: "grants" },
    { target: focus.contributor },
    { target: undefined },
    { contributor: "bad" },
    { record: undefined, requirement: "e30" },
  ]) {
    expect(progressionLocation({ ...search, ...change })).toEqual({ invalid: true });
  }
  expect(
    progressionSearch({ ...subject, record_key: focus.target }, "list", focus),
  ).toEqual({ record: focus.target, view: "list" });
});

it("round-trips an opaque path separately from its record, fact, pool or choice", () => {
  const visit_scope = 'v1:{"member":"deities:Tórag","fact":"individual"}';
  for (const subject of [
    { kind: "record", record_key: "deities:torag", visit_scope },
    { kind: "requirement", key: "specific worship", visit_scope },
    { kind: "choice", key: "deity", visit_scope },
    { kind: "pool", key: "pool:deities", visit_scope },
  ] as const) {
    const search = progressionSearch(subject, "graph");
    expect(search.scope).toMatch(/^[A-Za-z0-9_-]+$/);
    expect(progressionLocation(search)).toEqual({
      subject,
      mode: "graph",
    });
  }
});
it.each([
  { pool: "YQ", requirement: "Yg" },
  { pool: "YQ", choice: "Yg" },
  { pool: "YQ", record: "a:b" },
  { pool: ["YQ", "Yg"] },
  {
    pool: "YQ",
    contributor: "a:b",
    decision: "/chosen",
    role: "offers",
    target: "c:d",
  },
  { pool: "YR" },
  { choice: "YQ", requirement: "Yg" },
  { choice: "YQ", record: "a:b" },
  { choice: ["YQ", "Yg"] },
  { scope: "YQ" },
  { record: "a:b", scope: "_" },
  { choice: "YQ", scope: ["YQ", "YQ"] },
])("rejects conflicting or damaged paths %j", (search) => {
  expect(progressionLocation(search)).toEqual({ invalid: true });
});

it("bounds both opaque pool keys and answers in decoded UTF-8 bytes", () => {
  const longest = "界".repeat(1365) + "a";
  const target = { kind: "pool", key: longest, visit_scope: longest } as const;
  const search = canonicalRouteSearch("progression", progressionSearch(target, "list"));
  expect(progressionLocation(search)).toEqual({ subject: target, mode: "list" });
  expect(() => progressionSearch({ ...target, key: longest + "x" })).toThrow(
    RangeError,
  );
  expect(() => progressionSearch({ ...target, visit_scope: longest + "x" })).toThrow(
    RangeError,
  );
  const oversized = btoa("a".repeat(4097)).replace(/=+$/, "");
  expect(progressionLocation({ ...search, pool: oversized })).toEqual({
    invalid: true,
  });
  expect(progressionLocation({ choice: "YQ", scope: "a".repeat(6000) })).toEqual({
    invalid: true,
  });
});

it.each(["offers", "grants", "conditional_grants"] as const)(
  "retains a direct spell %s address without inventing a contributor",
  (role) => {
    const focus = {
      provider: "classfeatures:E4GZDMn4DYk6qSEV",
      target: "spells-srd:sxQZ6yqTn0czJxVd",
      decision: "spell/reference:26/[9,1,0,-1]",
      role,
    };
    const subject = { kind: "record", record_key: focus.provider } as const;
    const search = progressionSearch(subject, "list", focus);
    expect(progressionLocation(canonicalRouteSearch("progression", search))).toEqual({
      subject,
      mode: "list",
      focus,
    });
    for (const decision of [
      "spell/ref/[9,1,0]",
      "/system/rules/1",
      "spell/ref/[9,1,0,-1]extra",
    ]) {
      expect(progressionLocation({ ...search, decision })).toEqual({ invalid: true });
    }
  },
);
