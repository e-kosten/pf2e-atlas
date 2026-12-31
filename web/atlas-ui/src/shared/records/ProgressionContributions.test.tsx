import { QuickAdd } from "./ProgressionGraphEdits";
import type { GraphLayout } from "./progressionGraphLayout";
import { deferred } from "../../test/deferred";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { loadProgression } from "./recordExploreQueries";
import { workspaceRoot } from "./ProgressionWorkspace";
import { AtlasApiError } from "../../api/atlasApi";
import ProgressionGraph from "./ProgressionGraph";
import { createMemoryHistory } from "@tanstack/react-router";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { describe, expect, it, vi } from "vitest";
import { createAtlasRouter } from "../../app/router";
import { RouterTestContext } from "../../test/router";
import type {
  ProgressionGraphLinkView,
  ProgressionRequest,
  ProgressionView,
  ProgressionSubjectView,
} from "../../generated/atlas";
import { rootNavigation } from "./useReferenceReading";
import { ProgressionOutcomes } from "./ProgressionOutcomes";
import {
  addGraphChoices,
  branchChoices,
  canvasProgression,
  choiceConnectors,
  collapseGraphBranch,
  cutGraph,
  graphContents,
  graphNodeItem,
  graphSubject,
  hideOtherBranches,
  junctionId,
  retainContributions,
  startGraphForItem,
  subjectId,
  type GraphChoice,
  type GraphContents,
  type GraphModel,
} from "./progressionGraphModel";
import {
  contributionSections,
  inspectorGroups,
  resolveChoices,
  sectionOptions,
} from "./progressionGraphInspection";
import {
  accessLabel,
  connectionRole,
  connectionTreatment,
} from "./progressionGraphPresentation";
import { quickSections } from "./progressionQuickChoices";
import { accessSection } from "./progressionSections";
import { layoutProgression } from "./progressionGraphLayout";
import { progressionConnectorsAreClear } from "./progressionGraphConnectors";
import { sizeForGraphLayout, orientGraphLayout } from "./progressionGraphOrientation";

const getProgression = vi.hoisted(() => vi.fn());
vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  getProgressionSubject: (await import("../../test/progression")).emptyPathContext,
  getProgression,
}));
vi.mock("./ProgressionGraphCanvas", () => ({
  ignorePointerFocusForTooltip: () => {},
  restoreGraphCardFocus: (button: HTMLElement) => button.focus(),
  ProgressionGraphCanvas: ({ layout }: { layout: GraphLayout }) => (
    <div data-testid="painted-graph">
      {layout.nodes.map(({ id, data }) => (
        <QuickAdd id={id} label={data.label} key={id} />
      ))}
    </div>
  ),
}));
vi.mock("./progressionGraphCards", async (original) => ({
  ...(await original<typeof import("./progressionGraphCards")>()),
  measureProgressionCards: async ({ items }: GraphContents) =>
    new Map([...items.keys()].map((id) => [id, { width: 185, height: 76 }])),
}));

function subject(label: string): ProgressionSubjectView {
  return {
    subject: { kind: "record", record_key: label },
    label,
    navigation: rootNavigation(label),
  };
}

const provider = subject("Psi Development");
const input = subject("The Tangible Dream");
const result = subject("Imaginary Weapon");
const instruction = "Choose a second psi cantrip";
const restriction = "Exclude the cantrip you chose at dedication";
const heading = { kind: "spell_choices", label: "Spell choices" } as const;

function member(
  neighbor: ProgressionSubjectView,
  source = input,
  standard = false,
  id = neighbor.label,
  automatic = false,
): ProgressionGraphLinkView {
  const role = automatic ? "conditional" : "offer";
  return {
    neighbor,
    contribution: {
      decision_field: "/consumer",
      decision_id: "decision",
      group_id: source.label,
      provider,
      input: source,
      input_label: "Mind chosen at Psychic Dedication",
      input_condition: `These options apply if you chose ${source.label} at Psychic Dedication.`,
      instruction,
      guidance: "Use your dedication mind.",
      junction: "Second psi cantrip",
      role: automatic ? "conditional_grants" : "offers",
      picks: automatic ? undefined : 1,
      member_label: standard ? "Standard" : "Surface",
      restriction: standard ? restriction : undefined,
      rank: 1,
    },
    route: {
      id,
      kind: "effect",
      label: automatic ? "Grants" : "Offers",
      level: 6,
      evidence: provider.navigation ?? null,
      outcome: {
        selection: automatic ? "automatic" : "named",
        grant_id: "decision",
        effect: {
          kind: "receive",
          value: {
            contributor: {
              producer: source.label,
              producer_field: "/writer",
              scope: "psychic_dedication",
              selector: 1,
              option: "pool",
            },
            role,
            lane: "outcome",
            field: "/consumer",
            target: neighbor.label,
          },
        },
        timing: { earliest_level: 6, trigger: "acquisition" },
        presentation: {
          heading,
          reverse_heading: {
            kind: "conditional_choices",
            label: "Conditional choices from",
          },
          order: 0,
          group_id: source.label,
          layout: { kind: "single" },
        },
      },
    },
  };
}

const options = [
  member(subject("Figment"), input, true),
  member(subject("Shield"), input, true),
  member(result),
];
function choices(links: ProgressionGraphLinkView[], start = provider, reverse = false) {
  const contributor = !reverse && start !== provider;
  return [
    ...branchChoices(graphNodeItem(start), {
      kind: "graph",
      subject: start.subject,
      direction: reverse ? "incoming" : "outgoing",
      offset: 0,
      page: {
        dependents: [],
        links: contributor
          ? []
          : reverse
            ? links.map((link) => ({ ...link, neighbor: provider }))
            : links,
        contributions: contributor ? links : undefined,
      },
    }),
  ];
}

function draw(rows: GraphChoice[], start = provider) {
  const item = graphNodeItem(start);
  return addGraphChoices(startGraphForItem(item), item, rows)!;
}

function prune(
  graph: GraphModel,
  from: string,
  remove: GraphChoice[],
  direction: "up" | "down" = "down",
) {
  const contents = graphContents(graph);
  return collapseGraphBranch(
    graph,
    from,
    direction,
    contents,
    canvasProgression(contents),
    remove,
  )!;
}

beforeEach(() => {
  getProgression.mockReset();
});

describe("contributed choices", () => {
  it.each(["list", "graph"] as const)(
    "validates the focused contribution against this %s path even after a broad read",
    async (mode) => {
      const generation = "focused";
      const client = new QueryClient();
      const focus = {
        provider: provider.label,
        contributor: input.label,
        role: "offers",
        target: "Shield",
        decision: "/consumer",
      } as const;
      const scopes: (string | undefined)[] = [];
      getProgression.mockImplementation(
        async (request: ProgressionRequest): Promise<ProgressionView> => {
          const { visit_scope, read } = request;
          const response = {
            record: {
              navigation: rootNavigation(provider.label),
              title: provider.label,
            },
            artifact_generation: generation,
            visit_scope,
          };
          const header = {
            workspace_header: { has_progression: true },
            prerequisites: [],
          };
          if (read.kind === "graph_root")
            return { ...response, result: { kind: "graph_root", ...header } };
          if (read.kind === "overview")
            return {
              ...response,
              result: {
                kind: "overview",
                family: { kind: "other" },
                ...header,
                required_by: { entries: [] },
                ancestry_feat_pools: [],
                access_pools: [],
                available_through: {
                  access_providers: { entries: [] },
                  ancestry_routes: { entries: [] },
                },
              },
            };
          if (read.kind !== "contribution") throw new Error("Unexpected read");
          scopes.push(visit_scope);
          const links = options
            .filter((link) => link.neighbor.label !== visit_scope)
            .map((link) => ({
              ...link,
              contribution: {
                ...link.contribution!,
                decision_id: "opaque-v2",
              },
            }));
          if (!links.some((link) => link.neighbor.label === read.target))
            throw new AtlasApiError(400, "This choice is unavailable.", {
              code: "invalid_request",
              message: "Unavailable.",
            });
          return {
            ...response,
            result: {
              kind: "graph",
              direction: "outgoing",
              offset: 0,
              subject: provider.subject,
              scope: "outcomes",
              page: { links, dependents: [] },
            },
          };
        },
      );
      const open = (visit_scope?: string) =>
        client.fetchQuery(
          workspaceRoot(
            client,
            generation,
            { ...provider.subject, visit_scope },
            mode,
            focus,
          ),
        );
      const broad = await open();
      expect(broad.group?.initialContribution?.result.page.links).toHaveLength(3);
      await expect(open("Shield")).rejects.toMatchObject({
        appError: { code: "invalid_request" },
      });
      const narrowed = await open("Figment");
      expect(
        narrowed.group?.initialContribution?.result.page.links.map(
          (link) => link.neighbor.label,
        ),
      ).toEqual(["Shield", "Imaginary Weapon"]);
      expect(scopes).toEqual([undefined, "Shield", "Figment"]);
    },
  );
  it("opens a focused choice before the ordinary page and coalesces the full decision without drawing it", async () => {
    const focused = member(result);
    const decision = "opaque-v2";
    focused.contribution!.decision_id = decision;
    const full = options.map((link) => ({
      ...link,
      contribution: { ...link.contribution!, decision_id: decision },
    }));
    const pending = deferred<void>();
    const read = {
      kind: "contribution",
      contributor: input.label,
      role: "offers",
      target: result.label,
      decision: "/consumer",
    } as const;
    getProgression.mockImplementation(async (request: ProgressionRequest) => {
      const answer = (data: ProgressionView["result"]): ProgressionView => ({
        artifact_generation: request.artifact_generation,
        record: {
          navigation: rootNavigation(request.record_key),
          title: request.record_key,
        },
        result: data,
      });
      switch (request.read.kind) {
        case "contribution":
          return answer({
            kind: "graph",
            direction: "outgoing",
            offset: 0,
            subject: provider.subject,
            scope: "outcomes",
            page: { links: [focused], dependents: [] },
          });
        case "graph_root":
          return answer({
            kind: "graph_root",
            workspace_header: { has_progression: true },
            prerequisites: [],
          });
        case "required_by":
          return answer({ kind: "required_by", page: { entries: [] } });
        case "graph": {
          const outgoing = request.read.direction === "outgoing";
          if (outgoing) await pending.promise;
          return answer({
            ...request.read,
            subject: provider.subject,
            page: { links: outgoing ? full : [], dependents: [] },
          });
        }
        default:
          throw new Error("Unexpected branch");
      }
    });
    const generation = "generation";
    const signal = new AbortController().signal;
    const view = await loadProgression(provider.label, generation, read, signal);
    await expect(
      loadProgression(
        provider.label,
        generation,
        { ...read, contributor: "Other" },
        signal,
      ),
    ).rejects.toThrow("Invalid progression response");
    await expect(
      loadProgression(
        provider.label,
        generation,
        { ...read, role: "conditional_grants" },
        signal,
      ),
    ).rejects.toThrow("Invalid progression response");
    expect(getProgression.mock.calls[0][0].read).toEqual(read);
    expect(getProgression.mock.calls[0][0]).not.toHaveProperty(
      "include_prerequisite_branches",
    );
    const router = createAtlasRouter(createMemoryHistory({ initialEntries: ["/"] }));
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const mounted = render(
      <QueryClientProvider client={client}>
        <RouterTestContext router={router}>
          <ProgressionGraph
            detail={{
              selected: rootNavigation(provider.label),
              artifact_generation: generation,
              record: { record_key: provider.label, title: provider.label, level: 6 },
              progression: true,
            }}
            initialPage={view.result.page}
            listTarget={{
              section: "outcomes/spell_choices",
              explicit: true,
              focus: { decision, group: input.label, member: result.label },
            }}
            visit="focused-choice"
            surface={{ current: null }}
            getScroller={() => null}
            onList={vi.fn()}
            onFollow={vi.fn()}
          />
        </RouterTestContext>
      </QueryClientProvider>,
    );
    try {
      const scope = "Psi Development with The Tangible Dream";
      const add = (count: number) => "Add " + count + " for " + scope;
      const item = await screen.findByRole("button", { name: /^Imaginary Weapon/ });
      expect(screen.queryByRole("button", { name: add(3) })).not.toBeInTheDocument();
      await waitFor(() => expect(item).toHaveFocus());
      pending.resolve();
      await screen.findByRole("button", { name: add(3) });
      expect(screen.getAllByText(instruction)).toHaveLength(1);
      expect(screen.getAllByRole("button", { name: /^Imaginary Weapon/ })).toHaveLength(
        1,
      );
      expect(screen.getAllByText(new RegExp(restriction))).toHaveLength(1);
      expect(screen.getByRole("button", { name: /^Figment/ })).toBeEnabled();
      const group = screen.getByRole("region", { name: scope });
      expect(within(group).getByText("3 available")).toBeInTheDocument();
      expect(
        within(group).getByRole("link", { name: "Read The Tangible Dream" }),
      ).toBeInTheDocument();
      fireEvent.click(item);
      await screen.findByRole("button", { name: "Inspect connections" });
      expect(
        screen.getByRole("button", { name: "Add connections for Psi Development" }),
      ).toHaveAttribute("aria-expanded", "true");
      const partial = await screen.findByRole("region", { name: scope });
      expect(within(partial).getByText("1 of 3 on graph")).toBeInTheDocument();
      expect(
        within(partial).queryByRole("button", { name: /^Imaginary Weapon/ }),
      ).not.toBeInTheDocument();
      fireEvent.click(within(partial).getByRole("button", { name: add(2) }));
      await waitFor(() =>
        expect(screen.queryByRole("button", { name: add(2) })).not.toBeInTheDocument(),
      );
      fireEvent.click(screen.getByRole("button", { name: "Close connections" }));
      await waitFor(() =>
        expect(
          screen.queryByRole("button", { name: "Add connections for Psi Development" }),
        ).not.toBeInTheDocument(),
      );
    } finally {
      pending.resolve();
      mounted.unmount();
      client.clear();
    }
  });
  it("opens the contributing group in the provider inspector after drawing from a spell", async () => {
    getProgression.mockImplementation(async (request: ProgressionRequest) => {
      const { record_key: owner, read } = request;
      const answer = (value: ProgressionView["result"]): ProgressionView => ({
        artifact_generation: request.artifact_generation,
        record: { navigation: rootNavigation(owner), title: owner },
        result: value,
      });
      switch (read.kind) {
        case "graph_root":
          return answer({
            kind: "graph_root",
            workspace_header: { has_progression: true },
            prerequisites: [],
          });
        case "prerequisites":
          return answer({ kind: "prerequisites", prerequisites: [] });
        case "required_by":
          return answer({ kind: "required_by", page: { entries: [] } });
        case "graph": {
          const links =
            owner === result.label && read.direction === "incoming" && !read.scope
              ? [{ ...member(result), neighbor: provider }]
              : owner === provider.label && read.direction === "outgoing"
                ? options
                : [];
          return answer({
            ...read,
            subject: subject(owner).subject,
            page: { links, dependents: [] },
          });
        }
        default:
          throw new Error("Unexpected branch");
      }
    });
    const router = createAtlasRouter(createMemoryHistory({ initialEntries: ["/"] }));
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const mounted = render(
      <QueryClientProvider client={client}>
        <RouterTestContext router={router}>
          <ProgressionGraph
            detail={{
              selected: rootNavigation(result.label),
              artifact_generation: "generation",
              record: { record_key: result.label, title: result.label, level: null },
              progression: true,
            }}
            visit="reverse"
            surface={{ current: null }}
            getScroller={() => null}
            onList={vi.fn()}
            onFollow={vi.fn()}
          />
        </RouterTestContext>
      </QueryClientProvider>,
    );
    try {
      fireEvent.click(
        await screen.findByRole("button", {
          name: "Add connections for Imaginary Weapon",
        }),
      );
      const draw = await screen.findByRole("button", { name: /^Psi Development/ });
      expect(
        getProgression.mock.calls.some(
          ([request]) => request.record_key === provider.label,
        ),
      ).toBe(false);
      expect(screen.queryByText("0 of 1 on graph")).not.toBeInTheDocument();
      expect(
        screen.queryByRole("button", { name: /Add 1 for/ }),
      ).not.toBeInTheDocument();
      expect(screen.getByText("Mind chosen at Psychic Dedication")).toBeInTheDocument();
      expect(screen.queryByText("Use your dedication mind.")).not.toBeInTheDocument();
      fireEvent.click(draw);
      const details = await screen.findByRole("complementary", {
        name: "Selected graph connection",
      });
      await waitFor(() =>
        expect(within(details).getByRole("heading", { level: 4 })).toHaveFocus(),
      );
      expect(details).toHaveTextContent("Imaginary Weapon");
      expect(details).toHaveTextContent("The Tangible Dream");
      fireEvent.click(
        within(details).getByRole("button", { name: /Remove connection/ }),
      );
      const prompt = await screen.findByRole("alertdialog", {
        name: "Remove from graph",
      });
      expect(prompt).toHaveAccessibleDescription(
        "Removes Psi Development, The Tangible Dream, Second psi cantrip Keeps Imaginary Weapon",
      );
      expect(within(prompt).getByRole("button", { name: "Cancel" })).toHaveFocus();
      fireEvent.click(within(prompt).getByRole("button", { name: "Remove 3" }));
      await waitFor(() =>
        expect(
          screen.queryByRole("button", { name: "Add connections for Psi Development" }),
        ).not.toBeInTheDocument(),
      );
      fireEvent.click(
        await screen.findByRole("button", {
          name: "Add connections for Imaginary Weapon",
        }),
      );
      expect(
        await screen.findByRole("button", { name: /^Psi Development/ }),
      ).toBeEnabled();
    } finally {
      mounted.unmount();
      client.clear();
    }
  });

  it("keeps the contributing record in a comparison row and the restriction with just its alternatives", () => {
    const router = createAtlasRouter(createMemoryHistory({ initialEntries: ["/"] }));
    render(
      <QueryClientProvider client={new QueryClient()}>
        <RouterTestContext router={router}>
          <ProgressionOutcomes
            origin="input"
            grants={[]}
            links={options}
            renderRow={vi.fn()}
            schedules={{ isOpen: () => false, setOpen: vi.fn() }}
          />
        </RouterTestContext>
      </QueryClientProvider>,
    );
    const row = screen.getByText(provider.label).closest("[data-peer]");
    expect(row).toHaveTextContent(instruction + " · Rank 1");
    expect(row).toHaveTextContent("Offered at level 6");
    expect(row).toHaveTextContent(options[0].contribution!.input_condition);
    const standard = screen.getByText("Standard").closest("li");
    for (const text of ["Figment", "or", "Shield", restriction]) {
      expect(standard).toContainElement(screen.getByText(text));
    }
    expect(screen.getByText("Surface").closest("li")).toHaveTextContent(result.label);
    expect(screen.getByText("Surface").closest("li")).not.toHaveTextContent(
      restriction,
    );
    for (const label of [
      provider.label,
      ...options.map((link) => link.neighbor.label),
    ]) {
      expect(screen.getByRole("link", { name: "Read " + label })).toBeInTheDocument();
    }
    expect(
      screen.queryByRole("button", { name: /Inspect .* in graph/ }),
    ).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Search/i })).not.toBeInTheDocument();
  });

  it("renders one instruction with a scoped restriction for each group", () => {
    const router = createAtlasRouter(createMemoryHistory({ initialEntries: ["/"] }));
    const links = [
      ...options,
      member(subject("Guidance"), subject("The Infinite Eye"), true),
    ];
    const renderRow = vi.fn();
    render(
      <QueryClientProvider client={new QueryClient()}>
        <RouterTestContext router={router}>
          <ProgressionOutcomes
            origin="provider"
            grants={[
              {
                id: "decision",
                summary: instruction,
                grant: { key: "decision", steps: [] },
                heading,
                browse_skills: false,
                notes: [],
                destinations: links.map((l) => l.route.id),
              },
            ]}
            links={links}
            renderRow={renderRow}
            schedules={{ isOpen: () => false, setOpen: vi.fn() }}
          />
        </RouterTestContext>
      </QueryClientProvider>,
    );
    expect(screen.getAllByText(instruction)).toHaveLength(1);
    expect(screen.getAllByText("Level 6 · Rank 1")).toHaveLength(1);
    expect(screen.getAllByText(restriction)).toHaveLength(2);
    const standard = screen.getByText("Figment").closest("li");
    expect(standard).toHaveTextContent("Standard");
    expect(standard).toContainElement(screen.getByText("or"));
    expect(standard).toContainElement(screen.getByText("Shield"));
    expect(screen.getByText(result.label).closest("li")).not.toHaveTextContent(
      restriction,
    );
    expect(
      screen.getByRole("link", { name: "Read Imaginary Weapon" }),
    ).toBeInTheDocument();
    expect(renderRow).not.toHaveBeenCalled();
    expect(
      screen.queryByRole("button", { name: /Inspect .* in graph/ }),
    ).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Search/i })).not.toBeInTheDocument();
  });

  it("draws the same three segments from provider, contributor and result, without an extra fetchable subject", () => {
    const link = options[2];
    const key = junctionId(link.contribution!);
    const [canonical] = choices([link]);
    for (const start of [provider, input, result]) {
      const rows = choices([link], start, start === result);
      expect(rows[0].id).toBe(canonical.id);
      const graph = draw(rows, start);
      const contents = graphContents(graph);
      const canvas = canvasProgression(contents);
      expect([...canvas.items.keys()].sort()).toEqual(
        [key, ...[provider, input, result].map((s) => subjectId(s.subject))].sort(),
      );
      expect(graphSubject(canvas.items.get(key)!)).toBeUndefined();
      const cut = cutGraph(graph, { node: key })!;
      expect([...graphContents(cut).items.keys()]).toEqual([subjectId(start.subject)]);
      expect(canvas.items.get(subjectId(result.subject))?.rank).toBe(1);
      expect([...canvas.relations.values()].map(connectionTreatment)).toEqual([
        "decision",
        "contribution",
        "offer",
      ]);
      expect(choiceConnectors(canvas).size).toBe(1);
      expect(
        addGraphChoices(graph, graphNodeItem(provider), [canonical]),
      ).toBeUndefined();
      const focused = new Map<string, GraphChoice>();
      retainContributions(canvas, key, "down", focused);
      expect([...focused.keys()]).toEqual([canonical.id]);
      const anchor = subjectId(start.subject);
      const groups = inspectorGroups(
        anchor,
        start === result ? "up" : "down",
        contents,
        [...canvas.relations.values()],
        rows.map((choice) => ({ choice })),
      );
      expect(groups[0].key).toBe(
        start === provider
          ? "outcomes/spell_choices"
          : start === input
            ? "contributes_to"
            : "outcomes/conditional_choices",
      );
      expect(contributionSections(groups[0])).toHaveLength(1);
      expect([
        ...graphContents(
          prune(graph, anchor, rows, start === result ? "up" : "down"),
        ).items.keys(),
      ]).toEqual([anchor]);
    }
  });

  it("keeps only the remaining additions under each eligible input", () => {
    const choicesForInputs = choices([
      ...options,
      member(subject("Guidance"), subject("The Infinite Eye"), true),
    ]);
    const contents = graphContents(draw(choicesForInputs));
    const remaining = (drawn: number[]) => {
      const rows = choicesForInputs.map((choice, i) => ({
        choice,
        connector: drawn.includes(i) ? choice.id : undefined,
      }));
      const [group] = inspectorGroups(
        subjectId(provider.subject),
        "down",
        contents,
        [],
        rows,
      );
      const [section] = quickSections(
        subjectId(provider.subject),
        {
          owner: provider.subject,
          sections: new Map([["down", [group]]]),
          complete: new Set([group.key]),
          pending: false,
          retry: [],
          ambiguous: false,
        },
        contents.items,
      );
      return section?.children.map((child) => [child.heading, child.entries.length]);
    };
    expect(remaining([])).toEqual([
      ["The Tangible Dream", 3],
      ["The Infinite Eye", 1],
    ]);
    expect(remaining([0, 1, 2])).toEqual([["The Infinite Eye", 1]]);
    expect(remaining([0, 3])).toEqual([["The Tangible Dream", 2]]);
    expect(remaining([0, 1, 2, 3])).toBeUndefined();
  });

  it("shares the input only within one mind and retains independent groups after removal", () => {
    const other = subject("The Infinite Eye");
    const rows = choices([...options, member(subject("Guidance"), other, true)]);
    const graph = draw(rows);
    const providerId = subjectId(provider.subject);
    const partial = prune(graph, providerId, rows.slice(0, 1));
    expect(graphContents(partial).relations.size).toBe(7);
    const single = prune(partial, providerId, rows.slice(1, 3));
    expect(graphContents(single).relations.size).toBe(3);
    expect(graphContents(single).items.has(subjectId(input.subject))).toBe(false);
    const contents = graphContents(graph);
    const key = junctionId(options[0].contribution!);
    const hidden = hideOtherBranches(
      graph,
      key,
      contents,
      canvasProgression(contents),
    )!;
    expect(hidden.access.size).toBe(3);
    expect(graphContents(hidden).items.has(subjectId(other.subject))).toBe(false);
  });

  it("finds the same declared member in a warm inspector as in the focused read", () => {
    const focused = member(result, input, false, "merged", true);
    const { route } = focused;
    if (route.kind !== "effect" || route.outcome.effect.kind !== "receive")
      throw new Error("Expected a contribution");
    const receipt = route.outcome.effect.value;
    receipt.lane = "declared";
    route.label = "Conditionally grants";
    const ordinary: ProgressionGraphLinkView = {
      ...focused,
      route: {
        id: route.id,
        kind: "declared_grant",
        mechanism: { kind: "declared_grant" },
        provider: provider.label,
        target: result.label,
        route_level: { kind: "granted", level: 6 },
        award: { receipt, timing: route.outcome.timing },
        label: "Declared grant",
      },
    };
    const rows = choices([ordinary]);
    const sections = inspectorGroups(
      subjectId(provider.subject),
      "down",
      graphContents(draw(rows)),
      [],
      rows.map((choice) => ({ choice })),
    );
    const target = accessSection(route, false);
    expect(target.key).toBe("declared_grants");
    const section = sections.find(({ key }) => key === target.key)!;
    const [group] = contributionSections(section);
    expect(group.contribution).toEqual(focused.contribution);
    expect(group.rows[0]).toMatchObject({ choice: { route: { id: route.id } } });
    expect(connectionRole(ordinary.route)).toBe("conditional_grant");
    expect(accessLabel(ordinary.route)).toBe(accessLabel(route));
    expect(accessSection(route, true)).toEqual(accessSection(ordinary.route, true));
  });

  it("labels each conditional path on a shared result connector with its own input", async () => {
    const other = subject("The Infinite Eye");
    const graph = draw(
      choices([
        member(result, input, false, "one", true),
        member(result, other, false, "two", true),
      ]),
    );
    const canvas = canvasProgression(graphContents(graph));
    const sizes = new Map(
      [...canvas.items.keys()].map((key) => [key, { width: 188, height: 76 }]),
    );
    const layout = await layoutProgression(canvas, sizes);
    const results = layout.edges.filter((edge) => edge.leg === "result");
    expect(results).toHaveLength(1);
    expect(results[0].ariaLabel).toContain("with The Tangible Dream");
    expect(results[0].ariaLabel).toContain("with The Infinite Eye");
  });

  it("keeps distinct guards, contributors and typed receipts separate from prerequisite evidence", () => {
    const other = subject("The Infinite Eye");
    const records = choices([
      member(result),
      member(result, other, false, "alternate"),
      member(result, input, true, "guarded"),
    ]);
    const rows = resolveChoices(
      subjectId(provider.subject),
      "down",
      records.map((choice) => ({ choice })),
    );
    expect(sectionOptions(rows, "down")).toHaveLength(3);
    const additional = choices([member(result, input, false, "conditional", true)]);
    const direct = graphContents(draw(additional));
    expect([...direct.items.values()].some((item) => item.decision)).toBe(false);
    expect([...direct.relations.values()].map(connectionTreatment)).toEqual([
      "contribution",
      "conditional_grant",
    ]);
    expect([...direct.relations.values()].every((edge) => edge.accessOnly)).toBe(true);
  });

  it.each([
    { groups: 6, slots: 3 },
    { groups: 11, slots: 1 },
  ])(
    "arranges $groups full input groups without obscuring other routes",
    async ({ groups, slots }) => {
      const links = Array.from({ length: groups }, (_, group) =>
        Array.from({ length: slots }, (_, slot) =>
          member(
            subject(`Result ${group} / ${slot}`),
            subject(`Input ${group}`),
            slot < slots - 1,
          ),
        ),
      ).flat();
      const graph = draw(choices(links));
      const canvas = canvasProgression(graphContents(graph));
      expect(canvas.items.size).toBe(1 + groups * (2 + slots));
      expect(canvas.relations.size).toBe(groups * (2 + slots));
      for (const orientation of ["top-down", "left-to-right"] as const) {
        const measured = new Map(
          [...canvas.items.keys()].map((key, i) => [
            key,
            { width: 168 + (i % 4) * 10, height: 62 + (i % 3) * 10 },
          ]),
        );
        const layout = orientGraphLayout(
          await layoutProgression(canvas, sizeForGraphLayout(measured, orientation)),
          orientation,
        );
        expect(progressionConnectorsAreClear(layout), orientation).toBe(true);
      }
    },
  );

  it.each(["top-down", "left-to-right"] as const)(
    "keeps %s paths clear and labels the input and spell rank",
    async (orientation) => {
      const graph = draw(
        choices([
          ...options,
          member(subject("Guidance"), subject("The Infinite Eye"), true),
        ]),
      );
      const canvas = canvasProgression(graphContents(graph));
      const sizes = new Map(
        [...canvas.items.keys()].map((key) => [key, { width: 188, height: 76 }]),
      );
      const layout = orientGraphLayout(
        await layoutProgression(canvas, sizeForGraphLayout(sizes, orientation)),
        orientation,
      );
      expect(
        layout.nodes.find((node) => node.data.label === result.label)?.ariaLabel,
      ).toBe("Imaginary Weapon, Rank 1");
      expect(layout.edges.find((edge) => edge.leg === "input")?.ariaLabel).toContain(
        "Mind chosen at Psychic Dedication",
      );
      expect(progressionConnectorsAreClear(layout)).toBe(true);
    },
  );
});

describe("focused progression admission", () => {
  const generation = "focus-epoch";
  const focus = {
    provider: provider.label,
    contributor: input.label,
    role: "offers",
    decision: "/consumer",
    target: result.label,
  } as const;
  const root = () =>
    ({
      artifact_generation: generation,
      record: { navigation: rootNavigation(provider.label), title: provider.label },
      result: {
        kind: "graph_root",
        prerequisites: [],
        workspace_header: { has_progression: true },
      },
    }) as const;
  const group = (links: ProgressionGraphLinkView[]) => ({
    ...root(),
    result: {
      kind: "graph",
      direction: "outgoing",
      scope: "outcomes",
      offset: 0,
      subject: provider.subject,
      page: { links, dependents: [] },
    },
  });
  const open = (client: QueryClient) =>
    workspaceRoot(client, generation, provider.subject, "graph", focus);

  it("starts both reads together, tracks shared ownership and reuses the admitted pages", async () => {
    const client = new QueryClient();
    const header = deferred<ReturnType<typeof root>>();
    const answer = deferred<ReturnType<typeof group>>();
    const signals: AbortSignal[] = [];
    getProgression.mockImplementation(({ read }, signal) => {
      signals.push(signal);
      return read.kind === "graph_root" ? header.promise : answer.promise;
    });
    const first = open(client);
    const second = workspaceRoot(client, generation, provider.subject, "graph", {
      ...focus,
      target: "Shield",
    });
    const canceled = client.fetchQuery(first).catch(() => undefined);
    const current = client.fetchQuery(second);
    expect(signals).toHaveLength(3);
    await client.cancelQueries({ queryKey: first.queryKey, exact: true });
    expect(signals.map((signal) => signal.aborted)).toEqual([false, true, false]);
    header.resolve(root());
    answer.resolve(group(options));
    await canceled;
    await expect(current).resolves.toMatchObject({ focus: { target: "Shield" } });
    client.removeQueries({ queryKey: second.queryKey, exact: true });
    await expect(client.fetchQuery(second)).resolves.toMatchObject({
      focus: { target: "Shield" },
    });
    expect(getProgression).toHaveBeenCalledTimes(3);
    client.clear();
  });

  it("rejects invalid input locally and preserves root failure precedence", async () => {
    const client = new QueryClient();
    for (const invalid of [
      { ...focus, provider: "Other" },
      { ...focus, target: focus.contributor },
      { ...focus, decision: "" },
    ]) {
      await expect(
        client.fetchQuery(
          workspaceRoot(client, generation, provider.subject, "graph", invalid),
        ),
      ).rejects.toThrow("Invalid progression route");
    }
    expect(getProgression).not.toHaveBeenCalled();
    const header = deferred<never>();
    getProgression.mockImplementation(({ read }) =>
      read.kind === "graph_root"
        ? header.promise
        : Promise.reject(new Error("No matching option")),
    );
    const request = client.fetchQuery(open(client));
    expect(getProgression).toHaveBeenCalledTimes(2);
    header.reject(new Error("Provider unavailable"));
    await expect(request).rejects.toThrow("Provider unavailable");
    client.clear();
  });

  it.each(["group", "decision", "field", "provider", "member", "generation", "role"])(
    "rejects a mismatched focused %s",
    async (cause) => {
      const client = new QueryClient();
      const links = structuredClone(options);
      const first = links[0]!;
      const c = first.contribution!;
      if (cause === "group") c.group_id = "other";
      if (cause === "decision") c.decision_id = "other";
      if (cause === "field") c.decision_field = "/other";
      if (cause === "provider") c.provider = subject("different");
      if (cause === "role") c.role = "conditional_grants";
      if (cause === "member") first.neighbor = subject("different");
      const answer = {
        ...group(links),
        artifact_generation: cause === "generation" ? "stale" : generation,
      };
      getProgression.mockImplementation(async ({ read }) =>
        read.kind === "graph_root" ? root() : answer,
      );
      const request = client.fetchQuery(open(client));
      await expect(request).rejects.toBeInstanceOf(AtlasApiError);
      await expect(request).rejects.toMatchObject(
        cause === "generation"
          ? { status: 409, appError: { code: "artifact_generation_changed" } }
          : { status: 200, message: "Invalid progression response" },
      );
      client.clear();
    },
  );
});
