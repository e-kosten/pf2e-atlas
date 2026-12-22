import {
  selectionInstructions,
  sharedSelectionLevel,
  selectionDetails,
} from "./progressionAccessPresentation";
import {
  accessGroups,
  expandedProviderGroups,
  groupLabel,
  type AccessItem,
} from "./progressionAccessGroups";
import type { ProgressionAccessOccurrenceView as Occurrence } from "../../generated/atlas";
import { render, screen, fireEvent } from "@testing-library/react";
import { useState } from "react";
import { ProgressionAccessRows } from "./ProgressionAccessRows";

function item(
  id: string,
  mechanism: Occurrence["mechanism"],
  route_level?: Occurrence["route_level"],
) {
  const route: Occurrence = {
    id,
    label: "Class feat",
    provider: id,
    target: "feat",
    kind: "offer",
    printed_level: 2,
    mechanism,
    route_level,
  };
  return { route };
}
it("opens a provider arriving on a later page and preserves a deliberate fold", () => {
  const first = { origin: "late", overrides: {} };
  const neighbor = {
    subject: { kind: "record", record_key: "late" },
    label: "Late",
  } as const;
  const link = {
    neighbor,
    ...item("late", { kind: "class_feat" }, { kind: "printed" }),
  };
  expect(expandedProviderGroups([], first)).toEqual([]);
  const [key] = expandedProviderGroups([link], first);
  expect(key).toBeTruthy();
  expect(
    expandedProviderGroups([link], {
      ...first,
      overrides: { [key]: false, other: true },
    }),
  ).toEqual(["other"]);
});
it("shares the level only when all selectable offers agree on provider, timing and printed level", () => {
  const route = item(
    "same",
    { kind: "selectable", selection: { kind: "own_class_feat", level: 1 } },
    { kind: "offered", level: 1 },
  ).route;
  const first = { ...route, printed_level: 1 };
  const next = { ...first, target: "another" };
  expect(sharedSelectionLevel([first, next])).toBe(1);
  expect(sharedSelectionLevel([first, route])).toBeUndefined();
  expect(sharedSelectionLevel([first, undefined])).toBeUndefined();
  expect(sharedSelectionLevel([first, { ...next, provider: "other" }])).toBeUndefined();
  expect(
    sharedSelectionLevel([
      first,
      { ...next, route_level: { kind: "offered", level: 4 } },
    ]),
  ).toBeUndefined();
});

it("keeps level roles and exact dedication keys separate even with identical captions", () => {
  const native = Array.from({ length: 7 }, (_, i) =>
    item(String(i), { kind: "class_feat" }, { kind: "printed" }),
  );
  const archetypes = [4, 6, 6, 6, 6].map((level, i) =>
    item(
      "archetype" + i,
      { kind: "archetype_feat", skill_feat: false },
      { kind: "offered", level },
    ),
  );
  const multi = Array.from({ length: 14 }, (_, i) =>
    item("multi" + i, {
      kind: "multiclass_feat",
      selector: {
        dedication: "dedication" + (i % 7),
        selector_level: i < 7 ? 4 : 6,
        excluded_traits: i % 7 === 1 ? ["wandering"] : [],
        restrictions:
          i % 7 === 1
            ? ["Excludes feats with the wandering trait"]
            : i % 7 === 2
              ? ["Choose a muse through Bard Dedication to access its feats."]
              : [],
        repeatable: i >= 7,
        occurrence_id: String(i),
      } as Extract<Occurrence["mechanism"], { kind: "multiclass_feat" }>["selector"],
    }),
  );
  const fixed = item("fixed", { kind: "fixed_grant" }, { kind: "granted", level: 4 });
  const rows = [...native, ...archetypes, fixed, ...multi];
  const groups = accessGroups(rows, (x) => x);
  expect(groups.map((g) => g.items.length)).toEqual([7, 1, 4, 1, 14]);
  expect(groupLabel(groups[1], false)).toBe("Archetypes (1) · Offered at level 4");
  expect(groups[0].mixedKinds).toBe(false);
  expect(groups.flatMap((g) => g.items)).toEqual(rows);
  expect(groups[4].dedications?.get("dedication1")).toEqual([multi[1], multi[8]]);
  const reversed = accessGroups([...multi].reverse(), (x) => x);
  expect(reversed[0].dedications?.get("dedication1")).toEqual([multi[1], multi[8]]);
  expect([...groups[4].restrictions!]).toEqual([
    "Excludes feats with the wandering trait",
    "Choose a muse through Bard Dedication to access its feats.",
  ]);
  expect(groupLabel(groups[4], false)).toBe(
    "Multiclass · 14 options from 7 dedications",
  );
  expect(accessGroups(rows.slice(0, 8), (x) => x)).toHaveLength(0);
});

const people = Array.from(
  { length: 21 },
  (_, i) =>
    ({
      id: String(i),
      identity: {
        category: "character_background",
        kind: "Background",
        source: "Core",
      },
      route: {
        kind: "effect",
        outcome: { effect: { kind: "proficiency" } },
        label: "Grants",
        id: String(i),
      } as AccessItem["route"],
    }) satisfies AccessItem & { id: string },
);
function Training({ count, partial }: { count: number; partial: boolean }) {
  const [expanded, set] = useState<string[]>([]);
  return (
    <ProgressionAccessRows
      items={people.slice(0, count)}
      className="list"
      rowKey={(item) => item.id}
      describe={(item) => item}
      state={{
        scope: "training",
        expanded,
        setExpanded: (key, open) => set(open ? [key] : []),
        partial,
      }}
      renderRow={({ id }, onFocus) => (
        <li key={id} onFocusCapture={onFocus}>
          <button>Item {id}</button>
        </li>
      )}
    />
  );
}
it("keeps the focused occurrence mounted when the next page crosses the threshold", () => {
  const { rerender } = render(<Training count={8} partial />);
  const button = screen.getByRole("button", { name: "Item 2" });
  fireEvent.focus(button);
  rerender(<Training count={10} partial />);
  expect(screen.getByRole("button", { name: "Item 2" })).toBe(button);
  const group = screen.getByRole("button", { name: "Backgrounds" });
  expect(group).toHaveAttribute("aria-expanded", "true");
  fireEvent.click(group);
  expect(screen.queryByText("Item 2")).toBeNull();
  rerender(<Training count={21} partial={false} />);
  fireEvent.click(screen.getByRole("button", { name: "Backgrounds · 21" }));
  expect(screen.getByText("Item 20")).toBeVisible();
});

it("keeps service notes from each pick of the same provider with its source", () => {
  const rows = people.map((row, index) => {
    const route = row.route!;
    const restricted = { ...route, id: "other", notes: ["The GM chooses the skill."] };
    return {
      ...row,
      label: "Source " + index,
      routes: index === 0 ? [route, restricted] : index === 1 ? [restricted] : [route],
    };
  });
  const [group] = accessGroups(rows, (row) => row);
  expect(group.ruleNotes).toEqual([
    { label: "Source 0", notes: ["The GM chooses the skill."] },
    { label: "Source 1", notes: ["The GM chooses the skill."] },
  ]);
});

it("keeps daily picks, individual exceptions and reverse instructions distinct", () => {
  function pick(n: number, ...notes: string[]) {
    const { route } = item("same-provider", {
      kind: "selectable",
      selection: {
        kind: "daily_fighter_feat",
        pick: n,
        maximum_level: n === 1 ? 8 : 14,
        may_use_first_pick: n === 2,
        expires_at_next_daily_preparations: true,
      },
    });
    return { ...route, notes };
  }
  const first = pick(1, "First pick");
  const second = pick(2, "Second pick", "One exception");
  const shared = selectionInstructions([first, second, pick(2, "Second pick")]);
  expect(shared).toEqual(["First pick", "Second pick"]);
  expect(selectionDetails(first, shared)).toEqual({ pick: "Choice 1", notes: [] });
  expect(selectionDetails(second, shared)).toEqual({
    pick: "Choice 2",
    notes: ["One exception"],
  });
  expect(selectionDetails(first)).toBeUndefined();
});
