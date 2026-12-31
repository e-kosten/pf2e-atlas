import { compressToEncodedURIComponent } from "lz-string";
import type { QueryPredicate, QueryRecordSelection } from "../../generated/atlas";
import { decodeFilterUrl, encodeFilterUrl } from "./filterUrl";
import { builderPredicate, predicateBuilder } from "./queryBuilder";
import { countLinkConditions } from "./linkPredicates";
import { DEFAULT_PROGRESSION_LINK_TYPES } from "./progressionFromOptions";

describe("self-contained filter URLs", () => {
  const predicate: QueryPredicate = {
    kind: "all_of",
    clause_id: "original-root",
    children: [
      {
        kind: "in",
        clause_id: "original-kind",
        field: "kind",
        values: ["creature", "hazard"],
      },
      {
        kind: "any_of",
        clause_id: "original-or",
        children: [
          { kind: "compare", field: "level_or_rank", op: "eq", value: 0 },
          {
            kind: "not",
            predicate: {
              kind: "set_match",
              field: "record.traits",
              op: "includes_all",
              values: ["fire", "magical"],
            },
          },
        ],
      },
      { kind: "state_match", field: "defenses.hp.maximum", state: "missing" },
      {
        kind: "exists",
        clause_id: "first-exists",
        scope_id: "first-scope",
        collection: "embedded.equipment",
        predicate: {
          kind: "compare",
          field: "name",
          op: "eq",
          value: 'Épée + 盾 & "staff"',
        },
      },
      {
        kind: "exists",
        clause_id: "second-exists",
        scope_id: "second-scope",
        collection: "embedded.equipment",
        predicate: {
          kind: "boolean_constant",
          value: false,
        },
      },
    ],
  };
  it("preserves all predicate forms, literals and grouping without retaining editor identities", () => {
    const encoded = encodeFilterUrl(predicate);
    const restored = decodeFilterUrl(
      new URLSearchParams({ filter: encoded }).get("filter")!,
    );
    expect(encodeFilterUrl(restored)).toBe(encoded);
    expect(restored).toMatchObject({
      kind: "all_of",
      children: [
        { kind: "in", values: ["creature", "hazard"] },
        {
          kind: "any_of",
          children: [
            { kind: "compare", value: 0 },
            {
              kind: "not",
              predicate: {
                kind: "set_match",
                op: "includes_all",
                values: ["fire", "magical"],
              },
            },
          ],
        },
        { kind: "state_match", state: "missing" },
        { kind: "exists", predicate: { value: 'Épée + 盾 & "staff"' } },
        { kind: "exists", predicate: { value: false } },
      ],
    });
    expect(JSON.stringify(restored)).not.toContain("original-");
    if (restored.kind !== "all_of") throw new Error("Expected conjunction");
    const first = restored.children[3],
      second = restored.children[4];
    if (first.kind !== "exists" || second.kind !== "exists")
      throw new Error("Expected scopes");
    expect(first.scope_id).not.toBe("first-scope");
    expect(second.scope_id).not.toBe("second-scope");
    expect(first.scope_id).not.toBe(second.scope_id);
    expect(first.scope_id).not.toBe(first.clause_id);
    expect(decodeFilterUrl(encoded)).toEqual(restored);
  });
  it("produces substantially shorter query parameters than percent-escaped predicate JSON", () => {
    const packed = new URLSearchParams({
      filter: encodeFilterUrl(predicate),
    }).toString();
    const original = new URLSearchParams({
      filter: JSON.stringify(predicate),
    }).toString();
    expect(packed.length).toBeLessThan(original.length / 2);
  });
  it.each(["bad", "5.unknown", "4.", JSON.stringify(predicate)])(
    "rejects unsupported or malformed encodings: %s",
    (input) => {
      expect(() => decodeFilterUrl(input)).toThrow();
    },
  );
  it.each(
    [null, ["a", null], ["e", 42, ["b", true]], ["i", "kind", {}]].map((value) => ({
      value,
    })),
  )("rejects malformed decoded structure %j", ({ value }) => {
    expect(() => decodeFilterUrl(wire(value))).toThrow("Invalid filter URL");
  });
});

it("requires the current Kind vocabulary for saved filter links", () => {
  const filter = wire(["i", "kind", ["spell"]]);
  expect(() => decodeFilterUrl("3." + filter.slice(2))).toThrow(
    "unsupported filter version",
  );
  expect(decodeFilterUrl(filter)).toMatchObject({
    kind: "in",
    field: "kind",
    values: ["spell"],
  });
});

it.each([
  {
    version: 1,
    filter: { kind: "compare", field: "record.kind", op: "eq", value: "spell" },
  },
  { version: 2, filter: { kind: "boolean_constant", value: true } },
])("rejects a version $version full-JSON link explicitly", ({ version, filter }) => {
  const old = version + "." + compressToEncodedURIComponent(JSON.stringify(filter));
  expect(() => decodeFilterUrl(old)).toThrow("unsupported filter version");
});

function wire(value: unknown): string {
  return (
    "4." + compressToEncodedURIComponent(JSON.stringify(value)).replace(/\+/g, "_")
  );
}

it.each(
  [
    ["secret:internal", [["items"]]],
    ["secret:internal", [["items", -1]]],
    ["secret:internal", null, null, ["h"]],
    ["secret:internal", null, null, null, null, "2"],
  ].map((selection) => ({ selection })),
)(
  "rejects malformed exact selection without exposing its address: %j",
  ({ selection }) => {
    expect(() => decodeFilterUrl(wire(["t", selection]))).toThrow(
      /^Invalid filter URL$/,
    );
  },
);

const rootSelection: QueryRecordSelection = {
  record_key: "equipment-srd:4tIVTg9wj56RrveA",
  embedded_path: [],
  field: null,
  passage: null,
  source_fingerprint: null,
};

const exactSelections: QueryRecordSelection[] = [
  rootSelection,
  { ...rootSelection, spell_rank: 0 },
  {
    ...rootSelection,
    embedded_path: [
      { collection: "items", identity: { Stable: "123" } },
      { collection: "pages", identity: { SnapshotLocal: { index: 0 } } },
    ],
    field: "description",
    source_fingerprint: "source-fingerprint",
    spell_rank: 2,
    passage: { kind: "identity" },
  },
  {
    ...rootSelection,
    passage: {
      kind: "html_section",
      selection_version: "v1",
      section_ordinal: 0,
      label: 'Épée + 盾 & "staff"',
      chunk_bytes: { start: 0, end: 55 },
      prepared_html_sha256: "html-fingerprint",
      canonical_text_sha256: "text-fingerprint",
    },
  },
  {
    ...rootSelection,
    field: "",
    source_fingerprint: "",
    passage: {
      kind: "plain_section",
      selection_version: "v1",
      section_ordinal: 3,
      label: null,
      chunk_bytes: { start: 55, end: 55 },
      source_text_sha256: "source-text",
    },
  },
];

it.each(exactSelections)(
  "preserves every exact selection slot in either direction and scope: %j",
  (selection) => {
    for (const direction of ["incoming", "outgoing"] as const) {
      for (const include_contents of [true, false]) {
        const relationship = { direction, include_contents, selection };
        const encoded = encodeFilterUrl({ kind: "relationship", relationship });
        expect(decodeFilterUrl(encoded)).toEqual({
          kind: "relationship",
          clause_id: "url-clause-1",
          relationship,
        });
        expect(encodeFilterUrl(decodeFilterUrl(encoded))).toBe(encoded);
      }
    }
  },
);

it("shortens the user's two-link URL substantially without dropping either constraint", () => {
  const predicate: QueryPredicate = {
    kind: "all_of",
    children: [
      {
        kind: "relationship",
        relationship: {
          direction: "incoming",
          include_contents: true,
          selection: rootSelection,
        },
      },
      {
        kind: "relationship",
        relationship: {
          direction: "incoming",
          include_contents: true,
          selection: {
            ...rootSelection,
            record_key: "conditionitems:dfCMdR4wnpbYNTix",
          },
        },
      },
    ],
  };
  const encoded = encodeFilterUrl(predicate);
  expect(encodeURIComponent(encoded).length).toBeLessThan(160);
  expect(encoded).toMatch(/^4\.[A-Za-z0-9_-]+$/);
  const restored = decodeFilterUrl(encoded);
  const stripIds = (_key: string, value: unknown) =>
    _key === "clause_id" ? undefined : value;
  expect(JSON.parse(JSON.stringify(restored, stripIds))).toEqual(predicate);
});

it.each(
  [
    [],
    ["unknown"],
    ["n"],
    ["n", ["b", true], ["b", false]],
    ["b", 1],
    ["b", true, false],
    ["c", "level_or_rank", "eq", null],
    ["i", "kind", [null]],
    ["s", "traits", "includes_any", [1]],
    ["m", "kind", 1],
    ["t", "secret:internal", true],
    ["f", "secret:internal", 0, 0],
    ["t", ["secret:internal", null, null, ["i", "extra"]]],
    ["t", ["secret:internal", null, null, ["p", "v1", 0, null, 5, 4, "hash"]]],
    ["t", ["secret:internal", [["items", 0.5]]]],
    ["t", ["secret:internal", null, null, null, 5]],
    ["t", ["secret:internal", null, null, null, null, 0, "extra"]],
  ].map((value) => ({ value })),
)("rejects ambiguous, extra or malformed wire fields: %j", ({ value }) => {
  expect(() => decodeFilterUrl(wire(value))).toThrow("Invalid filter URL");
});

it("enforces depth and node limits including the root", () => {
  let deep: unknown = ["b", true];
  for (let i = 0; i < 64; i++) deep = ["n", deep];
  expect(decodeFilterUrl(wire(deep)).kind).toBe("not");
  expect(() => decodeFilterUrl(wire(["n", deep]))).toThrow("Invalid filter URL");
  const nodes = Array.from({ length: 1023 }, () => ["b", true]);
  expect(decodeFilterUrl(wire(["a", ...nodes])).kind).toBe("all_of");
  expect(() => decodeFilterUrl(wire(["a", ...nodes, ["b", true]]))).toThrow(
    "Invalid filter URL",
  );
});

it("enforces the encoded length limit on otherwise valid compact filters", () => {
  // Adjacent prefixes compress to lengths immediately below and above 16 KiB.
  const text = Array.from({ length: 5600 }, (_, i) => i).join(",");
  const encoded = (end: number) => wire(["c", "name", "eq", text.slice(0, end)]);
  const within = encoded(26_768);
  const over = encoded(26_769);
  expect(within).toHaveLength(16_383);
  expect(over).toHaveLength(16_385);
  expect(decodeFilterUrl(within)).toMatchObject({ value: text.slice(0, 26_768) });
  expect(() => decodeFilterUrl(over)).toThrow("Invalid filter URL");
});

it("keeps the current compact wire contract stable", () => {
  const saved =
    "4.NoIghiA0oC5SBTAjgVwJYAcC2CB2MBaAZwCcATALgBYYBJANQBUBzATgHcArAVgDYAlEgDcEAQRABdaCDiQQAYwD2uMmhhplahFiIUyAMwDCAWTL8q7XBgBGATQByjNAA9JEoA";
  expect(decodeFilterUrl(saved)).toMatchObject({
    kind: "all_of",
    children: [
      {
        kind: "relationship",
        relationship: {
          direction: "incoming",
          include_contents: true,
          selection: { record_key: "equipment-srd:4tIVTg9wj56RrveA" },
        },
      },
      {
        kind: "relationship",
        relationship: {
          direction: "incoming",
          include_contents: true,
          selection: { record_key: "conditionitems:dfCMdR4wnpbYNTix" },
        },
      },
    ],
  });
  expect(encodeFilterUrl(decodeFilterUrl(saved))).toBe(saved);
});

it("rejects removed generic definition-reference URLs", () => {
  const removed =
    "4." +
    compressToEncodedURIComponent(
      JSON.stringify(["d", ["d", "language:chthonian"]]),
    ).replace(/\+/g, "_");
  expect(() => decodeFilterUrl(removed)).toThrow();
});

it("round-trips a filtered link without changing its target Boolean scope", () => {
  const filter: QueryPredicate = {
    kind: "related_match",
    direction: "outgoing",
    include_contents: false,
    predicate: {
      kind: "any_of",
      children: [
        { kind: "compare", field: "rarity", op: "eq", value: "rare" },
        { kind: "compare", field: "rarity", op: "eq", value: "unique" },
      ],
    },
  };
  const encoded = encodeFilterUrl(filter);
  const restored = decodeFilterUrl(encoded);
  expect(encodeFilterUrl(restored)).toBe(encoded);
  expect(restored).toMatchObject(filter);
});

it.each(
  (
    [
      "prerequisites",
      "offers",
      "grants",
      "conditional_grants",
      "required_dedications",
    ] as const
  ).flatMap((value) =>
    (["direct", "any_depth", "indirect"] as const).map((mode) => ({
      link_types: [value],
      mode,
    })),
  ),
)(
  "round-trips $link_types progression at $mode within a group",
  ({ link_types, mode }) => {
    const filter: QueryPredicate = {
      kind: "all_of",
      children: [
        {
          kind: "progression_from",
          record_key: "feats-srd:wYerMk6F1RZb0Fwt",
          link_types,
          mode,
        },
        { kind: "compare", field: "level", op: "eq", value: 4 },
      ],
    };
    const encoded = encodeFilterUrl(filter);
    const restored = decodeFilterUrl(encoded);
    expect(encodeFilterUrl(restored)).toBe(encoded);
    expect(restored).toMatchObject(filter);
  },
);

const progressionRecord = "feats-srd:wYerMk6F1RZb0Fwt";

it.each(["offers", "conditional_grants"] as const)(
  "keeps both inputs in one direct %s condition across URL and builder",
  (role) => {
    const contributor = "classfeatures:8dAm3ULUqaK4N5a7";
    for (const provider of [undefined, "feats-srd:HkbP5zbN2meRiP7w"]) {
      const filter: QueryPredicate = {
        kind: "not",
        predicate: {
          kind: "progression_with",
          role,
          contributor,
          ...(provider && { provider }),
        },
      };
      const restored = decodeFilterUrl(encodeFilterUrl(filter));
      expect(restored).toMatchObject(filter);
      expect(countLinkConditions(restored)).toBe(1);
      const builder = predicateBuilder(restored, []);
      expect(builderPredicate(builder, [])).toEqual(restored);
      builder.rules[0] = { ...builder.rules[0], operator: "indirect" };
      expect(() => builderPredicate(builder, [])).toThrow(/direct/);
    }
  },
);

it.each(
  [
    ["w", progressionRecord, "grants"],
    ["w", progressionRecord, "offers", progressionRecord, "indirect"],
    ["w", progressionRecord, "offers", null],
    ["w", progressionRecord, "offers", ""],
    ["w", "bad", "offers"],
  ].map((tuple) => ({ tuple })),
)("rejects an invalid contribution URL $tuple", ({ tuple }) => {
  expect(() => decodeFilterUrl(wire(tuple))).toThrow("Invalid filter URL");
});

it("starts with automatic grants and keeps previously saved link sets explicit", () => {
  expect(DEFAULT_PROGRESSION_LINK_TYPES).toEqual(["grants"]);
  const filter: QueryPredicate = {
    kind: "progression_from",
    record_key: progressionRecord,
    link_types: ["prerequisites", "offers", "grants", "required_dedications"],
    mode: "any_depth",
  };
  const encoded = encodeFilterUrl({
    ...filter,
    link_types: ["required_dedications", "offers", "grants", "offers", "prerequisites"],
  });
  expect(encoded).toBe(encodeFilterUrl(filter));
  expect(decodeFilterUrl(encoded)).toMatchObject(filter);
});

it.each([
  { linkTypes: "offers_and_grants" },
  { linkTypes: [] },
  { linkTypes: ["offers", "unsupported"] },
])("rejects a progression URL with link types $linkTypes", ({ linkTypes }) => {
  const encoded = wire([
    "a",
    ["g", progressionRecord, linkTypes, "direct"],
    ["c", "level", "eq", 4],
  ]);
  expect(() => decodeFilterUrl(encoded)).toThrow("Invalid filter URL");
});
