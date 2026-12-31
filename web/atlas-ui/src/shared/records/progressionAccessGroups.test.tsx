import { orderProviderRows, type InspectedChoice } from "./progressionGraphInspection";
import {
  selectionInstructions,
  providerComparison,
  memberRouteFacts,
  levelGroupFacts,
  ancestryPoolNotes,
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
import { render, screen, fireEvent, act } from "@testing-library/react";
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
  act(() => button.focus());
  rerender(<Training count={10} partial />);
  expect(screen.getByRole("button", { name: "Item 2" })).toBe(button);
  expect(button).toHaveFocus();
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
  expect(selectionDetails(first, shared)).toEqual({
    slot: "First daily feat",
    notes: [],
  });
  expect(selectionDetails(second, shared)).toEqual({
    slot: "Second daily feat",
    notes: ["One exception"],
  });
  expect(selectionDetails(first)).toBeUndefined();
});

it("orders the reverse record display before grouping, retaining conditional and separate ancestry paths", () => {
  function provider(route: Occurrence, level?: number): InspectedChoice {
    return {
      choice: {
        kind: "access",
        id: route.id,
        route,
        source: route.provider,
        target: "feat",
        label: route.provider,
        item: { kind: "record", label: route.provider, level },
      },
    };
  }
  const adopt = provider(
    item("conditional", {
      kind: "selectable",
      selection: { kind: "adopted_ancestry_feat", requires_gm_ruling: true },
    }).route,
    1,
  );
  const paragon = provider(
    item(
      "paragon",
      { kind: "selectable", selection: { kind: "applicable_ancestry_feat", level: 1 } },
      { kind: "offered", level: 3 },
    ).route,
    3,
  );
  const ancestry = provider(
    item("ancestry", { kind: "ancestry_feat", trait_key: "elf" }, { kind: "printed" })
      .route,
  );
  const native = Array.from({ length: 6 }, (_, i) =>
    provider(item("class" + i, { kind: "class_feat" }, { kind: "printed" }).route),
  );
  const mixed = [paragon, ancestry, ...native.slice(3), adopt, ...native.slice(0, 3)];
  const ordered = orderProviderRows(mixed);
  expect(ordered).toEqual([adopt, ...native, paragon, ancestry]);
  const grouped = accessGroups(ordered, (row) => ({
    route:
      "choice" in row && row.choice.kind === "access" ? row.choice.route : undefined,
  }));
  expect(grouped.flatMap((g) => g.items)).toEqual([
    adopt,
    paragon,
    ancestry,
    ...native,
  ]);
  expect(mixed[0]).toBe(paragon);
  if (adopt.choice.kind !== "access") throw new Error();
  expect(providerComparison([adopt.choice.route])?.timing).toBeUndefined();
  expect(
    orderProviderRows([
      paragon,
      {
        ...adopt,
        choice: { ...adopt.choice, item: { kind: "record", label: "unspecified" } },
      },
    ])[0],
  ).toBe(paragon);
});
it("keeps every pick qualification and only combines timing for the same proven pair", () => {
  const pick = (n: number) => ({
    ...item(
      "provider",
      {
        kind: "selectable",
        selection: {
          kind: "daily_fighter_feat",
          pick: n,
          maximum_level: n === 1 ? 8 : 14,
          may_use_first_pick: n === 2,
          expires_at_next_daily_preparations: true,
        },
      },
      { kind: "offered", level: 15 },
    ).route,
    id: "pick" + n,
    notes: ["Limitation " + n],
  });
  const one = pick(1),
    two = pick(2);
  expect(providerComparison([one, two], 2)).toMatchObject({
    role: "Two daily choices",
    timing: "Offered at level 15",
    notes: ["Limitation 1", "Limitation 2"],
  });
  expect(providerComparison([one, { ...two, provider: "another" }])).toBeUndefined();
  expect(providerComparison([one, { ...two, route_level: undefined }])).toBeUndefined();
  expect(providerComparison([one], 4)?.notes).toContain("Printed level 2");
});

it("pairs a member's offered level and each condition on the reverse collection link", () => {
  expect(
    memberRouteFacts(
      item("fighter", { kind: "class_feat" }, { kind: "printed" }).route,
    ),
  ).toEqual(["Offered at level 2"]);
  for (const [level, note] of [
    [4, "Leroung"],
    [8, "Charthagnion"],
  ] as const) {
    const { route } = item(
      "scion",
      { kind: "archetype_feat", skill_feat: false },
      { kind: "offered", level },
    );
    expect(memberRouteFacts({ ...route, printed_level: 6, notes: [note] })).toEqual([
      "Offered at level " + level,
      "Printed level 6",
      note,
    ]);
  }
});

it("keeps exceptions when the ninth provider moves timing to a heading", () => {
  const rows = Array.from({ length: 9 }, (_, i) =>
    item(
      String(i),
      { kind: "archetype_feat", skill_feat: i === 0 },
      { kind: "offered", level: 4 },
    ),
  );
  const first = rows[0].route;
  first.label = "Archetype skill feat";
  first.notes = ["Only in this region"];
  const flat = providerComparison([first], 1);
  expect(accessGroups(rows.slice(0, 8), (row) => row)).toEqual([]);
  expect(flat?.timing).toBe("Offered at level 4");
  const [group] = accessGroups(rows, (row) => row);
  expect(groupLabel(group, false)).toBe("Archetypes (9) · Offered at level 4");
  expect(levelGroupFacts(first, flat)).toEqual([
    "Archetype skill feat",
    "Printed level 2",
    "Only in this region",
  ]);
});

it("only elides the typed pool in the matching native row and preserves authored notes", () => {
  const { route } = item(
    "A",
    { kind: "ancestry_feat", trait_key: "a", pool: "A" },
    { kind: "printed" },
  );
  route.notes = ["A ancestry feat pool"];
  expect(providerComparison([route], 2, "A")?.notes).toEqual(route.notes);
  expect(ancestryPoolNotes(route)).toEqual(["A ancestry feat pool"]);
  route.notes = ["Additional restriction"];
  expect(providerComparison([route], 2, "B")?.notes).toEqual([
    "Additional restriction",
    "A ancestry feat pool",
  ]);
});
