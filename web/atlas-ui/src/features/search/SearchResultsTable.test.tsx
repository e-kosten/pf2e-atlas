import { fireEvent, render, screen, within } from "@testing-library/react";
import type { SearchResultRow, SearchTableRow } from "../../generated/atlas";
import { summaryFixture } from "../../test/fixtures";
import { RouterTestContext } from "../../test/router";
import { SearchResultsTable } from "./SearchResultsTable";

function sourceRow(key: string, title: string): SearchResultRow {
  return {
    record: summaryFixture(key, title),
    matches: [],
    relationship_evidence: [],
  };
}

function renderTable(summaries: SearchResultRow[], projections: SearchTableRow[]) {
  const onPreview = vi.fn();
  render(
    <RouterTestContext>
      <div className="reference-results">
        <SearchResultsTable
          rows={summaries}
          factsByKey={new Map(projections.map((row) => [row.record_key, row]))}
          selectedRecordKey={summaries[0].record.record_key}
          rowAction={<button>Clear selection</button>}
          onPreview={onPreview}
        />
      </div>
    </RouterTestContext>,
  );
  return onPreview;
}

it("keeps accepted spell order, renders Cast and Traits, and previews through native links", () => {
  const first = sourceRow("spell:fireball", "Fireball");
  first.record.traits = [{ kind: "trait", value: "fire", label: "Fire" }];
  const second = sourceRow("spell:ward", "Ward");
  second.record.kind_label = "Ritual";
  const onPreview = renderTable(
    [first, second],
    [
      {
        record_key: second.record.record_key,
        facts: {
          kind: "spells",
          cast: { label: "1 hour", glyph: null },
          traditions: [],
        },
      },
      {
        record_key: first.record.record_key,
        facts: {
          kind: "spells",
          rank: 3,
          cast: { label: "2 actions", glyph: "two_actions" },
          traditions: [{ label: "Arcane", value: "arcane" }],
          range: "500 feet",
        },
        excerpt: { text: "A burst of fire", truncated: true },
      },
    ],
  );
  expect(screen.getByRole("columnheader", { name: "Traits" })).toBeVisible();
  const [, firstRow, secondRow] = screen.getAllByRole("row");
  const fireball = within(firstRow).getByRole("rowheader");
  const ward = within(secondRow).getByRole("rowheader");
  expect(
    within(fireball).getByRole("button", { name: "Clear selection" }),
  ).toBeVisible();
  expect(within(ward).queryByRole("button")).not.toBeInTheDocument();
  expect(within(firstRow).getByText("2 actions")).toBeInTheDocument();
  expect(within(secondRow).getByText("1 hour")).toBeVisible();
  expect(within(firstRow).getByText("Fire")).toBeVisible();
  expect(within(firstRow).getByText("A burst of fire…")).toBeVisible();

  const link = within(fireball).getByRole("link", { name: "Fireball" });
  const next = within(ward).getByRole("link", { name: "Ward" });
  expect(link).toHaveAttribute("href", "/records/spell:fireball");
  expect(link).toHaveAttribute("aria-current", "true");
  expect(fireEvent.click(link, { metaKey: true })).toBe(true);
  expect(onPreview).not.toHaveBeenCalled();
  link.focus();
  fireEvent.keyDown(link, { key: "ArrowDown" });
  expect(next).toHaveFocus();
  fireEvent.keyDown(next, { key: "Enter" });
  expect(onPreview).toHaveBeenCalledWith(second, next);
});

it("shows Equipment Category before Level and keeps Group, light Bulk, and missing facts distinct", () => {
  const weapon = sourceRow("equipment:sword", "Sword");
  weapon.record.kind_label = "Weapon";
  weapon.record.level = 0;
  const shield = sourceRow("equipment:shield", "Shield");
  renderTable(
    [weapon, shield],
    [
      {
        record_key: weapon.record.record_key,
        facts: {
          kind: "equipment",
          category: { value: "martial", label: "Martial" },
          group: { value: "sword", label: "Sword" },
          unit_price: "0 gp",
          bulk: 0.1,
        },
      },
      { record_key: shield.record.record_key, facts: { kind: "equipment", bulk: 0 } },
    ],
  );
  expect(
    screen.getAllByRole("columnheader").map((header) => header.textContent),
  ).toEqual([
    "Name",
    "Kind",
    "Category",
    "Level",
    "Unit Price",
    "Bulk",
    "Traits",
    "Excerpt",
  ]);
  const [, swordRow, shieldRow] = screen.getAllByRole("row");
  const cells = within(swordRow).getAllByRole("cell");
  expect(cells[1]).toHaveTextContent("Martial");
  expect(within(cells[1]).getByText("Group: Sword")).toBeVisible();
  expect(cells[2]).toHaveTextContent(/^0$/);
  expect(cells[4]).toHaveTextContent(/^L$/);
  expect(within(shieldRow).getAllByRole("cell")[1]).toHaveTextContent("Not listed");
  expect(within(shieldRow).getAllByRole("cell")[4]).toHaveTextContent(/^0$/);
  expect(within(shieldRow).getAllByRole("cell")[6]).toBeEmptyDOMElement();
});

it("omits Background Traits with distinct boost slots and named skill choices", () => {
  const background = sourceRow("backgrounds:scholar", "Scholar");
  renderTable(
    [background],
    [
      {
        record_key: background.record.record_key,
        facts: {
          kind: "backgrounds",
          boosts: [
            {
              attributes: [
                { label: "Intelligence", value: "int" },
                { label: "Wisdom", value: "wis" },
              ],
              free: false,
            },
            { attributes: [], free: true },
          ],
          skill_groups: [
            {
              picks: 0,
              open: false,
              optional: false,
              distinct: false,
              gm: false,
              restrictions: [],
              options: [{ skill: "Society", lore: [] }],
              summary: "Society",
            },
            {
              picks: 1,
              open: false,
              optional: false,
              distinct: false,
              gm: false,
              restrictions: [],
              options: [
                { skill: "Nature", lore: [] },
                {
                  skill: "Occultism",
                  lore: [],
                  eligibility: "you’re untrained in Occultism",
                },
              ],
              summary: "Choose Nature or Occultism if you’re untrained in Occultism",
            },
            {
              picks: 1,
              open: true,
              optional: false,
              distinct: false,
              gm: false,
              restrictions: [
                "Choose one skill related to the prophecy you and the GM decide on.",
              ],
              options: [
                { skill: "Arcana", lore: [] },
                { skill: "Thievery", lore: [] },
              ],
              summary:
                "Choose one skill related to the prophecy you and the GM decide on.",
            },
          ],
          lore: ["Academia Lore"],
        },
        excerpt: { text: "You spent years studying.", truncated: false },
      },
    ],
  );
  expect(screen.queryByRole("columnheader", { name: "Traits" })).toBeNull();
  expect(screen.getByText("Intelligence or Wisdom, Free")).toBeVisible();
  expect(screen.getByText("Society")).toBeVisible();
  expect(
    screen.getByText("Choose Nature or Occultism if you’re untrained in Occultism"),
  ).toBeVisible();
  expect(
    screen.getByText(
      "Choose one skill related to the prophecy you and the GM decide on.",
    ),
  ).toBeVisible();
  expect(screen.queryByText(/Thievery/)).toBeNull();
  expect(screen.getByText("Academia Lore")).toBeVisible();
  expect(screen.getByText("You spent years studying.")).toBeVisible();
});

const fact = <T,>(value: T) => ({ state: "value" as const, value });
const number = (value: number) => ({ ...fact(value), adjustment: null });
const meaning = (value: string, label: string) => ({ value, label });

it("compares creature defenses and movement without an Excerpt column", () => {
  const row = sourceRow("actor:pool", "Still Pool Hunter");
  row.record.publication = "Monster Core";
  row.record.creature_display = {
    scenario_context: "Party levels 3–4",
    qualifiers: ["Cavern"],
    uses: [],
  };
  renderTable(
    [row],
    [
      {
        record_key: row.record.record_key,
        facts: {
          kind: "creatures",
          size: fact(meaning("sm", "Small")),
          armor_class: number(15),
          hit_points: number(12),
          saves: { fortitude: number(0), reflex: number(4), will: number(-1) },
          land_speed: number(0),
          movement: fact([{ movement_type: fact("swim"), feet: number(25) }]),
        },
      },
    ],
  );
  expect(
    screen.getAllByRole("columnheader").map((header) => header.textContent),
  ).toEqual(["Name", "Level", "Size", "AC", "HP", "Saves", "Speed", "Traits"]);
  expect(screen.getAllByRole("cell")).toHaveLength(7);
  const name = screen.getByRole("rowheader");
  expect(within(name).getByText("Monster Core")).toBeVisible();
  expect(within(name).getByText("Party levels 3–4 · Cavern")).toBeVisible();
  const saves = screen.getByRole("cell", { name: "Fort +0 Ref +4 Will -1" });
  for (const label of ["Fort +0", "Ref +4", "Will -1"]) {
    expect(within(saves).getByText(label)).toBeVisible();
  }
  expect(screen.getByRole("cell", { name: "0 ft., swim 25 ft." })).toBeVisible();
});

it("keeps feat action glyphs, prerequisites and the Excerpt aligned", () => {
  const row = sourceRow("feat:clinic", "Field Clinic");
  row.record.kind_label = "Skill Feat";
  renderTable(
    [row],
    [
      {
        record_key: row.record.record_key,
        facts: {
          kind: "feats",
          action_cost: fact({ glyph: "reaction", label: "reaction" }),
          prerequisites: {
            kind: "text",
            text: "Medicine or Nature\nA healer’s kit",
            truncated: true,
          },
        },
        excerpt: { text: "Treat injuries quickly.", truncated: false },
      },
    ],
  );
  expect(
    screen.getAllByRole("columnheader").map((header) => header.textContent),
  ).toEqual(["Name", "Level", "Kind", "Actions", "Prerequisites", "Traits", "Excerpt"]);
  const cells = screen.getAllByRole("cell");
  expect(cells).toHaveLength(6);
  expect(within(cells[2]).getByText("reaction")).toBeInTheDocument();
  expect(
    cells[2].querySelector('[data-atlas-action-glyph="reaction"]'),
  ).toBeInTheDocument();
  expect(cells[3]).toHaveTextContent("Medicine or Nature A healer’s kit…");
  expect(cells[5]).toHaveTextContent("Treat injuries quickly.");
});

it("shows the hazard baseline when Stealth is zero and defers incomplete Disable text", () => {
  const row = sourceRow("actor:rune", "Rune Trap");
  row.record.traits = [{ kind: "trait", value: "magical", label: "Magical" }];
  renderTable(
    [row],
    [
      {
        record_key: row.record.record_key,
        facts: {
          kind: "hazards",
          complex: fact(false),
          stealth: number(0),
          detection_dc: number(10),
          disable: { kind: "see_record" },
        },
      },
    ],
  );
  expect(
    screen.getAllByRole("columnheader").map((header) => header.textContent),
  ).toEqual([
    "Name",
    "Level",
    "Complexity",
    "Detection",
    "Traits",
    "Disable",
    "Excerpt",
  ]);
  const cells = screen.getAllByRole("cell");
  expect(cells).toHaveLength(6);
  expect(cells[1]).toHaveTextContent("Simple");
  expect(within(cells[2]).getByText("DC 10")).toBeVisible();
  expect(within(cells[2]).getByText("Stealth +0")).toBeVisible();
  expect(cells[3]).toHaveTextContent("Magical");
  expect(cells[4]).toHaveTextContent("See record");
});

it("keeps ancestry boost slots and flaws distinct and omits Excerpt", () => {
  const row = sourceRow("ancestry:lake", "Lake Folk");
  renderTable(
    [row],
    [
      {
        record_key: row.record.record_key,
        facts: {
          kind: "ancestries",
          hit_points: number(8),
          size: fact(meaning("med", "Medium")),
          speed: number(25),
          vision: fact(meaning("low-light-vision", "Low-Light Vision")),
          boosts: fact([
            { free_choice: true, choices: fact([meaning("str", "Strength")]) },
            {
              free_choice: false,
              choices: fact([meaning("str", "Strength"), meaning("dex", "Dexterity")]),
            },
          ]),
          flaws: fact([
            { free_choice: false, choices: fact([meaning("con", "Constitution")]) },
          ]),
        },
      },
    ],
  );
  expect(
    screen.getAllByRole("columnheader").map((header) => header.textContent),
  ).toEqual(["Name", "HP", "Size", "Speed", "Vision", "Boosts and Flaws", "Traits"]);
  expect(screen.getAllByRole("cell")).toHaveLength(6);
  expect(screen.getByText("Free, Strength or Dexterity")).toBeVisible();
  expect(screen.getByText("Flaws: Constitution")).toBeVisible();
});
