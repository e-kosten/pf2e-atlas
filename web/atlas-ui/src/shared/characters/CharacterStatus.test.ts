import { describe, expect, it } from "vitest";
import type { CharacterSheetView, SheetRowView } from "../../generated/atlas";
import { visibleCharacterStatus } from "./CharacterStatus";

describe("Character Status", () => {
  const hp: SheetRowView = {
    kind: "maximum_hit_points",
    label: "Hit point limit",
    facts: [{ label: "Ancestry", value: "8" }],
  };
  const ac: SheetRowView = {
    kind: "armor_class",
    label: "Defense target",
    facts: [{ label: "Item", value: "+2" }],
  };
  const sheet: CharacterSheetView = {
    name: "Ari",
    status: {
      max_hp: { value: 22, basis: "prepared" },
      armor_class: { value: 18, basis: "base" },
    },
    has_additional_details: true,
    sections: [
      {
        kind: "stats",
        groups: [
          { kind: "defenses", label: "Vitals", rows: [hp, ac], spell_ranks: [] },
        ],
      },
    ],
  };

  it("relocates renamed typed rows and keeps their explanation attached", () => {
    const status = visibleCharacterStatus(sheet);
    expect(status.displacedRows.size).toBe(2);
    expect(status.displacedRows.has(hp)).toBe(true);
    expect(status.displacedRows.has(ac)).toBe(true);
    expect(status.entries.map(({ row }) => row)).toEqual([hp, ac]);
  });

  it("keeps incomplete vitals available to Checks and Find", () => {
    const status = visibleCharacterStatus({ ...sheet, status: {} });
    expect(status.entries).toHaveLength(0);
    expect(status.displacedRows.size).toBe(0);
    expect(status.checksAliases.get(hp)).toContain("Hit Points");
    expect(status.checksAliases.get(ac)).toContain("Armor Class");
  });
});
