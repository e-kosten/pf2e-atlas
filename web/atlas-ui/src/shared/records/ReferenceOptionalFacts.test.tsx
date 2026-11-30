import { render, screen } from "@testing-library/react";
import { ContentFields } from "./RecordPresentation";
import { SpellChanges, SpellReference } from "./SpellReference";
import type {
  PreparedFieldBodyView,
  SpellChangeView,
  SpellPresentationView,
} from "../../generated/atlas";
import {
  knownFact,
  numberFact,
  spellFixture,
  unavailableFact,
} from "../../test/fixtures";

describe("optional reference content", () => {
  it("keeps current damage and authored scaling visible without the accordion", () => {
    const spell = spellFixture();
    spell.damage = knownFact([
      {
        id: "0",
        formula: knownFact("10d6"),
        damage_type: knownFact({ value: "fire", label: "fire" }),
        kinds: knownFact(["damage"]),
        category: unavailableFact("null"),
        materials: knownFact([]),
        apply_modifier: knownFact(false),
      },
    ]);
    spell.heightening = knownFact({
      kind: "interval",
      interval: numberFact(1),
      area: numberFact(0),
      damage: knownFact([{ id: "0", formula: knownFact("2d6") }]),
    });
    render(
      <SpellReference spell={spell}>
        <p>Authored fireball description.</p>
        <p>Heightened (+1) The damage increases by 2d6.</p>
      </SpellReference>,
    );
    const damage = screen.getByText("10d6");
    expect(
      damage.compareDocumentPosition(
        screen.getByText("Authored fireball description."),
      ) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(
      screen.getByText("Heightened (+1) The damage increases by 2d6."),
    ).toBeVisible();
    expect(screen.queryByRole("button", { name: "Heightening details" })).toBeNull();
  });

  it("retains an explicit unavailable rank preview note", () => {
    render(
      <SpellReference
        spell={{
          ...spellFixture(),
          rank_note: "Showing original mechanics; rank 5 preview is unavailable.",
        }}
      />,
    );
    expect(
      screen.getByText("Showing original mechanics; rank 5 preview is unavailable."),
    ).toBeVisible();
  });
  it("omits empty fixed-rank form patches and preserves explicit clears and unavailable changes", () => {
    const missing = <T,>() => unavailableFact<T>("missing");
    const changes: SpellChangeView = {
      cast: missing(),
      range: missing(),
      target: missing(),
      area: missing(),
      defense: missing(),
      duration: missing(),
      sustained: missing(),
      traits: missing(),
      traditions: missing(),
      damage: missing(),
      heightening: missing(),
    };
    render(
      <SpellChanges
        changes={{
          ...changes,
          heightening: knownFact({
            kind: knownFact("fixed"),
            interval: { ...missing<number>(), adjustment: null },
            area: { ...missing<number>(), adjustment: null },
            damage: missing(),
            levels: knownFact([
              { rank: 4, changes: knownFact(changes) },
              {
                rank: 5,
                changes: knownFact({
                  ...changes,
                  range: knownFact("60 feet"),
                  target: knownFact(""),
                  defense: knownFact({
                    statistic: missing(),
                    basic: knownFact(false),
                    passive: missing(),
                  }),
                }),
              },
              { rank: 6, changes: unavailableFact("invalid") },
              { rank: 7, changes: unavailableFact("null") },
            ]),
          }),
        }}
      />,
    );
    expect(screen.queryByRole("heading", { name: "Rank 4" })).toBeNull();
    expect(screen.getByRole("heading", { name: "Rank 5" })).toBeVisible();
    expect(screen.getByText("60 feet")).toBeVisible();
    expect(screen.getByText("No")).toBeVisible();
    expect(screen.getByText("Empty")).toBeVisible();
    expect(screen.getByRole("heading", { name: "Rank 6" })).toBeVisible();
    expect(screen.getByText("[invalid]")).toBeVisible();
    expect(screen.getByRole("heading", { name: "Rank 7" })).toBeVisible();
    expect(screen.getByText("Cleared")).toBeVisible();
  });
  it.each(["missing", "null", "invalid"] as const)(
    "retains unavailable forms (%s) and omits inapplicable forms",
    (state) => {
      const spell: SpellPresentationView = {
        ...spellFixture(),
        forms: unavailableFact<never[]>(state),
      };
      const { rerender } = render(<SpellReference spell={spell} />);
      expect(screen.getByText("Spell forms").parentElement).toHaveTextContent(
        state === "missing" ? "—" : `[${state}]`,
      );
      rerender(
        <SpellReference
          spell={{
            ...spell,
            forms: unavailableFact("not_applicable"),
          }}
        />,
      );
      expect(screen.queryByText("Spell forms")).toBeNull();
    },
  );
  it("retains a spell-form defense clear independently of the baseline", () => {
    const absent = <T,>() => unavailableFact<T>("missing");
    render(
      <SpellChanges
        changes={{
          cast: absent(),
          range: absent(),
          target: absent(),
          area: absent(),
          defense: unavailableFact("null"),
          duration: absent(),
          sustained: absent(),
          traits: absent(),
          traditions: absent(),
          damage: absent(),
          heightening: absent(),
        }}
      />,
    );
    expect(screen.getByText("Defense").parentElement).toHaveTextContent("Cleared");
    expect(screen.queryByText("Save statistic")).toBeNull();
  });
  it("omits explicit no-defense and raw casting-entry IDs from baseline web reading", () => {
    const spell = {
      ...spellFixture(),
      defense: null,
      casting_entry: knownFact("local-foundry-entry"),
    };
    const { container } = render(<SpellReference spell={spell} />);
    expect(screen.queryByText("Defense")).toBeNull();
    expect(screen.queryByText("Casting entry")).toBeNull();
    expect(container).not.toHaveTextContent("local-foundry-entry");
    expect(spell.casting_entry.value).toBe("local-foundry-entry");
  });

  it.each(["missing", "null", "invalid"] as const)(
    "retains supplied unavailable baseline defense (%s)",
    (state) => {
      render(
        <SpellReference
          spell={{ ...spellFixture(), defense: unavailableFact(state) }}
        />,
      );
      expect(screen.getByText("Defense").parentElement).toHaveTextContent(
        state === "missing" ? "—" : `[${state}]`,
      );
    },
  );
  it.each<PreparedFieldBodyView>([
    { kind: "plain", text: " \n" },
    { kind: "html", inclusions: [], html: "", controls: [] },
  ])("omits only known-empty Notes content ($kind)", (body) => {
    render(
      <ContentFields
        fields={[
          {
            locator: { record: "actors:ghoul", embedded_path: [], field: "notes" },
            role: "notes",
            source_fingerprint: null,
            body,
          },
        ]}
        onReference={vi.fn()}
      />,
    );
    expect(screen.queryByRole("heading", { name: "Notes" })).toBeNull();
  });

  it.each(["missing", "null", "invalid"] as const)(
    "preserves unavailable Notes (%s)",
    (state) => {
      render(
        <ContentFields
          fields={[
            {
              locator: { record: "actors:ghoul", embedded_path: [], field: "notes" },
              role: "notes",
              source_fingerprint: null,
              body: { kind: "unavailable", state },
            },
          ]}
          onReference={vi.fn()}
        />,
      );
      expect(screen.getByRole("heading", { name: "Notes" })).toBeVisible();
    },
  );

  it("preserves nonempty Notes and uses authored or ordered spell-form captions", () => {
    render(
      <ContentFields
        fields={[
          {
            locator: { record: "actors:ghoul", embedded_path: [], field: "notes" },
            role: "notes",
            source_fingerprint: null,
            body: { kind: "plain", text: "void healing" },
          },
        ]}
        onReference={vi.fn()}
      />,
    );
    expect(screen.getByText("void healing")).toBeVisible();
    const spell = spellFixture();
    spell.forms = knownFact([
      {
        id: "37gy7l19tik74o4s",
        name: knownFact("Heal (vs. Living)"),
        sort: numberFact(1),
        changes: unavailableFact("invalid"),
      },
      {
        id: "raw-generated-id",
        name: unavailableFact("missing"),
        sort: numberFact(2),
        changes: unavailableFact("invalid"),
      },
      {
        id: "invalid-name-id",
        name: unavailableFact("invalid"),
        sort: numberFact(3),
        changes: unavailableFact("invalid"),
      },
    ]);
    render(<SpellReference spell={spell} />);
    expect(screen.getByRole("heading", { name: "Heal (vs. Living)" })).toBeVisible();
    expect(screen.getByRole("heading", { name: "Spell form 2" })).toBeVisible();
    expect(screen.getByRole("heading", { name: "Spell form 3" })).toBeVisible();
    expect(screen.getByText("Form name").parentElement).toHaveTextContent("[invalid]");
    expect(screen.queryByText("raw-generated-id")).toBeNull();
  });
});
