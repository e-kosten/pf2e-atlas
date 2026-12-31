import { renderWithAtlas as render } from "../../test/render";
import { ActorActivities } from "./ActorActivities";
import { atlasRouter } from "../../test/router";
import { referenceRecordTarget } from "./recordReferenceDestination";
import { fireEvent, screen, within } from "@testing-library/react";
import { RecordPresentation } from "./RecordPresentation";
import { prepareReadingHtml } from "./PreparedHtml";
import { RecordDetailPane } from "./RecordDetailPane";
import { SourceSectionSelectionContext } from "./SourceSectionSelectionContext";
import { recordDestination } from "../../app/destinations";
import { destinationHref } from "../../app/navigation";
import { ActorDefenses, ActorSkills, DamageComponents } from "./ActorReference";
import { SpellChanges, SpellReference } from "./SpellReference";
import { parseSearchParams, selectedNavigation } from "../../app/urlState";
import { decodeFilterUrl } from "../filters/filterUrl";
import { ReferenceHelpProvider } from "./ReferenceHelp";
import { RouterTestContext } from "../../test/router";
import { SearchProfileProvider } from "../../test/SearchProfileProvider";
import {
  actorFixture,
  activityFixture,
  detailFixture,
  knownFact,
  numberFact,
  spellFixture,
  summaryFixture,
  unavailableFact,
} from "../../test/fixtures";
import type {
  NumberFactView,
  RecordPresentationView,
  SpellChangeView,
} from "../../generated/atlas";

function actorPresentation(): RecordPresentationView {
  const actor = actorFixture();
  actor.resistances = knownFact([
    {
      damage_type: knownFact({ value: "all damage", label: "all damage" }),
      magnitude: numberFact(10),
      exceptions: knownFact(["force", "ghost touch", "vitality"]),
      double_against: knownFact(["non-magical attacks"]),
    },
  ]);
  actor.movement = knownFact([
    { movement_type: knownFact("fly"), feet: numberFact(30) },
  ]);
  actor.activities = knownFact([activityFixture()]);
  return {
    classification: "Creature 1",
    identity: {
      ...summaryFixture("actors:ghoul", "Ghoul"),
      kind: "creature",
      kind_label: "Creature",
      rarity: { value: "uncommon", label: "Uncommon" },
      publication: "Monster Core",
      level_label: "1",
    },
    body: { kind: "creature", value: actor },
    content: [],
    embedded: [],
  };
}

it("keeps conditional skills compact while exposing their complete qualification on request", async () => {
  const actor = actorFixture();
  actor.skills = knownFact([
    {
      key: "stealth",
      label: "stealth",
      modifier: numberFact(12),
      note: unavailableFact("missing"),
      conditional: knownFact([
        {
          label: knownFact("in forests or swamps"),
          modifier: numberFact(18),
          qualification: knownFact("any of (terrain:forest; terrain:swamp)"),
        },
      ]),
    },
  ]);
  render(<ActorSkills actor={actor} />);
  expect(screen.getByText("Stealth").parentElement).toHaveTextContent(
    /Stealth\s*\+12\s*·\s*\+18 in forests or swamps/,
  );
  expect(screen.queryByText("any of (terrain:forest; terrain:swamp)")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Stealth: condition details" }));
  expect(
    await screen.findByText("any of (terrain:forest; terrain:swamp)"),
  ).toBeInTheDocument();
});

it("links readable base types to a fresh exact search and describes final-use outcomes", () => {
  const previous = window.location.href;
  const previousState = window.history.state;
  window.history.replaceState(
    {},
    "",
    "/search?q=old&page=3&sort=name_desc&search_profile=embeddinggemma",
  );
  try {
    const presentation: RecordPresentationView = {
      identity: summaryFixture("items:bomb", "Bomb"),
      classification: "Consumable",
      content: [],
      embedded: [],
      body: {
        kind: "physical_reference",
        value: {
          base_type: knownFact({ value: "alchemical-bomb", label: "Alchemical Bomb" }),
          details: null,
          quantity: numberFact(1),
          material: unavailableFact("missing"),
          size: unavailableFact("missing"),
          usage: unavailableFact("missing"),
          bulk: numberFact(0),
          price: unavailableFact("missing"),
          price_per: numberFact(1),
          consumable: {
            category: unavailableFact("missing"),
            damage: unavailableFact("missing"),
            spell: unavailableFact("missing"),
            spell_presented_inline: false,
            maximum_hp: numberFact(0),
            hardness: numberFact(0),
            auto_destroy: knownFact(true),
            maximum_uses: numberFact(1),
            source_uses: numberFact(1),
          },
        },
      },
    };
    const { rerender } = render(
      <RecordPresentation presentation={presentation} onReference={vi.fn()} />,
      {
        wrapper: ({ children }) => (
          <SearchProfileProvider id="embeddinggemma">{children}</SearchProfileProvider>
        ),
      },
    );
    const url = new URL(
      screen.getByRole("link", { name: "Alchemical Bomb" }).getAttribute("href")!,
      window.location.origin,
    );
    expect(url.pathname).toBe("/search");
    expect(decodeFilterUrl(url.searchParams.get("filter")!)).toEqual(
      expect.objectContaining({
        kind: "compare",
        field: "physical.base_type",
        op: "eq",
        value: "alchemical-bomb",
      }),
    );
    expect(url.searchParams.get("search_profile")).toBe("embeddinggemma");
    expect(url.searchParams.has("q")).toBe(false);
    expect(url.searchParams.has("page")).toBe(false);
    expect(url.searchParams.get("sort")).not.toBe("name_desc");
    expect(screen.getByText("After final use").parentElement).toHaveTextContent(
      "Consumed",
    );
    expect(screen.queryByText("Maximum HP")).toBeNull();
    if (
      presentation.body.kind !== "physical_reference" ||
      !presentation.body.value.consumable
    )
      throw new Error("fixture");
    presentation.body.value.consumable.auto_destroy = knownFact(false);
    presentation.body.value.base_type = unavailableFact("invalid");
    rerender(<RecordPresentation presentation={presentation} onReference={vi.fn()} />);
    expect(screen.getByText("After final use").parentElement).toHaveTextContent(
      "Retained",
    );
    expect(screen.queryByRole("link", { name: "Alchemical Bomb" })).toBeNull();
  } finally {
    window.history.replaceState(previousState, "", previous);
  }
});

it.each([false, true])(
  "links only activities with additional reference details (encounter=%s)",
  (encounter) => {
    const actor = actorFixture();
    const additional = activityFixture("Additional details");
    additional.navigation.embedded_path = [
      { collection: "items", identity: { SnapshotLocal: { index: 1 } } },
    ];
    actor.activities = knownFact([
      { ...activityFixture("Complete summary"), has_reference_details: false },
      additional,
    ]);
    const onReference = vi.fn();
    render(
      <ActorActivities actor={actor} onReference={onReference} encounter={encounter} />,
    );
    expect(screen.getByText("Complete summary")).toBeVisible();
    expect(screen.queryByRole("link", { name: "Complete summary" })).toBeNull();
    const link = screen.getByRole("link", { name: "Additional details" });
    fireEvent.click(link);
    expect(onReference).toHaveBeenCalledExactlyOnceWith(
      "actors:ghoul",
      link,
      additional.navigation,
    );
  },
);

it("labels journal children as Pages even when the product kind is lore", () => {
  const presentation = detailFixture("journals:example", "Journal").presentation;
  const activity = activityFixture("A journal page", "journals:example");
  presentation.identity.kind = "lore";
  presentation.embedded = [
    {
      title: activity.title,
      family: "JournalEntryPage",
      usage: null,
      action_cost: unavailableFact("not_applicable"),
      navigation: {
        ...activity.navigation,
        embedded_path: [
          {
            collection: "/pages",
            identity: { Stable: "page-id" },
          },
        ],
      },
    },
  ];
  render(<RecordPresentation presentation={presentation} onReference={vi.fn()} />);
  expect(screen.getByRole("heading", { name: "Pages" })).toBeVisible();
  expect(screen.getByRole("link", { name: "A journal page" })).toBeVisible();
  expect(screen.queryByText("Owned records")).toBeNull();
});

describe("semantic family presentation", () => {
  it("omits inapplicable spell attack and DC while retaining unavailable values", () => {
    const spell = spellFixture();
    spell.runtime_attack = { state: "not_applicable", value: null, adjustment: null };
    spell.runtime_difficulty_class = {
      state: "not_applicable",
      value: null,
      adjustment: null,
    };
    const { rerender } = render(<SpellReference spell={spell} />);
    expect(screen.queryByText("Spell attack")).toBeNull();
    expect(screen.queryByText("Spell DC")).toBeNull();
    spell.runtime_attack = { state: "missing", value: null, adjustment: null };
    rerender(<SpellReference spell={spell} />);
    expect(screen.getByText("Spell attack")).toBeVisible();
    expect(screen.getByRole("button", { name: "Value is unavailable." })).toBeVisible();
  });
  it.each([
    { compact: false, encounter: false },
    { compact: true, encounter: false },
    { compact: false, encounter: true },
  ])("reuses identity, qualified defenses and units across contexts %j", (context) => {
    const { container } = render(
      <RecordPresentation
        presentation={actorPresentation()}
        onReference={vi.fn()}
        {...context}
      />,
    );
    expect(screen.getByRole("heading", { name: "Ghoul" })).toBeVisible();
    expect(screen.getByText("Monster Core")).toBeVisible();
    expect(screen.getByText("Uncommon")).toBeVisible();
    expect(screen.getByText(/except force, ghost touch, vitality/)).toBeVisible();
    expect(screen.getByText(/double against non-magical attacks/)).toBeVisible();
    expect(screen.getByText("+0")).toBeVisible();
    expect(screen.getByText("25 feet")).toBeVisible();
    expect(screen.getByText("30 feet")).toBeVisible();
    expect(container.querySelectorAll(".actor-reference__defenses")).toHaveLength(1);
    expect(screen.getByRole("heading", { name: "Strikes" })).toBeVisible();
    expect(screen.queryByText("HP") !== null).toBe(!context.encounter);
  });

  it("preserves exact selected identity and owner navigation", () => {
    const onReference = vi.fn();
    const presentation = {
      ...detailFixture("actors:ghoul").presentation,
      identity: summaryFixture("actors:ghoul", "Ghoul Fever"),
    };
    const selected = activityFixture().navigation;
    render(
      <RecordPresentation
        presentation={presentation}
        root={summaryFixture("actors:ghoul", "Ghoul")}
        selection={selected}
        onReference={onReference}
      />,
    );
    expect(screen.getByRole("heading", { name: "Ghoul Fever" })).toBeVisible();
    const parent = screen.getByRole("link", { name: "Return to Ghoul" });
    const destination = new URL(parent.getAttribute("href")!, window.location.origin);
    expect(destination.pathname).toBe("/records/actors:ghoul");
    expect(
      selectedNavigation(
        parseSearchParams(destination.search),
        "actors:ghoul",
        "focus",
      ),
    ).toEqual(selected);
    expect(destination.searchParams.has("at")).toBe(false);
    expect(onReference).not.toHaveBeenCalled();
  });

  it("keeps general-entry lookup secondary to the customized item with native navigation", async () => {
    const onReference = vi.fn();
    const onHelp = vi.fn();
    const detail = detailFixture(
      "actors:caster",
      "Customized staff",
      "equipment:catalog-staff",
    );
    const selected = activityFixture("Customized staff", "actors:caster").navigation;
    const relationship = {
      ...detail.relationships[0],
      origin: "structured",
      kind: "CompendiumProvenance",
      target_title: "Staff",
    };
    const view = (available = true) => (
      <ReferenceHelpProvider onHelp={onHelp}>
        <RecordPresentation
          presentation={detail.presentation}
          root={summaryFixture("actors:caster", "Caster")}
          selection={selected}
          relationships={[
            available
              ? relationship
              : { ...relationship, destination: { kind: "unresolved" } },
          ]}
          onReference={onReference}
        />
      </ReferenceHelpProvider>
    );
    const { rerender } = render(view());
    expect(screen.getByRole("heading", { name: "Customized staff" })).toBeVisible();
    const original = screen.getByRole("link", { name: "Open general entry: Staff" });
    const destination = new URL(original.getAttribute("href")!, window.location.origin);
    expect(destination.pathname).toBe("/records/equipment:catalog-staff");
    expect(destination.search).toBe("");
    fireEvent.click(original, { ctrlKey: true });
    expect(onReference).not.toHaveBeenCalled();
    expect(onHelp).not.toHaveBeenCalled();
    fireEvent.click(original);
    expect(onHelp).toHaveBeenCalledExactlyOnceWith(
      {
        definition_key: null,

        destination: {
          kind: "record",
          navigation: referenceRecordTarget(relationship.destination),
        },
      },
      original,
      undefined,
    );
    expect(onReference).not.toHaveBeenCalled();
    expect(onHelp.mock.calls[0][0].destination).not.toHaveProperty("reading_context");
    expect(screen.getByRole("heading", { name: "Customized staff" })).toBeVisible();
    rerender(view(false));
    expect(
      screen.queryByRole("link", { name: "Open general entry: Staff" }),
    ).toBeNull();
  });

  it("uses verified ability help over an older source relationship in the embedded header", () => {
    const help = {
      definition_key: "action:grab",
      destination: { kind: "definition", key: "action:grab" },
    } as const;
    const activity = { ...activityFixture("Grab"), help };
    const olderSource = detailFixture("actors:ghoul", "Grab", "rules:old-grab")
      .relationships[0];
    const onHelp = vi.fn();
    render(
      <ReferenceHelpProvider onHelp={onHelp}>
        <RecordPresentation
          presentation={{
            ...actorPresentation(),
            identity: summaryFixture("actors:ghoul", "Grab"),
            body: { kind: "activity", value: activity },
          }}
          selection={activity.navigation}
          relationships={[
            {
              ...olderSource,
              origin: "structured",
              kind: "CompendiumProvenance",
              target_title: "Old Grab",
            },
          ]}
          onReference={vi.fn()}
        />
      </ReferenceHelpProvider>,
    );
    const general = screen.getByRole("link", { name: "Open general entry" });
    expect(screen.getAllByRole("link", { name: /^Open general entry/ })).toHaveLength(
      1,
    );
    fireEvent.click(general);
    expect(onHelp).toHaveBeenCalledExactlyOnceWith(help, general, undefined);
    expect(screen.queryByText("General definition")).toBeNull();
  });

  it("shows selected activity traits once in its identity and retains traits on embedded activities", () => {
    const disease = { kind: "trait", value: "disease", label: "Disease" };
    const activity = { ...activityFixture("Ghoul Fever"), traits: [disease] };
    const presentation = {
      ...actorPresentation(),
      identity: { ...summaryFixture("actors:ghoul", "Ghoul Fever"), traits: [disease] },
      body: { kind: "activity" as const, value: activity },
    };
    const { rerender } = render(
      <RecordPresentation presentation={presentation} onReference={vi.fn()} />,
    );
    expect(screen.getAllByText("Disease")).toHaveLength(1);
    expect(screen.queryByRole("link", { name: "Ghoul Fever" })).toBeNull();
    const parent = actorPresentation();
    if (parent.body.kind !== "creature") throw new Error("fixture family");
    parent.body.value.activities = knownFact([activity]);
    rerender(<RecordPresentation presentation={parent} onReference={vi.fn()} />);
    expect(screen.getAllByText("Disease")).toHaveLength(1);
    expect(screen.getByRole("link", { name: "Ghoul Fever" })).toBeVisible();
  });

  it("groups embedded spells by their exact casting entry and retains authored DC and attack", () => {
    const presentation = actorPresentation();
    if (presentation.body.kind !== "creature") throw new Error("fixture family");
    const entry = {
      ...activityFixture("Arcane Prepared"),
      kind: "casting_entry" as const,
      attack: numberFact(23),
      difficulty_class: numberFact(33),
      casting_tradition: knownFact({ value: "arcane", label: "arcane" }),
      preparation: knownFact("prepared"),
    };
    const spell = {
      ...activityFixture("Customized Fireball"),
      kind: "spell" as const,
      casting_entry: entry.navigation,
      association: knownFact("Matched authored entry"),
      navigation: {
        ...entry.navigation,
        embedded_path: [
          { collection: "items", identity: { SnapshotLocal: { index: 1 } } },
        ],
      },
    };
    presentation.body.value.activities = knownFact([entry, spell]);
    const callback = vi.fn();
    render(<RecordPresentation presentation={presentation} onReference={callback} />);
    const group = screen.getByRole("heading", { name: "Spellcasting" }).parentElement!;
    expect(within(group).getByText("33")).toBeVisible();
    expect(within(group).getByText("+23")).toBeVisible();
    expect(within(group).getByText("prepared")).toBeVisible();
    expect(group.querySelector(".actor-casting__spells")).toHaveTextContent(
      "Customized Fireball",
    );
    fireEvent.click(within(group).getByRole("link", { name: "Customized Fireball" }));
    expect(callback).toHaveBeenCalledWith(
      "actors:ghoul",
      expect.any(HTMLElement),
      spell.navigation,
    );
  });

  it.each([false, true])(
    "orders lowercase hazard content roles without duplication (compact=%s)",
    (compact) => {
      const actor = actorFixture();
      actor.activities = knownFact([activityFixture()]);
      const fields = ["description", "stealth", "disable", "routine", "reset"].map(
        (role) => ({
          locator: { record: "hazards:pit", embedded_path: [], field: role },
          role,
          source_fingerprint: null,
          body: { kind: "plain" as const, text: `${role} instructions` },
        }),
      );
      render(
        <RecordPresentation
          presentation={{
            classification: "Hazard 0",
            identity: summaryFixture("hazards:pit", "Hidden Spiked Pit"),
            content: fields,
            embedded: [],
            body: {
              kind: "hazard",
              value: {
                actor,
                detection_dc: {
                  state: "not_applicable",
                  value: null,
                  adjustment: null,
                },
                broken_threshold: {
                  state: "not_applicable",
                  value: null,
                  adjustment: null,
                },
                defense_block: knownFact(true),
                show_saves: true,
                complex: knownFact(false),
                stealth: numberFact(0),
                hardness: numberFact(0),
              },
            },
          }}
          onReference={vi.fn()}
          compact={compact}
        />,
      );
      expect(screen.getByText("Simple Hazard 0")).toBeVisible();
      expect(
        within(screen.getByText("Stealth").parentElement!).getByText("+0"),
      ).toBeVisible();
      expect(screen.queryByText("Perception")).toBeNull();
      expect(screen.queryByText("Languages")).toBeNull();
      expect(screen.getAllByText("stealth instructions")).toHaveLength(1);
      expect(screen.getByRole("heading", { name: "Detection" })).toBeVisible();
      for (const role of ["description", "disable", "routine", "reset"])
        expect(screen.getAllByText(`${role} instructions`)).toHaveLength(1);
      if (compact) return;
      const description = screen.getByText("description instructions");
      const detection = screen.getByText("Stealth");
      expect(
        description.compareDocumentPosition(detection) &
          Node.DOCUMENT_POSITION_FOLLOWING,
      ).toBeTruthy();
      const disable = screen.getByText("disable instructions");
      const hardness = screen.getByText("Hardness");
      const routine = screen.getByText("routine instructions");
      expect(
        hardness.compareDocumentPosition(disable) & Node.DOCUMENT_POSITION_FOLLOWING,
      ).toBeTruthy();
      expect(
        routine.compareDocumentPosition(
          screen.getByRole("heading", { name: "Strikes" }),
        ) & Node.DOCUMENT_POSITION_FOLLOWING,
      ).toBeTruthy();
      expect(screen.getByRole("heading", { name: "Reset" })).toBeVisible();
    },
  );

  it.each(["AC", "HP", "Hardness", "Fortitude", "Reflex", "Will", "Stealth"])(
    "retains the supplied hazard %s adjustment and explanation",
    async (label) => {
      const adjusted: NumberFactView = {
        ...numberFact(11),
        adjustment: {
          authored: 12,
          applied: [
            {
              source: "condition:frightened",
              label: "Frightened",
              modifier_type: "status",
              value: -1,
            },
          ],
          suppressed: [
            {
              source: "condition:sickened",
              label: "Sickened",
              modifier_type: "status",
              value: -1,
            },
          ],
          notes: [
            {
              source: "condition:context",
              label: "Conditional defense",
              reason: "Additional qualification.",
            },
          ],
        },
      };
      const actor = actorFixture();
      // Only this field carries an explanation. A swapped source must fail.
      if (label === "AC") actor.armor_class = adjusted;
      if (label === "HP") actor.maximum_hp = adjusted;
      if (label === "Fortitude") actor.saves.fortitude = adjusted;
      if (label === "Reflex") actor.saves.reflex = adjusted;
      if (label === "Will") actor.saves.will = adjusted;
      render(
        <RecordPresentation
          encounter
          presentation={{
            classification: "Hazard 1",
            identity: summaryFixture("hazards:pit", "Pit"),
            content: [],
            embedded: [],
            body: {
              kind: "hazard",
              value: {
                actor,
                detection_dc: {
                  state: "not_applicable",
                  value: null,
                  adjustment: null,
                },
                broken_threshold: {
                  state: "not_applicable",
                  value: null,
                  adjustment: null,
                },
                defense_block: knownFact(true),
                show_saves: true,
                complex: knownFact(false),
                stealth: label === "Stealth" ? adjusted : numberFact(8),
                hardness: label === "Hardness" ? adjusted : numberFact(5),
              },
            },
          }}
          onReference={vi.fn()}
        />,
      );
      const signed = ["Fortitude", "Reflex", "Will", "Stealth"].includes(label);
      const control = screen.getByRole("button", {
        name: new RegExp(`Show explanation for ${label}:`),
      });
      expect(control.closest(".record-fact")).toHaveTextContent(signed ? "+11" : "11");
      fireEvent.click(control);
      const explanation = within(
        await screen.findByRole("region", { name: `${label} calculation` }),
      );
      expect(explanation.getByRole("row", { name: /Original/ })).toHaveTextContent(
        signed ? "+12" : "12",
      );
      expect(explanation.getByRole("row", { name: /Frightened/ })).toHaveTextContent(
        "-1",
      );
      expect(explanation.getByRole("row", { name: /Sickened/ })).toHaveTextContent(
        "Overridden",
      );
      expect(
        explanation.getByRole("row", { name: /Conditional defense/ }),
      ).toHaveTextContent("Additional qualification.");
      expect(explanation.getByRole("row", { name: /Effective/ })).toHaveTextContent(
        signed ? "+11" : "11",
      );
    },
  );

  it.each(["invalid", "missing", "null"] as const)(
    "retains required IWR magnitude (%s), explicit null/invalid qualifiers and known zero",
    (state) => {
      const presentation = actorPresentation();
      if (presentation.body.kind !== "creature") throw new Error("fixture family");
      presentation.body.value.resistances = knownFact([
        {
          damage_type: knownFact({ value: "fire", label: "fire" }),
          magnitude: { state, value: null, adjustment: null },
          exceptions: unavailableFact(state),
          double_against: unavailableFact(state),
        },
        {
          damage_type: knownFact({ value: "cold", label: "cold" }),
          magnitude: numberFact(0),
          exceptions: knownFact([]),
          double_against: unavailableFact("not_applicable"),
        },
      ]);
      render(<RecordPresentation presentation={presentation} onReference={vi.fn()} />);
      const row = screen.getByText("Resistances").parentElement!;
      expect(row).toHaveTextContent(
        state === "missing"
          ? "fire —; cold 0"
          : `fire [${state}] (exceptions [${state}]) (double against [${state}]); cold 0`,
      );
      expect(row).not.toHaveTextContent("not_applicable");
    },
  );

  it("retains unavailable damage qualifiers and authored clears without fabricating patch fields", () => {
    const damage = knownFact([
      {
        id: "0",
        formula: knownFact("1d6"),
        damage_type: knownFact({ value: "fire", label: "fire" }),
        kinds: unavailableFact<string[]>("invalid"),
        category: unavailableFact<string>("null"),
        materials: unavailableFact<string[]>("missing"),
        apply_modifier: knownFact(false),
      },
    ]);
    const { container, rerender } = render(<DamageComponents damage={damage} />);
    expect(container).toHaveTextContent("1d6 fire; kinds [invalid]");
    expect(container).not.toHaveTextContent("materials");
    rerender(<DamageComponents damage={damage} patch />);
    expect(container).toHaveTextContent("kinds [invalid]; category cleared");
    expect(container).not.toHaveTextContent("materials");
  });

  it.each(["invalid", "null"] as const)(
    "retains unavailable enclosing spell and defense qualifier states (%s)",
    (state) => {
      const spell = spellFixture();
      spell.forms = unavailableFact(state);
      spell.defense = knownFact({
        statistic: knownFact("Reflex"),
        basic: unavailableFact(state),
        passive: unavailableFact(state),
      });
      render(
        <RecordPresentation
          presentation={{
            classification: "Reference",
            identity: summaryFixture("spells:test", "Spell"),
            content: [],
            embedded: [],
            body: { kind: "spell", value: spell },
          }}
          onReference={vi.fn()}
        />,
      );
      expect(screen.getByText("Spell forms").parentElement).toHaveTextContent(
        `[${state}]`,
      );
      expect(screen.getByText("Defense").parentElement).toHaveTextContent(
        `Reflex; basic save [${state}]; passive defense [${state}]`,
      );
      expect(screen.queryByText("Basic Reflex")).toBeNull();
    },
  );

  it("renders partial casting-form changes and the form’s damage increase", () => {
    const spell = spellFixture();
    const missing = <T,>() => unavailableFact<T>();
    const changes: SpellChangeView = {
      cast: missing(),
      range: unavailableFact("null"),
      target: missing(),
      area: missing(),
      defense: missing(),
      duration: missing(),
      sustained: missing(),
      traits: missing(),
      traditions: missing(),
      damage: missing(),
      heightening: knownFact({
        kind: missing(),
        interval: { state: "missing", value: null, adjustment: null },
        area: { state: "missing", value: null, adjustment: null },
        damage: knownFact([{ id: "0", formula: knownFact("1d8+8") }]),
        levels: missing(),
      }),
    };
    spell.forms = knownFact([
      {
        id: "living",
        name: knownFact("Heal the Living"),
        sort: numberFact(0),
        changes: knownFact(changes),
      },
    ]);
    render(
      <RecordPresentation
        presentation={{
          classification: "Reference",
          identity: summaryFixture("spells:heal", "Heal"),
          content: [],
          embedded: [],
          body: { kind: "spell", value: spell },
        }}
        onReference={vi.fn()}
      />,
    );
    expect(screen.getByText("Basic Reflex")).toBeVisible();
    expect(screen.getByText("20 feet burst")).toBeVisible();
    expect(screen.getByText("2 actions")).toBeVisible();
    expect(screen.queryByText("None")).toBeNull();
    const form = screen.getByRole("heading", {
      name: "Heal the Living",
    }).parentElement!;
    expect(within(form).getByText("1d8+8")).toBeVisible();
    expect(within(form).getByText("Cleared")).toBeVisible();
    expect(within(form).queryByText("—")).toBeNull();
    expect(screen.queryByText("Cost")).toBeNull();
    expect(screen.queryByText("Requirements")).toBeNull();
  });

  it("reads computed casting forms as current facts while preserving meaningful absence and heightening context", async () => {
    const absent = <T,>() => unavailableFact<T>("not_applicable");
    const changes: SpellChangeView = {
      cast: knownFact({ glyph: "two_actions", label: "2 actions" }),
      range: knownFact(""),
      target: absent(),
      area: absent(),
      defense: unavailableFact("null"),
      duration: absent(),
      sustained: absent(),
      traits: absent(),
      traditions: absent(),
      heightening: absent(),
      damage: knownFact([
        {
          id: "living",
          formula: knownFact("(1d8+8) + 2 × (1d8+8)"),
          damage_type: knownFact({ value: "vitality", label: "vitality" }),
          kinds: knownFact(["healing"]),
          category: unavailableFact("null"),
          materials: knownFact([]),
          apply_modifier: knownFact(false),
        },
      ]),
    };
    const { container } = render(
      <SpellChanges
        effective
        changes={changes}
        rankChanges={[
          {
            fact: { kind: "damage", component_id: "living" },
            base_rank: 1,
            base_value: "1d8+8 vitality; healing",
            explanation: "+1d8+8 per additional rank",
          },
        ]}
      />,
    );
    expect(screen.getByText("None").parentElement).toHaveTextContent("Defense");
    expect(screen.getByText("(1d8+8) + 2 × (1d8+8)")).toBeVisible();
    expect(container).not.toHaveTextContent(
      /category|materials|modifier|Empty|Cleared/,
    );
    fireEvent.click(
      screen.getByRole("button", { name: /Heightening details for Damage:/ }),
    );
    expect(await screen.findByRole("dialog")).toHaveTextContent(
      "Base rank: 1d8+8 vitality; healing",
    );
  });

  it("distinguishes unavailable actor collections from known empty without substituting zero", () => {
    const presentation = actorPresentation();
    if (presentation.body.kind !== "creature") throw new Error("fixture family");
    presentation.body.value.armor_class = {
      state: "invalid",
      value: null,
      adjustment: null,
    };
    presentation.body.value.activities = unavailableFact("invalid");
    const { rerender } = render(
      <RecordPresentation presentation={presentation} onReference={vi.fn()} />,
    );
    expect(screen.getByText("AC").parentElement).toHaveTextContent("[invalid]");
    expect(screen.getByText("Activities").parentElement).toHaveTextContent("[invalid]");
    expect(screen.queryByRole("heading", { name: "Strikes" })).toBeNull();
    presentation.body.value.activities = knownFact([]);
    rerender(<RecordPresentation presentation={presentation} onReference={vi.fn()} />);
    expect(screen.queryByText("Activities")).toBeNull();
    expect(screen.getByText("AC").parentElement).toHaveTextContent("[invalid]");
    expect(screen.queryByRole("heading", { name: "Strikes" })).toBeNull();
  });
  it("retains physical and table reference facts and exact embedded navigation", () => {
    const callback = vi.fn();
    const table = detailFixture("tables:wonder", "Rod of Wonder").presentation;
    const child = activityFixture("Result 1–10", "tables:wonder").navigation;
    const { rerender } = render(
      <RecordPresentation
        presentation={{
          ...table,
          body: {
            kind: "roll_table",
            value: {
              roll_note: "Reference rolls may repeat; results are not consumed.",
              formula: knownFact("1d100"),
              results: knownFact([
                {
                  range: knownFact([1, 10]),
                  link: {
                    title: "Result 1–10",
                    family: "TableResult",
                    usage: "range 1–10",
                    action_cost: unavailableFact("not_applicable"),
                    navigation: child,
                  },
                },
              ]),
            },
          },
        }}
        onReference={callback}
      />,
    );
    expect(screen.getByText("1d100")).toBeVisible();
    fireEvent.click(screen.getByRole("link", { name: "Result 1–10" }));
    expect(callback).toHaveBeenCalledWith(
      "tables:wonder",
      expect.any(HTMLElement),
      child,
    );
    rerender(
      <RecordPresentation
        presentation={{
          ...table,
          body: {
            kind: "table_result",
            value: {
              range: knownFact("1–10"),
              weight: numberFact(0),
              result_type: knownFact("Text"),
            },
          },
        }}
        onReference={callback}
      />,
    );
    expect(screen.getByText("1–10")).toBeVisible();
    expect(screen.getByText("0")).toBeVisible();
    rerender(
      <RecordPresentation
        presentation={{
          ...table,
          body: {
            kind: "physical_reference",
            value: {
              base_type: unavailableFact("missing"),
              details: null,
              quantity: numberFact(1),
              material: unavailableFact("not_applicable"),
              size: unavailableFact("not_applicable"),
              usage: knownFact("held in one hand"),
              bulk: numberFact(0.1),
              price: knownFact({
                pp: { ...unavailableFact<number>("missing"), adjustment: null },
                gp: numberFact(10),
                sp: { ...unavailableFact<number>("missing"), adjustment: null },
                cp: { ...unavailableFact<number>("missing"), adjustment: null },
              }),
              consumable: null,
              price_per: numberFact(1),
            },
          },
        }}
        onReference={callback}
      />,
    );
    expect(screen.getByText("held in one hand")).toBeVisible();
    expect(screen.getByText("L")).toBeVisible();
    expect(screen.getByText("10 gp")).toBeVisible();
  });
});

it("puts spell operating facts before prose without losing authored headings or unavailable facts", () => {
  const detail = detailFixture("spells:allfood", "Allfood");
  detail.presentation.body = {
    kind: "spell",
    value: {
      ...spellFixture(),
      target: knownFact("one object"),
      requirements: unavailableFact("invalid"),
    },
  };
  const locator = {
    record: detail.record.record_key,
    embedded_path: [],
    field: "/system/description/value",
  };
  detail.presentation.content = [
    {
      locator,
      role: "description",
      source_fingerprint: null,
      body: {
        kind: "html",
        inclusions: [],
        html: "<p>You transform one object.</p><h4>Heightened (4th)</h4><p>The food has a longer duration.</p>",
        controls: [],
      },
    },
    {
      locator: { ...locator, field: "/system/notes" },
      role: "notes",
      source_fingerprint: null,
      body: { kind: "plain", text: "A separate supplied note." },
    },
  ];
  render(
    <RecordPresentation presentation={detail.presentation} onReference={vi.fn()} />,
  );
  const description = screen.getByText("You transform one object.");
  expect(
    screen.getByText("one object").compareDocumentPosition(description) &
      Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy();
  expect(screen.getByText("Requirements").parentElement).toHaveTextContent("invalid");
  expect(screen.queryByRole("heading", { name: "Description" })).toBeNull();
  expect(screen.getByRole("heading", { name: "Heightened (4th)" })).toBeVisible();
  expect(screen.getByText("The food has a longer duration.")).toBeVisible();
  expect(screen.getByRole("heading", { name: "Notes" })).toBeVisible();
  expect(screen.getByText("A separate supplied note.")).toBeVisible();
});

it("keeps the field label when the principal description is unavailable", () => {
  const detail = detailFixture("actions:example", "Example");
  detail.presentation.content = [
    {
      locator: {
        record: detail.record.record_key,
        embedded_path: [],
        field: "/system/description/value",
      },
      role: "description",
      source_fingerprint: null,
      body: { kind: "unavailable", state: "invalid" },
    },
  ];
  render(
    <RecordPresentation presentation={detail.presentation} onReference={vi.fn()} />,
  );
  expect(screen.getByRole("heading", { name: "Description" })).toBeVisible();
  expect(screen.getByRole("alert")).toHaveTextContent("Content unavailable: invalid");
});

describe("Rust-owned optional spell presentation", () => {
  it("omits only facts the projection explicitly marks absent", () => {
    const spell = {
      ...spellFixture(),
      requirements: null,
      cost: null,
      casting_entry: null,
    };
    render(
      <RecordPresentation
        presentation={{
          classification: "Reference",
          identity: summaryFixture("spell:test", "Test spell"),
          body: { kind: "spell", value: spell },
          content: [],
          embedded: [],
        }}
        onReference={vi.fn()}
      />,
    );
    expect(screen.queryByText("Requirements")).toBeNull();
    expect(screen.queryByText("Cost")).toBeNull();
    expect(screen.queryByText("Casting entry")).toBeNull();
    expect(screen.getByText("Cast")).toBeVisible();
  });

  it("retains optional facts when their parent is unavailable and retains known zero", () => {
    const spell = {
      ...spellFixture(),
      requirements: unavailableFact<string>("invalid"),
      cost: knownFact("0"),
      casting_entry: unavailableFact<string>("missing"),
    };
    render(
      <RecordPresentation
        presentation={{
          classification: "Reference",
          identity: summaryFixture("spell:test", "Test spell"),
          body: { kind: "spell", value: spell },
          content: [],
          embedded: [],
        }}
        onReference={vi.fn()}
      />,
    );
    const requirements = screen.getByText("Requirements").parentElement!;
    expect(within(requirements).getByText("[invalid]")).toBeVisible();
    expect(screen.queryByText("Casting entry")).toBeNull();
    const cost = screen.getByText("Cost").parentElement!;
    expect(within(cost).getByText("0")).toBeVisible();
  });
});

describe("optional authored reference facts", () => {
  it("omits an explicitly absent baseline area while preserving a patch clear", () => {
    const spell = { ...spellFixture(), area: null };
    const { rerender } = render(<SpellReference spell={spell} />);
    expect(screen.queryByText("Area")).toBeNull();
    const absent = <T,>() => unavailableFact<T>("missing");
    rerender(
      <SpellChanges
        changes={{
          cast: absent(),
          range: absent(),
          target: absent(),
          area: unavailableFact("null"),
          defense: absent(),
          duration: absent(),
          sustained: absent(),
          traits: absent(),
          traditions: absent(),
          damage: absent(),
          heightening: absent(),
        }}
      />,
    );
    expect(screen.getByText("Area").parentElement).toHaveTextContent("Cleared");
  });

  it.each(["missing", "null", "invalid"] as const)(
    "retains a supplied unavailable baseline area (%s)",
    (state) => {
      render(
        <SpellReference spell={{ ...spellFixture(), area: unavailableFact(state) }} />,
      );
      expect(screen.getByText("Area").parentElement).toHaveTextContent(
        state === "missing" ? "—" : `[${state}]`,
      );
    },
  );

  it.each(["missing", "null", "invalid", "value"] as const)(
    "omits only missing price units (%s) and preserves known zero price",
    (state) => {
      render(
        <RecordPresentation
          presentation={{
            classification: "Reference",
            identity: summaryFixture("equipment:staff", "Staff"),
            content: [],
            embedded: [],
            body: {
              kind: "physical_reference",
              value: {
                base_type: unavailableFact("missing"),
                details: null,
                quantity: numberFact(1),
                material: unavailableFact("not_applicable"),
                size: unavailableFact("not_applicable"),
                usage: knownFact("held in one hand"),
                price: knownFact({
                  pp: { ...unavailableFact<number>("missing"), adjustment: null },
                  gp: { ...unavailableFact<number>("missing"), adjustment: null },
                  sp: { ...unavailableFact<number>("missing"), adjustment: null },
                  cp: numberFact(0),
                }),
                consumable: null,
                price_per:
                  state === "value"
                    ? numberFact(0)
                    : { state, value: null, adjustment: null },
                bulk: numberFact(0),
              },
            },
          }}
          onReference={vi.fn()}
        />,
      );
      expect(screen.getByText("Price").parentElement).toHaveTextContent("0 cp");
      if (state === "missing") expect(screen.queryByText("Price per")).toBeNull();
      else
        expect(screen.getByText("Price per").parentElement).toHaveTextContent(
          state === "value" ? "0" : `[${state}]`,
        );
    },
  );

  it.each(["missing", "null", "invalid"] as const)(
    "omits absent damage category (%s) without hiding required damage facts",
    (state) => {
      const { container } = render(
        <DamageComponents
          damage={knownFact([
            {
              id: "generated-id",
              formula: unavailableFact("missing"),
              damage_type: unavailableFact("null"),
              kinds: knownFact([]),
              category: unavailableFact(state),
              materials: knownFact([]),
              apply_modifier: knownFact(false),
            },
          ])}
        />,
      );
      expect(container).toHaveTextContent("— [null]");
      if (state === "invalid")
        expect(container).toHaveTextContent("category [invalid]");
      else expect(container).not.toHaveTextContent("category");
    },
  );

  it("keeps distinct damage rows without mechanical numbering or authored IDs", () => {
    const component = (id: string, formula: string, damageType: string) => ({
      id,
      formula: knownFact(formula),
      damage_type: knownFact({ value: damageType, label: damageType }),
      kinds: knownFact([]),
      category: unavailableFact<string>("null"),
      materials: knownFact([]),
      apply_modifier: knownFact(false),
    });
    const { container } = render(
      <DamageComponents
        damage={knownFact([
          component("p36zyj2o94q5m2av6t6a", "1d6", "fire"),
          component("0", "2d8", "cold"),
        ])}
      />,
    );
    expect(
      [...container.querySelectorAll(".record-damage p")].map((row) => row.textContent),
    ).toEqual(["1d6 fire", "2d8 cold"]);
    expect(container).not.toHaveTextContent("Damage component");
    expect(container).not.toHaveTextContent("p36zyj2o94q5m2av6t6a");
    expect(container).not.toHaveTextContent("Damage 0");
  });
});

it("shows structured frequency only when the matching description is unavailable", () => {
  const activity = activityFixture("Soul Scream");
  activity.frequency = knownFact({
    maximum: numberFact(1),
    interval: knownFact("day"),
    repeats_description: true,
  });
  const presentation: RecordPresentationView = {
    ...actorPresentation(),
    body: { kind: "activity", value: activity },
    content: [
      {
        locator: {
          record: activity.navigation.record_key,
          embedded_path: [],
          field: "/system/description/value",
        },
        role: "description",
        source_fingerprint: null,
        body: {
          kind: "html",
          html: "<p><strong>Frequency</strong> once per day</p><hr /><p>Effect</p>",
          controls: [],
          inclusions: [],
        },
      },
    ],
  };
  const onReference = vi.fn();
  const { rerender } = render(
    <RecordPresentation presentation={presentation} onReference={onReference} />,
  );
  expect(screen.getByText("Frequency").parentElement).toHaveTextContent("once per day");
  expect(screen.getByText("Effect")).toBeVisible();

  rerender(
    <RecordPresentation
      presentation={{ ...presentation, content: [] }}
      onReference={onReference}
    />,
  );
  expect(screen.getByText("1 per day")).toBeVisible();
});

it("keeps authored qualifiers beside their numbers and general save notes scoped to the group", () => {
  const presentation = actorPresentation();
  if (presentation.body.kind !== "creature") throw new Error("creature");
  const actor = presentation.body.value;
  actor.defense_notes.armor_class = knownFact("21 while broken");
  actor.defense_notes.hit_points = knownFact("void healing");
  actor.defense_notes.all_saves = knownFact("+2 status vs. magic");
  actor.defense_notes.fortitude = knownFact("against disease");
  actor.hardness = numberFact(0);
  actor.ritual_difficulty_class = numberFact(23);
  const activity = activityFixture("Focus casting");
  activity.focus_capacity = numberFact(3);
  activity.frequency = knownFact({
    maximum: numberFact(1),
    interval: knownFact("minute"),
  });
  actor.activities = knownFact([activity]);
  const { rerender } = render(
    <RecordPresentation presentation={presentation} onReference={vi.fn()} />,
  );
  expect(
    screen.getByText("AC", { selector: "strong" }).parentElement,
  ).toHaveTextContent("AC 16 21 while broken");
  expect(
    screen.getByText("HP", { selector: "strong" }).parentElement,
  ).toHaveTextContent("HP 20 void healing");
  expect(
    screen.getByText("Fortitude", { selector: "strong" }).parentElement,
  ).toHaveTextContent("Fortitude +7 against disease");
  expect(screen.queryByText("All saves")).toBeNull();
  expect(screen.getByText("+2 status vs. magic").parentElement).toHaveTextContent(
    "Fortitude +7 against disease",
  );
  expect(screen.queryByText("AC notes")).toBeNull();
  expect(screen.queryByText("HP notes")).toBeNull();
  for (const text of [
    "+2 status vs. magic",
    "Focus capacity",
    "Ritual DC",
    "1 per minute",
    "Hardness",
  ]) {
    expect(screen.getByText(text)).toBeVisible();
  }
  rerender(<ActorDefenses actor={actor} hideHitPoints />);
  expect(
    screen.getByText("HP", { selector: "strong" }).parentElement,
  ).toHaveTextContent("HP void healing");
  expect(
    screen.getByText("HP", { selector: "strong" }).parentElement,
  ).not.toHaveTextContent("20");
});

it("opens verified self effects through the shared preview and leaves unverified labels as text", () => {
  const actor = actorFixture();
  const activity = activityFixture("Ward");
  activity.has_reference_details = false;
  const target = {
    ...activity.navigation,
    record_key: "effects:ward",
    embedded_path: [],
    source_fingerprint: null,
  };
  activity.self_effect = knownFact({
    name: knownFact("Ward effect"),
    authored_target: knownFact("Compendium.pf2e.effects.Item.ward"),
    navigation: target,
  });
  activity.strike_effects = knownFact([
    {
      name: knownFact("unresolved-poison"),
      authored_target: knownFact("unresolved-poison"),
      navigation: null,
    },
  ]);
  actor.activities = knownFact([activity]);
  const onReference = vi.fn();
  const { rerender } = render(
    <ActorActivities actor={actor} onReference={onReference} />,
  );
  fireEvent.click(screen.getByRole("link", { name: "Preview Ward effect" }));
  expect(onReference).toHaveBeenCalledWith("effects:ward", expect.anything(), target);
  expect(screen.getByText("unresolved-poison")).toBeVisible();
  activity.self_effect.value!.navigation = null;
  rerender(<ActorActivities actor={actor} onReference={onReference} />);
  expect(screen.queryByRole("link", { name: "Preview Ward effect" })).toBeNull();
  expect(screen.getByText(/Ward effect.*reference unavailable/)).toBeVisible();
});

it("presents consumable spell semantics, exact navigation, package prices and source counts", () => {
  const navigation = {
    record_key: "equipment:wand",
    embedded_path: [{ collection: "/system/spell", identity: { Stable: "spell" } }],
    field: null,
    passage: null,
    source_fingerprint: null,
    spell_rank: 2,
  };
  const consumable = {
    category: knownFact("wand"),
    damage: unavailableFact<import("../../generated/atlas").ConsumableDamageView>(),
    spell: knownFact({
      title: "Heal",
      family: "spell",
      navigation,
      usage: null,
      action_cost: unavailableFact<import("../../generated/atlas").ActionCostView>(),
    }),
    maximum_hp: { state: "missing" as const, value: null, adjustment: null },
    hardness: { state: "missing" as const, value: null, adjustment: null },
    auto_destroy: { state: "missing" as const, value: null },
    spell_presented_inline: false,
    maximum_uses: numberFact(500),
    source_uses: numberFact(420),
  };
  const presentation: RecordPresentationView = {
    classification: "Item",
    identity: summaryFixture("equipment:wand", "Wand"),
    content: [
      {
        locator: {
          record: "equipment:wand",
          embedded_path: [],
          field: "/system/description/value",
        },
        source_fingerprint: null,
        role: "description",
        body: { kind: "plain", text: "The exact wand activation and frequency." },
      },
    ],
    embedded: [],
    body: {
      kind: "physical_reference",
      value: {
        base_type: unavailableFact("missing"),
        details: null,
        quantity: numberFact(10),
        material: unavailableFact("not_applicable"),
        size: unavailableFact("not_applicable"),
        consumable,
        usage: knownFact("Held in one hand"),
        bulk: numberFact(0.1),
        price_per: numberFact(10),
        price: knownFact({
          pp: numberFact(0),
          gp: numberFact(1),
          sp: numberFact(0),
          cp: numberFact(0),
        }),
      },
    },
  };
  const onReference = vi.fn();
  const { rerender } = render(
    <RecordPresentation presentation={presentation} onReference={onReference} />,
    { wrapper: RouterTestContext },
  );
  expect(
    screen
      .getByText("Price per 10")
      .compareDocumentPosition(
        screen.getByText("The exact wand activation and frequency."),
      ) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy();
  expect(screen.getByText("Uses").parentElement).toHaveTextContent("420 / 500");
  expect(screen.getByText("Quantity").parentElement).toHaveTextContent("10");
  expect(screen.getByText("Price per 10").parentElement?.textContent).toBe(
    "Price per 10 1 gp",
  );
  expect(screen.getByText("Spell").parentElement).toHaveTextContent("Heal · Rank 2");
  fireEvent.click(screen.getByRole("link", { name: "Heal" }));
  expect(onReference).toHaveBeenCalledWith(
    "equipment:wand",
    expect.any(HTMLElement),
    navigation,
  );
  expect(screen.queryByText("Contents")).toBeNull();
  expect(screen.getByText("Category").parentElement).toHaveTextContent("wand");
  presentation.identity.traits = [
    {
      kind: "trait",
      value: "wand",
      label: "Wand",
      trait_key: "trait:wand",
      help: {
        definition_key: "trait:wand",

        destination: { kind: "definition", key: "trait:wand" },
      },
    },
  ];
  consumable.spell_presented_inline = true;
  consumable.source_uses = numberFact(1);
  consumable.maximum_uses = numberFact(1);
  if (presentation.body.kind === "physical_reference")
    presentation.body.value.quantity = numberFact(1);
  rerender(
    <RecordPresentation presentation={presentation} onReference={onReference} />,
  );
  expect(screen.queryByText("Spell")).toBeNull();
  expect(screen.queryByText("Uses")).toBeNull();
  expect(screen.queryByText("Quantity")).toBeNull();
  expect(screen.queryByText("Category")).toBeNull();
  expect(screen.getByRole("link", { name: "Wand" })).toBeVisible();
});

it("lets creature browse introductions lead directly into prose while keeping later notes and encounter headings", () => {
  const presentation = actorPresentation();
  presentation.content = [
    {
      locator: {
        record: "actors:ghoul",
        embedded_path: [],
        field: "/system/details/publicNotes",
      },
      role: "notes",
      source_fingerprint: null,
      body: {
        kind: "html",
        html: "<p>Complete creature introduction.</p><h4>Authored lore heading</h4>",
        controls: [],
        inclusions: [],
      },
    },
    {
      locator: {
        record: "actors:ghoul",
        embedded_path: [],
        field: "/system/details/privateNotes",
      },
      role: "notes",
      source_fingerprint: null,
      body: { kind: "plain", text: "Separate permitted notes." },
    },
  ];
  const { rerender } = render(
    <RecordPresentation presentation={presentation} onReference={vi.fn()} />,
  );
  const intro = screen.getByText("Complete creature introduction.");
  expect(
    within(intro.closest("section")!).queryByRole("heading", { name: "Notes" }),
  ).toBeNull();
  expect(screen.getByRole("heading", { name: "Authored lore heading" })).toBeVisible();
  expect(
    within(screen.getByText("Separate permitted notes.").closest("section")!).getByRole(
      "heading",
      { name: "Notes" },
    ),
  ).toBeVisible();
  rerender(
    <RecordPresentation presentation={presentation} onReference={vi.fn()} encounter />,
  );
  expect(screen.getAllByRole("heading", { name: "Notes" })).toHaveLength(2);
});

it("keeps the Notes heading when the opening creature field is unavailable", () => {
  const presentation = actorPresentation();
  presentation.content = [
    {
      locator: {
        record: "actors:ghoul",
        embedded_path: [],
        field: "/system/details/publicNotes",
      },
      role: "notes",
      source_fingerprint: null,
      body: { kind: "unavailable", state: "invalid" },
    },
  ];
  render(<RecordPresentation presentation={presentation} onReference={vi.fn()} />);
  expect(screen.getByRole("heading", { name: "Notes" })).toBeVisible();
});

it("links the verified class using local reading and an exact native URL", () => {
  const open = vi.fn();
  const detail = detailFixture("classfeatures:rage", "Rage");
  const presentation = {
    ...detail.presentation,
    class_feature_class: {
      record_key: "classes:barbarian",
      title: "Barbarian",
    },
  };
  render(
    <ReferenceHelpProvider onReference={open}>
      <RecordPresentation presentation={presentation} onReference={open} />
    </ReferenceHelpProvider>,
    { wrapper: RouterTestContext },
  );

  const link = screen.getByRole("link", { name: "Barbarian" });
  expect(link).toHaveAttribute("href", "/records/classes:barbarian");
  expect(link.parentElement).toHaveTextContent("Class · Barbarian");
  fireEvent.click(link, { metaKey: true });
  expect(open).not.toHaveBeenCalled();
  fireEvent.click(link);
  expect(open).toHaveBeenCalledExactlyOnceWith("classes:barbarian", link);
});

function dedicationFixture() {
  const detail = detailFixture(
    "feats-srd:dedication",
    "Dandy Dedication",
    "journals:archetypes",
  );
  const field = detail.presentation.content[0];
  const relationship = detail.relationships[0];
  if (relationship.destination.kind !== "resolved_record")
    throw new Error("Expected a fixture reference");
  const navigation = {
    ...relationship.destination.target,
    embedded_path: [{ collection: "/pages", identity: { Stable: "dandy" } }],
  };
  relationship.destination = { kind: "resolved_embedded", target: navigation };
  detail.presentation.identity.publication = "Player Core 2";
  field.body = {
    kind: "html",
    html: '<p>Dedication rules.</p><p><span data-atlas-reference="0">Dandy</span></p>',
    controls: [],
    inclusions: [],
  };
  field.section_rendering = {
    selection_version: "structural-source-sections/v4",
    html: '<p data-atlas-source-section="0">Dedication rules.</p><p data-atlas-source-section="1"><span data-atlas-reference="0">Dandy</span></p>',
  };
  detail.presentation.journal_link = {
    kind: "archetype",
    label: "Dandy",
    navigation,
    ordinal: 0,
    source: field.locator,
  };
  return { detail, navigation };
}

it("shows the verified archetype link once above Source and follows its exact embedded address", () => {
  const { detail, navigation } = dedicationFixture();
  const onReference = vi.fn();
  render(
    <RouterTestContext>
      <RecordDetailPane detail={detail} loading={false} onReference={onReference} />
    </RouterTestContext>,
  );

  const link = screen.getByRole("link", { name: "Dandy" });
  expect(link.parentElement).toHaveTextContent("Archetype: Dandy");
  expect(link.parentElement?.nextElementSibling).toHaveTextContent(
    "Source: Player Core 2",
  );
  expect(link).toHaveAttribute(
    "href",
    destinationHref(
      recordDestination({ recordKey: navigation.record_key, selection: navigation }),
      atlasRouter,
    ),
  );
  expect(screen.getByText("Dedication rules.")).toBeVisible();
  fireEvent.click(link, { metaKey: true });
  expect(onReference).not.toHaveBeenCalled();
  fireEvent.click(link);
  expect(onReference).toHaveBeenCalledWith(navigation.record_key, link, navigation);
});

it("keeps the authored archetype occurrence available in body-only and source-section views", () => {
  const { detail } = dedicationFixture();
  const onReference = vi.fn();
  const view = render(
    <RouterTestContext>
      <RecordPresentation
        hideIdentity
        presentation={detail.presentation}
        relationships={detail.relationships}
        onReference={onReference}
      />
    </RouterTestContext>,
  );

  expect(screen.getByRole("link", { name: "Dandy" })).toHaveAttribute(
    "data-atlas-reference",
    "0",
  );
  view.rerender(
    <RouterTestContext>
      <SourceSectionSelectionContext
        value={{
          seed: { kind: "record", record_key: detail.record.record_key },
          selection: null,
          generation: detail.artifact_generation,
        }}
      >
        <RecordDetailPane detail={detail} loading={false} onReference={onReference} />
      </SourceSectionSelectionContext>
    </RouterTestContext>,
  );
  const authoredLink = screen
    .getAllByRole("link", { name: "Dandy" })
    .find((link) => link.hasAttribute("data-atlas-reference"));
  expect(authoredLink?.closest("[data-atlas-source-section]")).toHaveAttribute(
    "data-atlas-source-section",
    "1",
  );
});

it("moves an emphasized ancestry reference without losing the introduction or requiring a publication", () => {
  const { detail, navigation } = dedicationFixture();
  const { presentation } = detail;
  const field = presentation.content[0];
  presentation.identity.publication = null;
  presentation.identity.title = "Elf";
  presentation.journal_link = {
    kind: "ancestry",
    source: field.locator,
    ordinal: 0,
    navigation,
    label: "Elf",
  };
  field.body = {
    kind: "html",
    html: '<p><em>Elven history.</em></p><p><em><span data-atlas-reference="0">Elf</span></em></p>',
    controls: [],
    inclusions: [],
  };
  const open = vi.fn();
  render(
    <RouterTestContext>
      <RecordPresentation
        presentation={presentation}
        relationships={detail.relationships}
        onReference={open}
      />
    </RouterTestContext>,
  );
  expect(screen.getByText("Elven history.").tagName).toBe("EM");
  expect(screen.queryByRole("link", { name: "Elf" })).not.toBeInTheDocument();
  const link = screen.getByRole("link", { name: "Full ancestry rules" });
  fireEvent.click(link);
  expect(open).toHaveBeenCalledExactlyOnceWith(navigation.record_key, link, navigation);
});

it("shows a mythic destiny with its authored rarity exactly once", () => {
  const { detail, navigation } = dedicationFixture();
  const { presentation } = detail;
  const field = presentation.content[0];
  const label = "Timewracked (Rare)";
  presentation.journal_link = {
    kind: "mythic_destiny",
    source: field.locator,
    ordinal: 0,
    navigation,
    label,
  };
  field.body = {
    kind: "html",
    html: '<p><span data-atlas-reference="0">Timewracked (Rare)</span></p>',
    controls: [],
    inclusions: [],
  };
  render(
    <RouterTestContext>
      <RecordDetailPane detail={detail} loading={false} onReference={vi.fn()} />
    </RouterTestContext>,
  );
  const link = screen.getByRole("link", { name: label });
  expect(link.parentElement).toHaveTextContent("Mythic destiny: Timewracked (Rare)");
  expect(link.parentElement?.nextElementSibling).toHaveTextContent(
    "Source: Player Core 2",
  );
});

it("preserves unsafe paragraphs and suppresses only the selected final marker", () => {
  const marker = '<span data-atlas-reference="1">Elf</span>';
  for (const html of [
    '<p><em id="section">' + marker + "</em></p>",
    "<p><em>" + marker + " lore</em></p>",
    "<p><em>" + marker + marker + "</em></p>",
    '<p><em><span data-atlas-reference="1" data-atlas-interaction="1">Elf</span></em></p>',
    "<p><em>" + marker + "</em></p><p>Special</p>",
  ])
    expect(prepareReadingHtml(html, 1)).toBe(html);
  const first = "<p>" + marker + "</p>";
  const last = "<p><em>" + marker + "</em></p>";
  expect(prepareReadingHtml(first + last, 1)).toBe(first);
  expect(prepareReadingHtml(first + last, 2)).toBe(first + last);
});

it("keeps class rules in the header, with a fallback only for body-only reading", () => {
  const { presentation } = detailFixture("classes:fighter", "Fighter");
  presentation.identity.publication = "Player Core";
  presentation.content = [];
  const navigation = {
    record_key: "journals:classes",
    embedded_path: [{ collection: "/pages", identity: { Stable: "fighter" } }],
    field: null,
    passage: null,
    source_fingerprint: null,
  };
  const rank = knownFact("Trained");
  presentation.body = {
    kind: "class",
    value: {
      journal: { navigation, choices: [] },
      advancement: {
        features_state: "value",
        levels: [],
        unavailable_schedules: [],
        unplaced_features: [],
      },
      additional_skills: numberFact(3),
      hit_points: numberFact(10),
      standard_hit_points: true,
      key_attributes: knownFact([]),
      trained_skills: knownFact([]),
      advanced_weapons: rank,
      fortitude: rank,
      heavy_armor: rank,
      light_armor: rank,
      martial_weapons: rank,
      medium_armor: rank,
      other_weapon_rank: rank,
      other_weapons: unavailableFact(),
      perception: rank,
      reflex: rank,
      simple_weapons: rank,
      spellcasting: rank,
      unarmed: rank,
      unarmored: rank,
      weapon_exceptions: [],
      will: rank,
    },
  };
  const open = vi.fn();
  const reader = (hideIdentity: boolean, identityInHost = false) => (
    <RouterTestContext>
      <RecordPresentation
        presentation={presentation}
        relationships={[]}
        onReference={open}
        hideIdentity={hideIdentity}
        identityInHost={identityInHost}
      />
    </RouterTestContext>
  );
  const view = render(reader(false));
  const rules = { name: "Full class rules" };
  const link = screen.getByRole("link", rules);
  expect(link.parentElement?.nextElementSibling).toHaveTextContent(
    "Source: Player Core",
  );
  fireEvent.click(link);
  expect(open).toHaveBeenCalledExactlyOnceWith(navigation.record_key, link, navigation);
  view.rerender(reader(true));
  expect(screen.getByRole("link", rules)).toHaveAttribute(
    "href",
    link.getAttribute("href"),
  );
  view.rerender(reader(true, true));
  expect(screen.queryByRole("link", rules)).not.toBeInTheDocument();
});
