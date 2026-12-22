import { qualificationDetails } from "./progressionAccessPresentation";
import { expect, it } from "vitest";
import type {
  ProgressionAccessOccurrenceView,
  RecordNavigationView,
} from "../../generated/atlas";
import { connectionRuleLink, distinctRuleLinks } from "./progressionRuleLinks";

const journal: RecordNavigationView = {
  record_key: "journals:archetypes",
  embedded_path: [{ collection: "/pages", identity: { Stable: "wrestler" } }],
  field: "/text/content",
  passage: null,
  source_fingerprint: "source",
};

function passage(label: string, index: number): RecordNavigationView {
  return {
    ...journal,
    passage: {
      kind: "html_section",
      selection_version: "1",
      section_ordinal: index,
      label,
      chunk_bytes: { start: index * 10, end: (index + 1) * 10 },
      prepared_html_sha256: "html",
      canonical_text_sha256: "text",
    },
  };
}

function offer(evidence: RecordNavigationView): ProgressionAccessOccurrenceView {
  return {
    id: "offer",
    kind: "offer",
    provider: "provider",
    target: "target",
    label: "Renamed listing",
    route_level: { kind: "offered", level: 4 },
    mechanism: { kind: "archetype_feat", skill_feat: false },
    evidence: [
      {
        kind: "archetype_listing",
        location: {
          record: evidence.record_key,
          embedded_path: evidence.embedded_path,
          field: "/text/content",
        },
        navigation: evidence,
      },
    ],
  };
}

it("requires a checked rule passage for an archetype offer", () => {
  expect(connectionRuleLink(offer(journal))).toBeUndefined();
  expect(
    connectionRuleLink(offer({ ...journal, passage: { kind: "identity" } })),
  ).toBeUndefined();
  const exact = passage("Additional Feats", 1);
  expect(connectionRuleLink(offer(exact))).toEqual({
    navigation: exact,
    label: "Read rule",
  });
  expect(
    connectionRuleLink({
      ...offer(exact),
      route_level: { kind: "printed" },
      mechanism: { kind: "ancestry_feat", trait_key: "elf" },
      label: "Archetype feat",
    }),
  ).toBeUndefined();
});

it("rejects heritage description and structural ancestry witnesses as secondary reads", () => {
  const heritage = { ...journal, record_key: "heritages:example", embedded_path: [] };
  for (const field of ["/system/description/value", "/system/ancestry/slug", null]) {
    expect(
      connectionRuleLink({
        ...offer({ ...heritage, field }),
        route_level: { kind: "printed" },
        mechanism: { kind: "ancestry_feat", trait_key: "elf" },
        label: "Ancestry feat",
      }),
    ).toBeUndefined();
  }
});

it("keeps distinct passages within a journal and suppresses repeated reading targets", () => {
  const first = passage("Additional Feats", 1);
  const second = passage("Dedication", 2);
  const links = [first, second, first].map((navigation) =>
    connectionRuleLink(offer(navigation)),
  );
  expect(distinctRuleLinks(links, journal).map(({ navigation }) => navigation)).toEqual(
    [first, second],
  );
  expect(distinctRuleLinks(links, first).map(({ navigation }) => navigation)).toEqual([
    second,
  ]);
});

it("preserves training provenance without trying to open a structural field", () => {
  const exact = passage("Additional Feats", 1);
  const route = offer(exact);
  const training = {
    kind: "training" as const,
    location: { record: route.provider, embedded_path: [], field: "/system/rules/1" },
  };
  route.qualification = {
    route_requirements: { kind: "covered" },
    prerequisite_policy: "applies",
    evidence: [training],
  };
  expect(qualificationDetails(route, "edge")?.source).toBeUndefined();
  route.qualification.evidence = [
    training,
    {
      kind: "route_prerequisite_rule",
      location: { ...training.location, field: "/text/content" },
      navigation: exact,
    },
  ];
  expect(qualificationDetails(route, "edge")?.source).toEqual(exact);
});

it("offers the provider reading for an unresolved declaration only", () => {
  const route: ProgressionAccessOccurrenceView = {
    id: "award",
    kind: "declared_grant",
    provider: "provider",
    target: "target",
    label: "Grants",
    mechanism: { kind: "declared_grant" },
    qualification: {
      route_requirements: { kind: "covered" },
      prerequisite_policy: "applies",
    },
    award: {
      timing: { trigger: "acquisition", earliest_level: null },
      receipt: {
        lane: "declared",
        role: "display_only",
        field: "/system/rules/1/uuid",
        target: "target",
      },
    },
  };
  expect(qualificationDetails(route, "edge")?.source?.record_key).toBe(route.provider);
  for (const kind of ["fixed_grant", "scheduled_grant"] as const) {
    expect(
      qualificationDetails({ ...route, kind: "grant", mechanism: { kind } }, "edge")
        ?.source,
    ).toBeUndefined();
  }
  route.award!.receipt.declaration = { evaluation: "on_grant" };
  expect(qualificationDetails(route, "edge")?.source).toBeUndefined();
});
