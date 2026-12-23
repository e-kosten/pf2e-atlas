import { createMemoryHistory } from "@tanstack/react-router";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { ConfigProvider } from "antd";
import { expect, it, vi } from "vitest";
import { createAtlasRouter } from "../../app/router";
import type { ClassCastingView } from "../../generated/atlas";
import { RouterTestContext } from "../../test/router";
import { ProgressionCasting } from "./ProgressionCasting";
import { withOutcomes } from "./progressionSections";
import { ClassAdvancement } from "./ReferenceProfiles";
import { rootNavigation } from "./useReferenceReading";

const casting: ClassCastingView = {
  feature: {
    record_key: "classfeatures:spellcasting",
    title: "Animist & Apparition Spellcasting",
  },
  source: {
    ...rootNavigation("journals:classes"),
    field: "/text/content",
    passage: { kind: "identity" },
  },
  notes: [
    {
      text: "* The rank 10 apparition slot can cast a heightened apparition spell or avatar.",
      rule: { record_key: "classfeatures:incarnation", title: "Supreme Incarnation" },
    },
  ],
  tables: ["Prepared animist spells", "Spontaneous apparition spells"].map(
    (label, index) => ({
      label,
      columns: ["Level", "Cantrips", "Rank 10"],
      rows: [
        {
          cells: [
            { text: "19" },
            { text: index ? "4" : "2" },
            {
              text: index ? "1*" : "—",
              accessible_label: ["Level 19", label, "Rank 10", index ? "1*" : "0"].join(
                ", ",
              ),
            },
          ],
        },
      ],
    }),
  ),
};

it("shows schedule-only outcomes once in the inspector, with no drawable rows", () => {
  expect(withOutcomes([], [{}])).toEqual([]);
  const groups = withOutcomes([], [{ casting }, {}, { casting }]);
  expect(groups).toHaveLength(1);
  expect(groups[0]).toMatchObject({ title: "Spellcasting", rows: [], casting });
  expect(groups[0].grants).toBeUndefined();
});

it("uses the class visit disclosure, named tracks and rule landings in both schedule contexts", () => {
  const router = createAtlasRouter(createMemoryHistory({ initialEntries: ["/"] }));
  const client = new QueryClient();
  const read = vi.fn();
  const expanded = new Set<string>();
  const schedules = {
    isOpen: (id: string) => expanded.has(id),
    setOpen: (id: string, open: boolean) =>
      open ? expanded.add(id) : expanded.delete(id),
  };
  function visit(inClass: boolean) {
    const content = (
      <ProgressionCasting schedule={casting} schedules={schedules} onReference={read} />
    );
    return (
      <QueryClientProvider client={client}>
        <RouterTestContext router={router}>
          {inClass ? (
            <ClassAdvancement
              value={{
                advancement: {
                  casting,
                  levels: [
                    {
                      level: 1,
                      features: [],
                      choices: [{ kind: "class_feat", search: null }],
                    },
                  ],
                  features_state: "value",
                  unavailable_schedules: [],
                  unplaced_features: [],
                },
                journal: null,
                feat_search: null,
              }}
              casting={content}
              onReference={read}
            />
          ) : (
            content
          )}
        </RouterTestContext>
      </QueryClientProvider>
    );
  }
  const view = render(visit(true), {
    wrapper: ({ children }) => (
      <ConfigProvider theme={{ token: { motion: false } }}>{children}</ConfigProvider>
    ),
  });
  expect(screen.getByRole("heading", { name: "Advancement by level" })).toBeVisible();
  expect(screen.getByRole("table", { name: "Advancement by level" })).toBeVisible();
  expect(
    screen.queryByRole("table", { name: casting.tables[0].label }),
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole("link", { name: casting.feature.title }),
  ).not.toBeInTheDocument();
  expect(screen.queryByRole("link", { name: "Divine spells" })).not.toBeInTheDocument();
  expect(screen.queryByRole("link", { name: "Class table" })).not.toBeInTheDocument();
  const summary = "Daily cantrips and spell slots";
  const toggle = () => screen.getByRole("button", { name: summary });
  expect(toggle()).toHaveAttribute("aria-expanded", "false");
  fireEvent.click(toggle());
  view.rerender(visit(true));
  expect(toggle()).toHaveAttribute("aria-expanded", "true");
  const source = screen.getByRole("link", { name: "Class table" });
  fireEvent.click(source);
  expect(read).toHaveBeenCalledWith(
    casting.source.record_key,
    source,
    expect.objectContaining({ field: null, passage: null }),
    casting.source,
  );
  for (const track of casting.tables) {
    const table = within(screen.getByRole("table", { name: track.label }));
    expect(table.getByRole("rowheader", { name: "19" })).toBeVisible();
    expect(table.getByRole("columnheader", { name: "Rank 10" })).toBeVisible();
    expect(
      table.getByRole("cell", { name: track.rows[0].cells[2].accessible_label }),
    ).toHaveTextContent(track.rows[0].cells[2].text);
  }
  const rule = screen.getByRole("link", { name: "Supreme Incarnation" });
  const lastTable = screen.getByRole("table", { name: casting.tables[1].label });
  expect(lastTable.compareDocumentPosition(rule)).toBe(
    Node.DOCUMENT_POSITION_FOLLOWING,
  );
  fireEvent.click(rule);
  expect(read).toHaveBeenLastCalledWith(
    casting.notes[0].rule.record_key,
    rule,
    rootNavigation(casting.notes[0].rule.record_key),
    undefined,
  );
  view.rerender(visit(false));
  expect(screen.getAllByRole("table")).toHaveLength(2);
  fireEvent.click(toggle());
  view.rerender(visit(false));
  expect(toggle()).toHaveAttribute("aria-expanded", "false");
  expect(screen.queryByRole("table")).not.toBeInTheDocument();
});
