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
  const [fireball, ward] = screen.getAllByRole("rowheader");
  expect(
    within(fireball).getByRole("button", { name: "Clear selection" }),
  ).toBeVisible();
  expect(within(ward).queryByRole("button")).not.toBeInTheDocument();
  expect(screen.getByText("2 actions")).toBeInTheDocument();
  expect(screen.getByText("1 hour")).toBeVisible();
  expect(screen.getByText("Fire")).toBeVisible();
  expect(screen.getByText("A burst of fire…")).toBeVisible();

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
          trained_skills: [{ label: "Society", value: "society" }],
          skill_choices: [
            {
              skills: [
                { label: "Nature", value: "nature" },
                { label: "Occultism", value: "occultism" },
              ],
              conditional: true,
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
  expect(screen.getByText("Conditional choice: Nature or Occultism")).toBeVisible();
  expect(screen.getByText("Academia Lore")).toBeVisible();
  expect(screen.getByText("You spent years studying.")).toBeVisible();
});
