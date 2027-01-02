import { render, screen } from "@testing-library/react";
import type { ProgressionLinkView, QueryPredicate } from "../../generated/atlas";
import { RouterTestContext } from "../../test/router";
import { decodeFilterUrl, encodeFilterUrl } from "../filters/filterUrl";
import { ClassBrowseLink } from "./ReferenceProfiles";
import { SpellBrowse } from "./SpellProgression";

it("uses the whole Search domain when the local name narrowing stays in Progression", () => {
  const predicate: QueryPredicate = { kind: "in", field: "kind", values: ["cantrip"] };
  const link: ProgressionLinkView = {
    role: "pool",
    subject: { kind: "requirement", key: "arcane" },
    title: "Cantrips",
    witness: "choice",
    visit_scope: "local",
    option_count: 1,
    step: {
      offer: "selection",
      pool: "arcane",
      provider: "feature:source",
      purpose: "repertoire",
      spell: {
        address: "slot",
        cadence: "",
        series: "repertoire",
        summary: "Choose one cantrip.",
        structural_count: 57,
        conditional_candidates: 0,
        search_all: true,
        browse: { label: "Browse", predicate },
        source: {
          archetype: null,
          journal: null,
          level: null,
          mode: "repertoire",
          written: "",
          tradition: "arcane",
          field: "cantrips",
          effect: {
            kind: "rule",
            rule: {
              limit: { kind: "none" },
              pool: { kind: "common_or_access" },
              origin: { kind: "class", tradition: "arcane" },
              change: { kind: "repertoire" },
              amount: { kind: "choose", minimum: 1, maximum: 1, distinct: true },
              cast_rank: { kind: "unspecified" },
              learned_rank: { kind: "cantrip" },
              listed_rank: { kind: "unspecified" },
              slot_rank: { kind: "unspecified" },
              recipient: { kind: "caster" },
              duration: { kind: "lasting" },
              trigger: { kind: "level" },
            },
          },
        },
      },
    },
  };
  render(
    <RouterTestContext>
      <SpellBrowse link={link} generation="generation" />
    </RouterTestContext>,
  );
  const href = screen
    .getByRole("link", { name: "Search all 57 spells" })
    .getAttribute("href");
  const params = new URL(href!, location.href).searchParams;
  expect(params.has("offer")).toBe(false);
  expect(params.has("q")).toBe(false);
  expect(decodeFilterUrl(params.get("filter")!)).toMatchObject(predicate);
});

it("keeps a rejected or oversized filter local instead of linking to a broader Search", () => {
  const link = (predicate: QueryPredicate | null) => (
    <RouterTestContext>
      <ClassBrowseLink predicate={predicate}>Search records</ClassBrowseLink>
    </RouterTestContext>
  );
  const { rerender } = render(link(null));
  expect(screen.queryByRole("link")).toBeNull();
  // Vary the key text deterministically so the compressed filter exceeds
  // the URL limit while the literals fit the compiler's byte budget.
  let seed = 1;
  const character = () => {
    seed = (seed * 16807) % 2147483647;
    return String.fromCharCode(65 + (seed % 54));
  };
  const oversized: QueryPredicate = {
    kind: "in",
    field: "record.key",
    values: Array.from(
      { length: 128 },
      () => "test:" + Array.from({ length: 110 }, character).join(""),
    ),
  };
  const encoded = encodeFilterUrl(oversized);
  expect(encoded.length).toBeGreaterThan(16_384);
  expect(() => decodeFilterUrl(encoded)).toThrow();
  rerender(link(oversized));
  expect(screen.getByRole("status")).toHaveTextContent("Search can’t open this filter");
  expect(screen.queryByRole("link")).toBeNull();
  const valid = { ...oversized, values: ["spells:MixedCase"] };
  rerender(link(valid));
  const href = screen
    .getByRole("link", { name: "Search records" })
    .getAttribute("href");
  const params = new URL(href!, location.href).searchParams;
  expect(params.has("offer")).toBe(false);
  expect(decodeFilterUrl(params.get("filter")!)).toMatchObject(valid);
});
