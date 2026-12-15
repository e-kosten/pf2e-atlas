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
    mechanism: { kind: "archetype_feat", offered_level: 4, skill_feat: false },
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
