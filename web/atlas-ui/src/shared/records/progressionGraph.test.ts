import ELK from "elkjs/lib/elk.bundled.js";
import { describe, expect, it, vi } from "vitest";
import type {
  ProgressionEntryView,
  ProgressionGraphPageView,
  ProgressionPathAccessView,
  ProgressionAccessOccurrenceView,
  ProgressionRequirementView,
  RecordNavigationView,
} from "../../generated/atlas";
import { routeLevel } from "./progressionAccessPresentation";
import { accessSection, withOutcomes } from "./progressionSections";
import { progressionConnectorsAreClear } from "./progressionGraphConnectors";
import {
  inspectorGroups,
  contributionSections,
  levelSections,
  sectionOptions,
  needsOfferRequirements,
  projectConnection,
  resolveChoices,
  inspectorRowPresentation,
} from "./progressionGraphInspection";
import {
  layoutProgression,
  type GraphLayout,
  type LayoutChange,
  type GraphPoint,
} from "./progressionGraphLayout";
import {
  addGraphChoices,
  branchChoices,
  choiceConnector,
  choiceConnectors,
  canvasProgression,
  collapseGraphBranch,
  sharedReferenceChoices,
  cutGraph,
  restoreGraphInput,
  expandGraphBranch,
  graphContents,
  graphAnchor,
  graphItemId,
  subjectId,
  hideOtherBranches,
  shownDependents,
  startGraph,
  seedPrerequisiteChains,
  witnessId,
  startGraphForItem,
  retainContributions,
  retainFocusedGrants,
  type GraphChoice,
  type GraphContents,
  type GraphBranchPage,
  type GraphDirection,
  type GraphModel,
} from "./progressionGraphModel";
import {
  accessLabel,
  cardContext,
  connectionRole,
  connectionRoles,
  connectionTreatment,
} from "./progressionGraphPresentation";

function navigation(record_key: string): RecordNavigationView {
  return {
    record_key,
    embedded_path: [],
    field: null,
    passage: null,
    source_fingerprint: null,
  };
}

function requirement(record: string, path: string): ProgressionRequirementView {
  return {
    body: { kind: "record", record_key: record, qualification: "plain" },
    label: record,
    navigation: navigation(record),
    path,
  };
}

function group(
  kind: "all_of" | "any_of",
  path: string,
  ...children: ProgressionRequirementView[]
): ProgressionRequirementView {
  return {
    body: { kind, children },
    label: kind === "all_of" ? "All of" : "Any of",
    path,
  };
}

function offer(
  id: string,
  provider: string,
  target: string,
  level = 4,
  printed_level = 2,
): ProgressionAccessOccurrenceView {
  return {
    id,
    provider,
    target,
    printed_level,
    kind: "offer",
    label: "Archetype feat",
    route_level: { kind: "offered", level },
    mechanism: { kind: "archetype_feat", skill_feat: false },
  };
}

function overview(required: ProgressionEntryView[] = []) {
  return {
    prerequisites: [] as ProgressionRequirementView[],
    required: { entries: required },
  };
}

type GraphFixture = ReturnType<typeof overview>;

function start(fixture: GraphFixture, label: string) {
  return startGraph(navigation("root"), fixture.prerequisites, label);
}

function requiredBy(fixture: GraphFixture) {
  return { kind: "required_by", page: fixture.required } as const;
}

function dependent(record: string): ProgressionEntryView {
  return {
    navigation: navigation(record),
    title: record,
    requirements: [requirement("root", "/root")],
    witnesses: [{ path: "/root", alternative: false }],
  };
}

function expand(
  graph: GraphModel,
  record: string,
  direction: GraphDirection,
  ...pages: GraphFixture[]
) {
  const item = graphContents(graph).items.get(`record:${record}`)!;
  const next = expandGraphBranch(
    graph,
    item,
    pages.map((page) =>
      direction === "up"
        ? { kind: "prerequisites", prerequisites: page.prerequisites }
        : requiredBy(page),
    ),
  );
  if (!next) throw new Error(`Expected ${record} to expand ${direction}`);
  return next;
}

function collapse(graph: GraphModel, record: string, direction: GraphDirection) {
  const contents = graphContents(graph);
  return collapseGraphBranch(
    graph,
    `record:${record}`,
    direction,
    contents,
    canvasProgression(contents),
  );
}

function hide(graph: GraphModel, record: string) {
  const contents = graphContents(graph);
  const result = hideOtherBranches(
    graph,
    `record:${record}`,
    contents,
    canvasProgression(contents),
  );
  if (!result) throw new Error(`Expected to hide other branches around ${record}`);
  return result;
}

function withDependents(view: GraphFixture) {
  return expand(start(view, "Root"), "root", "down", view);
}

describe("Graph edit support", () => {
  it("removes an isolated comparison without disturbing the protected root", () => {
    const graph = startGraph(navigation("root"), [], "Root");
    const peer = startGraph(navigation("other"), [], "Other");
    const comparison = {
      ...graph,
      nodes: new Map([...graph.nodes, ...peer.nodes]),
      comparisonRoots: new Set([graph.anchor, peer.anchor]),
    };
    const cut = cutGraph(comparison, { node: peer.anchor })!;
    expect([...graphContents(cut).items.keys()]).toEqual([graph.anchor]);
    expect(cut.comparisonRoots).toBeUndefined();
  });

  it("removes only the chosen text occurrence while protecting the collector", () => {
    const text = {
      body: { kind: "authored_text" },
      label: "Animal Companion",
    } as const;
    const tree = group(
      "any_of",
      "/or",
      { ...text, path: "/a" },
      { ...text, path: "/b" },
    );
    const graph = startGraph(navigation("root"), [tree], "Root");
    const item = (path: string) => JSON.stringify([graph.anchor, path]);
    expect(cutGraph(graph, { nodes: [item("/or"), item("/a")] })).toBeUndefined();
    const cut = cutGraph(graph, { node: item("/a") })!;
    expect(graphContents(cut).items.has(item("/a"))).toBe(false);
    expect(graphContents(cut).items.has(item("/b"))).toBe(true);
    expect(cut.requirements.get(graph.anchor)).toEqual([tree]);
    const restored = restoreGraphInput(cut, witnessId(graph.anchor, "/a"))!;
    expect(graphContents(restored).items).toEqual(graphContents(graph).items);
    expect(graphContents(restored).relations).toEqual(graphContents(graph).relations);
  });

  it.each(["all_of", "any_of"] as const)(
    "preserves authored %s and restores just a hidden input",
    (kind) => {
      const expression = group(
        kind,
        "/joint",
        requirement("a", "/0"),
        requirement("b", "/1"),
      );
      const graph = startGraph(navigation("root"), [expression], "Root");
      expect(cutGraph(graph, { node: "record:root" })).toBeUndefined();
      const cut = cutGraph(graph, { node: "record:a" })!;
      expect(graphContents(cut).items.has("record:a")).toBe(false);
      expect(graphContents(cut).items.has("record:b")).toBe(true);
      expect(cut.requirements.get("record:root")).toEqual([expression]);
      const hidden = witnessId("record:root", "/0");
      expect(cut.hidden?.get(hidden)?.label).toBe("a");
      expect(cut.hidden?.get(hidden)?.rule).toContain("(a, b)");
      expect(cardContext(graphContents(cut).items.get("record:root")!)).toContain(
        "1 hidden input",
      );
      const empty = cutGraph(cut, { node: "record:b" })!;
      expect([...graphContents(empty).items.keys()]).toEqual(["record:root"]);
      expect(graphContents(empty).relations.size).toBe(0);
      const later = expand(cut, "root", "down", overview([dependent("more")]));
      expect(graphContents(later).items.has("record:a")).toBe(false);
      const restored = restoreGraphInput(later, hidden)!;
      expect(graphContents(restored).items.has("record:a")).toBe(true);
      expect(graphContents(restored).items.has("record:more")).toBe(true);
      expect(graphContents(graph).items.has("record:a")).toBe(true);
    },
  );
  it("preserves a retained subject after Hide and removes only an exclusive branch", () => {
    const child = (record: string, parent: string) => ({
      ...dependent(record),
      requirements: [requirement(parent, "/root")],
    });
    const pair = withDependents(overview([dependent("b")]));
    const three = expand(pair, "b", "down", overview([child("c", "b")]));
    const four = expand(three, "c", "down", overview([child("d", "c")]));
    const cut = cutGraph(four, { node: "record:c" })!;
    expect([...graphContents(cut).items.keys()].sort()).toEqual([
      "record:b",
      "record:root",
    ]);
    const focused = hide(four, "c");
    expect(focused.support).toBe("record:c");
    const after = cutGraph(focused, { node: "record:d" })!;
    expect([...graphContents(after).items.keys()].sort()).toEqual([
      "record:b",
      "record:c",
    ]);
  });
});

describe("Progression graph relationships", () => {
  it("distinguishes an ancestry decision from subsequent access to a feat", () => {
    const access: ProgressionAccessOccurrenceView = {
      id: "adoption-lore",
      provider: "adoption",
      target: "lore",
      printed_level: 1,
      kind: "offer",
      label: "Conditional access · Elf feat pool",
      mechanism: {
        kind: "selectable",
        selection: { kind: "adopted_ancestry_feat", requires_gm_ruling: true },
      },
    };
    expect(accessLabel(access)).toBe("Conditional access · Elf feat pool");
    expect(accessSection(access, true).title).toBe("Available through");
    const choice = {
      ...access,
      id: "adoption-elf",
      target: "elf",
      label: "Ancestry choice",
      printed_level: null,
    };
    expect(accessSection(choice, false).title).toBe("Ancestry feat access");
    expect(connectionRole(choice)).toBe("conditional_access");
    expect(connectionRole(access)).toBe("conditional_access");
    expect(accessLabel(choice)).toBe("Ancestry choice");
    expect(accessLabel(offer("other", "provider", "feat"))).toBe("Offers at level 4");
  });

  it("routes the Combat Grab providers to distinct ports on its card", async () => {
    const providers = [
      ["Wrestler Dedication", 2, 184],
      ["Basic Maneuver", 4, 158],
      ["Advanced Maneuver", 6, 185],
      ["Fighter", undefined, 102],
    ] as const;
    const graph = start(overview(), "Combat Grab");
    const root = graph.nodes.get("record:root")!;
    const expanded = expandGraphBranch(graph, root, [
      {
        kind: "graph",
        direction: "incoming",
        subject: { kind: "record" as const, record_key: "root" },
        offset: 0,
        page: {
          links: [],
          dependents: [],
          record_routes: providers.map(([title, level]) => ({
            navigation: navigation(title),
            title,
            level,
            requirements: [],
            witnesses: [],
            routes: [offer(title, title, "root")],
          })),
        },
      },
    ])!;
    const contents = graphContents(expanded);
    const sizes = new Map([
      ["record:root", { width: 50, height: 146 }],
      ...providers.map(
        ([label, _, height]) => [`record:${label}`, { width: 50, height }] as const,
      ),
    ]);
    const layout = await layoutProgression(contents, sizes);
    expect(new Set(layout.edges.map(({ data }) => data?.targetOffset)).size).toBe(4);
    expect(progressionConnectorsAreClear(layout)).toBe(true);
  });

  it("preserves every direct path, grant and listing under repeated and opposite-direction reads", () => {
    const first = requirement("provider", "/first");
    const second = {
      ...first,
      path: "/second",
      label: "Another rendering",
      link_suffix: " (display only)",
    };
    const graph = startGraph(navigation("target"), [first, second], "Target", 6);
    const target = graph.nodes.get(graph.anchor)!;
    const listing = offer("offer", "provider", "target", 4, 6);
    const incoming: GraphBranchPage = {
      kind: "graph",
      direction: "incoming",
      offset: 0,
      subject: { kind: "record", record_key: "target" },
      page: {
        links: [],
        dependents: [],
        record_routes: [
          {
            navigation: navigation("provider"),
            title: "Provider",
            requirements: [],
            witnesses: [],
            routes: [listing],
          },
        ],
      },
    };
    const initial = expandGraphBranch(graph, target, [incoming])!;
    const contents = graphContents(initial);
    const [edge] = contents.relations.values();
    const projection = projectConnection(
      contents,
      { kind: "connector", id: edge.id },
      { ...edge, ariaLabel: "Provider to Target" },
    )!;
    expect(needsOfferRequirements(projection, [])).toBe(true);
    const provider = contents.items.get("record:provider")!;
    const grant: ProgressionAccessOccurrenceView = {
      ...listing,
      id: "grant",
      kind: "grant",
      label: "Grant",
      route_level: { kind: "granted", level: 8 },
      mechanism: { kind: "fixed_grant" },
    };
    const outgoing: GraphBranchPage = {
      kind: "graph",
      direction: "outgoing",
      offset: 0,
      subject: { kind: "record", record_key: "provider" },
      page: {
        links: [],
        dependents: [],
        record_routes: [
          {
            navigation: navigation("target"),
            title: "Target",
            requirements: [first, second],
            witnesses: [first, second].map(({ path }) => ({
              path,
              alternative: false,
            })),
            routes: [{ ...listing, label: "Renamed" }, grant],
          },
        ],
      },
    };
    const merged = expandGraphBranch(initial, provider, [outgoing, outgoing])!;
    expect(expandGraphBranch(merged, target, [incoming])).toBeUndefined();
    const drawn = graphContents(merged);
    expect(drawn.relations.size).toBe(1);
    const combined = drawn.relations.get(edge.id)!;
    expect(combined.access?.map(({ id }) => id)).toEqual(["offer", "grant"]);
    expect(combined.optionRequirements).toEqual([first, second]);
    const connectors = choiceConnectors(drawn);
    const choices = [...branchChoices(provider, outgoing)];
    expect(new Set(choices.map(({ id }) => id)).size).toBe(4);
    for (const choice of choices)
      expect(choiceConnector(connectors, choice)).toBe(edge.id);
    expect(
      needsOfferRequirements(
        { ...projection, explanation: { ...projection.explanation, requirements: [] } },
        [],
      ),
    ).toBe(false);
  });

  it("adds a late offer to the named prerequisite connector in place", () => {
    const record = dependent("option");
    record.requirements[0].link_suffix = " (display only)";
    const graph = withDependents(overview([record]));
    const root = graph.nodes.get("record:root")!;
    const [prerequisite] = graphContents(graph).relations.values();
    const expanded = expandGraphBranch(graph, root, [
      {
        kind: "graph",
        direction: "outgoing",
        subject: { kind: "record" as const, record_key: "root" },
        offset: 0,
        page: {
          links: [],
          dependents: [],
          record_routes: [
            {
              ...record,
              routes: [offer("offer", "root", "option")],
            },
          ],
        },
      },
    ])!;
    const contents = canvasProgression(graphContents(expanded));
    expect([...contents.relations.values()]).toEqual([
      expect.objectContaining({
        id: prerequisite.id,
        source: "record:root",
        target: "record:option",
        access: [offer("offer", "root", "option")],
      }),
    ]);
    const [combined] = contents.relations.values();
    expect(connectionRoles(combined)).toEqual(["prerequisite", "offer"]);
    expect(connectionTreatment(combined)).toBe("prerequisite");
    expect(shownDependents(contents, "record:root")).toEqual(["record:option"]);
    expect(graphContents(collapse(expanded, "root", "down")!).items.size).toBe(1);
  });

  it("keeps the offer connector ID when a later upstream expansion finds the prerequisite", () => {
    const graph = start(overview(), "Root");
    const root = graph.nodes.get("record:root")!;
    const record = dependent("option");
    const route = offer("offer", "root", "option");
    const offered = expandGraphBranch(graph, root, [
      {
        kind: "graph",
        direction: "outgoing",
        subject: { kind: "record" as const, record_key: "root" },
        offset: 0,
        page: {
          links: [],
          dependents: [],
          record_routes: [
            {
              ...record,
              witnesses: [],
              routes: [route, { ...route, id: "other offering" }],
            },
          ],
        },
      },
    ])!;
    const [edge] = graphContents(offered).relations.values();
    expect(connectionTreatment(edge)).toBe("offer");
    const option = offered.nodes.get("record:option")!;
    const combined = expandGraphBranch(offered, option, [
      {
        kind: "prerequisites",
        prerequisites: record.requirements,
      },
    ])!;
    const edges = [...graphContents(combined).relations.values()];
    expect(edges).toHaveLength(1);
    expect(edges[0].id).toBe(edge.id);
    expect(connectionRoles(edges[0])).toEqual(["prerequisite", "offer"]);
    expect(edges[0].access?.map(({ id }) => id)).toEqual(["offer", "other offering"]);
  });

  it("keeps each offer level and the prerequisite when cutting shared connectors", () => {
    const model = start(overview(), "Root");
    const root = model.nodes.get(model.anchor)!;
    const choices = [
      ...branchChoices(root, {
        kind: "graph",
        direction: "outgoing",
        subject: { kind: "record", record_key: "root" },
        offset: 0,
        page: {
          links: [],
          dependents: [],
          record_routes: [
            {
              ...dependent("option"),
              routes: [
                offer("a", "root", "option", 4),
                offer("b", "root", "option", 6),
              ],
            },
          ],
        },
      }),
    ];
    const graph = addGraphChoices(model, root, choices)!;
    const drawn = graphContents(graph);
    const groups = inspectorGroups(
      model.anchor,
      "down",
      drawn,
      [...drawn.relations.values()],
      resolveChoices(
        model.anchor,
        "down",
        choices.map((choice) => ({
          choice,
          connector: choiceConnector(choiceConnectors(drawn), choice),
        })),
      ),
    );
    expect(groups.map((g) => g.title)).toEqual(["Required by", "Archetype feats"]);
    const levels = levelSections(groups[1]);
    expect(levels.map((g) => g.title)).toEqual(["Level 4", "Level 6"]);
    const cut = sectionOptions(levels[0].rows, "down");
    expect(cut.shown).toBe(1);
    const next = collapseGraphBranch(
      graph,
      graph.anchor,
      "down",
      drawn,
      drawn,
      cut.choices,
    )!;
    const edge = [...graphContents(next).relations.values()][0];
    expect(edge.access?.map((route) => route.id)).toEqual(["b"]);
    expect(edge.witnesses).toHaveLength(1);
    expect(
      collapseGraphBranch(
        next,
        next.anchor,
        "down",
        graphContents(next),
        graphContents(next),
        cut.choices,
      ),
    ).toBeUndefined();
  });

  it("groups source notes by section identity across pages, even with equal or changed labels", () => {
    const location = {
      record: "feats-srd:sample",
      embedded_path: [],
      field: "/system/rules/1",
    };
    const groups = withOutcomes(
      [],
      [
        {
          source_notes: [
            {
              heading: { kind: "spellcasting", label: "Training" },
              location,
              text: "One",
            },
            {
              heading: { kind: "proficiencies", label: "Training" },
              location,
              text: "Two",
            },
          ],
        },
        {
          source_notes: [
            {
              heading: { kind: "spellcasting", label: "Magic" },
              location,
              text: "Three",
            },
          ],
        },
      ],
    );
    expect(groups.map(({ key, notes }) => [key, notes])).toEqual([
      ["outcomes/proficiencies", ["Two"]],
      ["outcomes/spellcasting", ["One", "Three"]],
    ]);
  });

  it("keeps a reverse skill witness on its provider without inventing other skill paths", () => {
    const item = {
      kind: "proficiency" as const,
      label: "Expert in Deception",
      subjectKey: "deception",
    };
    const root = startGraphForItem(item);
    const route: ProgressionPathAccessView = {
      kind: "effect",
      id: "expert",
      label: "Grants",
      evidence: null,
      level: null,
      notes: ["If already trained."],
      outcome: {
        // A reverse witness has no visible provider block.
        rank_context: { grant_key: "choice", alternative: 0, optional_choice: false },
        effect: {
          kind: "proficiency",
          value: {
            field: "skill",
            subject: { kind: "skill", name: "Deception" },
            rank: "expert",
            change: "increase_one",
            level: null,
            lifetime: { kind: "permanent" },
            selection: "open",
            producer: null,
            option: null,
            eligibility: null,
            decision: null,
            written: null,
          },
        },
        selection: "open",
        timing: { trigger: "acquisition", earliest_level: null },
        presentation: {
          group_id: "choice",
          heading: { kind: "proficiencies", label: "Proficiencies" },
          reverse_heading: {
            kind: "skill_choices",
            label: "Available through a skill choice",
          },
          order: 0,
          layout: { kind: "single" },
        },
      },
    };
    expect(accessSection(route, true).kind).toBe("skill_choices");
    expect(
      accessSection(
        {
          ...route,
          outcome: {
            ...route.outcome,
            presentation: {
              ...route.outcome.presentation,
              reverse_heading: {
                kind: "providers" as const,
                label: "Available through a skill choice",
              },
            },
          },
        },
        true,
      ),
    ).toMatchObject({ kind: "providers", title: "Available through a skill choice" });
    const provider = { kind: "record", record_key: "provider" } as const;
    const contents = graphContents(
      expandGraphBranch(root, item, [
        {
          kind: "graph",
          subject: { kind: "requirement", key: "deception" },
          direction: "incoming",
          offset: 0,
          page: {
            dependents: [],
            links: [
              {
                route,
                neighbor: {
                  subject: provider,
                  label: "Skill choice",
                  navigation: navigation("provider"),
                  level: null,
                },
              },
            ],
          },
        },
      ])!,
    );
    const id = "record:provider";
    const page: ProgressionGraphPageView = {
      dependents: [],
      links: [],
      grants: [
        {
          id: "choice",
          grant: {
            key: "choice",
            choice: {
              options: [
                {
                  picks: 1,
                  distinct: false,
                  replacement: null,
                  slots: [
                    {
                      producer: null,
                      position: null,
                      availability: null,
                      optional: false,
                      domain: {
                        proficiency: [
                          { name: "Deception", option: 0 },
                          { name: "Diplomacy", option: 1 },
                        ],
                      },
                    },
                  ],
                },
              ],
            },
            steps: [
              {
                option: 0,
                slot: 0,
                effects: [route.outcome.effect],
                timing: route.outcome.timing,
              },
            ],
          },
          summary: "Choose a skill.",
          heading: { kind: "proficiencies", label: "Proficiencies" },
          destinations: [],
          browse_skills: true,
          notes: [],
        },
      ],
    };
    const choices = new Map<string, GraphChoice>();
    const outgoing = {
      kind: "graph",
      subject: provider,
      direction: "outgoing",
      offset: 0,
      page,
    } as const;
    expect([...branchChoices(contents.items.get(id)!, outgoing)]).toEqual([]);
    const edges = [...contents.relations.values()];
    const [empty] = inspectorGroups(id, "down", contents, edges, [], {
      outcomePages: [page],
    });
    expect(empty.rows).toEqual([]);
    expect(empty.grants).toEqual(page.grants);
    retainFocusedGrants(contents, id, choices);
    retainFocusedGrants(contents, id, choices);
    expect(choices.size).toBe(1);
    const [choice] = choices.values();
    const connector = choiceConnector(choiceConnectors(contents), choice);
    expect(connector).toBe(edges[0].id);
    expect(choice).toMatchObject({ item, route, source: id, target: root.anchor });
    const [focused] = inspectorGroups(
      id,
      "down",
      contents,
      edges,
      [{ choice, connector }],
      { outcomePages: [page] },
    );
    expect(focused.grants).toEqual(page.grants);
    expect(focused.rows).toHaveLength(1);
    const owner = contents.items.get(id)!;
    const details = inspectorRowPresentation(focused.rows[0], owner, "down", focused);
    expect(details.facts).toContain("If already trained.");
    const displayed = {
      ...focused,
      grants: [{ ...page.grants![0], notes: ["If already trained."] }],
    };
    expect(
      inspectorRowPresentation(focused.rows[0], owner, "down", displayed).facts,
    ).not.toContain("If already trained.");
    expect(
      inspectorRowPresentation(focused.rows[0], owner, "up", displayed).facts,
    ).toContain("If already trained.");
    const anotherChoice = {
      ...focused,
      grants: [
        {
          ...displayed.grants[0],
          grant: { ...displayed.grants[0].grant, key: "another" },
        },
      ],
    };
    expect(
      inspectorRowPresentation(focused.rows[0], owner, "down", anotherChoice).facts,
    ).toContain("If already trained.");
    const scoped = {
      ...focused,
      grants: [
        {
          ...page.grants![0],
          summary: undefined,
          browse_skills: false,
          destinations: ["expert"],
          notes: ["If already trained."],
        },
      ],
    };
    expect(
      inspectorRowPresentation(focused.rows[0], owner, "down", scoped).facts,
    ).toContain("If already trained.");

    // An inherited table can fold the earlier rank out of the unconnected
    // overview. The exact path remains inspectable from the reverse page.
    const inherited: ProgressionGraphPageView = {
      ...page,
      grants: [
        {
          ...page.grants![0],
          browse_skills: false,
          inheritance: {
            source: {
              subject: provider,
              label: "Source",
              navigation: navigation("provider"),
              level: null,
            },
            folded_routes: [route.id],
          },
        },
      ],
    };
    const inspect = (connection?: string) =>
      inspectorGroups(
        id,
        "down",
        contents,
        edges,
        [{ choice, connector: connection }],
        { outcomePages: [inherited] },
      )[0];
    expect(inspect().rows).toEqual([]);
    const connected = inspect(connector);
    expect(connected.rows).toHaveLength(1);
    expect(connected.rows[0]).toMatchObject({ connector, choice: { route } });
    expect(
      inspectorRowPresentation(connected.rows[0], owner, "down", connected).facts,
    ).toEqual([]);
  });

  it("keeps repeated member offers distinct on the same inverse pool edge", () => {
    const model = start(overview(), "Root");
    const item = model.nodes.get(model.anchor)!;
    const routes = ["first", "second"].map((id) => offer(id, "provider", "root"));
    const choices = [
      ...branchChoices(item, {
        kind: "graph",
        direction: "incoming",
        subject: { kind: "record", record_key: "root" },
        offset: 0,
        page: {
          links: [],
          dependents: [],
          decisions: {
            choices: [
              {
                subject: { kind: "pool", key: "feats" },
                title: "Archetype feats",
                role: "pool",
                witness: "answer",
                step: {
                  provider: "provider",
                  purpose: "archetype",
                  pool: "feats",
                  offer: "offer",
                  member_routes: routes,
                },
              },
            ],
          },
        },
      }),
    ];
    const options = sectionOptions(
      choices.map((choice) => ({ choice })),
      "up",
    );
    expect(options).toMatchObject({ total: 1, rowCount: 1 });
    expect(options.choices).toHaveLength(2);
    const first = addGraphChoices(model, item, [choices[0]])!;
    const drawn = choiceConnectors(graphContents(first));
    expect(choiceConnector(drawn, choices[0])).toBeDefined();
    expect(choiceConnector(drawn, choices[1])).toBeUndefined();
    const both = graphContents(addGraphChoices(first, item, [choices[1]])!);
    expect([...both.relations.values()]).toMatchObject([{ access: routes }]);
  });

  it("counts incoming providers separately and retains all routes for a repeated provider", () => {
    const model = start(overview(), "Root");
    const choices = [
      ...branchChoices(model.nodes.get(model.anchor)!, {
        kind: "graph",
        direction: "incoming",
        subject: { kind: "record", record_key: "root" },
        offset: 0,
        page: {
          links: [],
          dependents: [],
          record_routes: ["a", "b"].map((key) => ({
            ...dependent(key),
            title: "Shared name",
            routes: (key === "a" ? ["1", "2"] : ["3"]).map((id) =>
              offer(id, key, "root"),
            ),
          })),
        },
      }),
    ];
    const result = sectionOptions(
      choices.map((choice, i) => ({ choice, connector: i ? "visible" : undefined })),
      "up",
    );
    expect(result).toMatchObject({ total: 2, shown: 1 });
    expect(result.choices).toHaveLength(3);
    expect(result.display).toHaveLength(2);
    expect(result.display[0]).toMatchObject({
      occurrences: choices.slice(0, 2),
      connector: undefined,
    });
    expect(result.display[1]).toMatchObject({
      choice: choices[2],
      connector: "visible",
    });
  });

  it("combines unpainted direct offers by exact relationship and leaves grouped offers separate", () => {
    const root = start(overview(), "Root").nodes.get("record:root")!;
    const direct = { ...dependent("direct"), title: "Option" };
    const grouped = {
      ...dependent("grouped"),
      requirements: [
        group(
          "all_of",
          "/requirements",
          requirement("root", "/root"),
          requirement("other", "/other"),
        ),
      ],
    };
    const optionWithSameName = {
      ...dependent("different"),
      title: "Option",
      witnesses: [],
    };
    const page = {
      kind: "graph" as const,
      direction: "outgoing" as const,
      subject: { kind: "record" as const, record_key: "root" },
      offset: 0,
      page: {
        links: [],
        dependents: [],
        record_routes: [direct, grouped, optionWithSameName].map((record, index) => ({
          ...record,
          routes:
            index === 0
              ? [4, 6].map((level) =>
                  offer(
                    `direct-offer-${level}`,
                    "root",
                    record.navigation.record_key,
                    level,
                  ),
                )
              : [offer(`offer-${index}`, "root", record.navigation.record_key)],
        })),
      },
    };
    const contents = graphContents(start(overview(), "Root"));
    const choices = [...branchChoices(root, page)];
    const [requirements, offers] = inspectorGroups(
      "record:root",
      "down",
      contents,
      [],
      resolveChoices(
        "record:root",
        "down",
        choices.map((choice) => ({ choice })),
      ),
    );
    expect(requirements.rows).toHaveLength(2);
    expect(requirements.rows[0]).toMatchObject({
      choice: { kind: "dependent", item: { navigation: navigation("direct") } },
    });
    const directRow = requirements.rows[0];
    if (!("choice" in directRow)) throw new Error("Expected a resolved prerequisite");
    const selected = projectConnection(contents, {
      kind: "choice",
      subject: "record:root",
      direction: "down",
      id: directRow.choice.id,
      row: directRow,
    });
    expect(selected?.explanation.routes.map((route) => route.id)).toEqual([
      "direct-offer-4",
      "direct-offer-6",
    ]);
    expect(inspectorRowPresentation(directRow, root, "down").facts).toEqual([
      "Printed level 2",
    ]);
    expect(directRow.relatedOffers?.map(({ route }) => routeLevel(route))).toEqual([
      4, 6,
    ]);
    expect(offers.rows).toMatchObject([
      { choice: { route: { id: "direct-offer-4" } } },
      { choice: { route: { id: "direct-offer-6" } } },
      { choice: { route: { id: "offer-1" } } },
      { choice: { route: { id: "offer-2" } } },
    ]);
  });

  it.each(["up", "down"] as const)(
    "keeps the offer distinct from a partially drawn conjunction (%s)",
    (direction) => {
      const prerequisite = requirement("root", "/root");
      const hp = {
        body: { kind: "authored_text" },
        path: "/hp",
        label: "At most 8 HP per level",
      } satisfies ProgressionRequirementView;
      const requirements = [group("all_of", "/requirements", prerequisite, hp)];
      const listing = {
        ...offer("champion", "root", "resiliency", 4, 4),
        qualification: {
          prerequisite_policy: "applies",
          route_requirements: { kind: "required", requirements: [hp] },
        },
      } satisfies ProgressionAccessOccurrenceView;
      const incoming = direction === "up";
      const anchor = incoming ? "resiliency" : "root";
      const graph = startGraph(navigation(anchor), [], anchor);
      const item = graph.nodes.get(graph.anchor)!;
      const link: GraphBranchPage = {
        kind: "graph",
        direction: incoming ? "incoming" : "outgoing",
        subject: { kind: "record", record_key: anchor },
        offset: 0,
        page: {
          links: [],
          dependents: [],
          record_routes: [
            {
              ...dependent(incoming ? "root" : "resiliency"),
              requirements: incoming ? [] : requirements,
              witnesses: incoming
                ? []
                : [{ path: prerequisite.path, alternative: false }],
              routes: [listing],
            },
          ],
        },
      };
      const choices = [
        ...branchChoices(item, link),
        ...(incoming
          ? branchChoices(item, { kind: "prerequisites", prerequisites: requirements })
          : []),
      ];
      const dependency = choices.find((choice) => choice.kind !== "access")!;
      const access = choices.find((choice) => choice.kind === "access")!;

      function verify(model: GraphModel) {
        const contents = graphContents(model);
        const canvas = canvasProgression(contents);
        const connectors = choiceConnectors(canvas);
        const rows = resolveChoices(
          graph.anchor,
          direction,
          choices.map((choice) => ({
            choice,
            connector: choiceConnector(connectors, choice),
          })),
        );
        const groups = inspectorGroups(
          graph.anchor,
          direction,
          contents,
          [...canvas.relations.values()],
          rows,
        );
        const row = groups.find(
          ({ title }) => title === (incoming ? "Available through" : "Archetype feats"),
        )?.rows[0];
        if (!row || !("choice" in row)) throw new Error("Expected a separate listing");
        const projection = projectConnection(contents, {
          kind: "choice",
          subject: graph.anchor,
          direction,
          id: row.choice.id,
          row,
        })!;
        expect(projection.explanation.routes).toEqual([listing]);
      }
      verify(graph);
      for (const [first, second] of [
        [dependency, access],
        [access, dependency],
      ]) {
        const once = addGraphChoices(graph, item, [first])!;
        verify(once);
        const both = addGraphChoices(once, item, [second])!;
        verify(both);
        const target = graphContents(both).items.get("record:resiliency")!;
        const siblings = branchChoices(target, {
          kind: "prerequisites",
          prerequisites: requirements,
        });
        verify(addGraphChoices(both, target, siblings)!);
        verify(collapse(both, anchor, direction)!);
      }
    },
  );

  it.each([" muse", undefined])(
    "keeps a qualified prerequisite separate from an offer with display suffix %s",
    (suffix) => {
      const view = overview();
      view.prerequisites = [
        {
          ...requirement("maestro", "/muse"),
          body: { kind: "record", qualification: "other", record_key: "maestro" },
          label: "Maestro",
          link_suffix: suffix,
        },
      ];
      const model = start(view, "Harmonize");
      const subject = model.nodes.get("record:root")!;
      const page = {
        kind: "graph" as const,
        direction: "incoming" as const,
        subject: { kind: "record" as const, record_key: "root" },
        offset: 0,
        page: {
          links: [],
          dependents: [],
          record_routes: [
            {
              ...dependent("maestro"),
              requirements: [],
              witnesses: [],
              routes: [offer("offer", "maestro", "root")],
            },
          ],
        },
      };
      const graph = graphContents(expandGraphBranch(model, subject, [page])!);
      const connectors = choiceConnectors(graph);
      const choices = [...branchChoices(subject, page)];
      const groups = inspectorGroups(
        "record:root",
        "up",
        graph,
        [...graph.relations.values()],
        choices.map((choice) => ({
          choice,
          connector: choiceConnector(connectors, choice),
        })),
      );
      expect([...graph.relations.values()].map(connectionTreatment)).toEqual([
        "prerequisite",
        "offer",
      ]);
      expect(groups.map(({ title, rows }) => [title, rows.length])).toEqual([
        ["Prerequisites", 1],
        ["Available through", 1],
      ]);
    },
  );

  it("keeps the authored muse qualifier next to the linked record title", () => {
    const view = overview();
    view.prerequisites = [
      {
        ...requirement("maestro", "/muse"),
        body: {
          kind: "condition",
          condition: {
            kind: "selection",
            requirement: {
              kind: "class_option",
              selector: "bard_muse",
              option: { record_key: "maestro" },
            },
          },
        },
        subject_key: "selected-maestro",
        label: "Maestro",
        link_suffix: " muse",
      },
    ];
    const graph = graphContents(
      startGraph(navigation("root"), view.prerequisites, "Harmonize", 6),
    );
    const owner = graph.items.get("record:root")!;
    const [choice] = branchChoices(owner, {
      kind: "prerequisites",
      prerequisites: view.prerequisites,
    });
    const row = inspectorRowPresentation({ choice }, owner, "up");
    expect(row.level).toBeUndefined();
    expect(row.navigation?.record_key).toBe("maestro");
    expect(graph.items.get("requirement:selected-maestro")).toMatchObject({
      label: "Maestro muse",
      linkLabel: "Maestro",
    });
  });

  it("keeps separate qualified uses of the same spell through a reverse Any group", () => {
    const casting = (label: string, path: string): ProgressionRequirementView => ({
      body: {
        kind: "casting",
        requirement: { kind: "named_spell", record_key: "root", qualification: null },
      },
      label,
      path,
      navigation: navigation("root"),
    });
    const slots = casting("Root in your spell repertoire", "/any/slots");
    const innate = casting("Root as an innate spell", "/any/innate");
    const graph = withDependents(
      overview([
        {
          ...dependent("benefit"),
          requirements: [group("any_of", "/any", slots, innate)],
          witnesses: [slots, innate].map(({ path }) => ({
            path,
            alternative: true,
            retain_requirement: true,
          })),
        },
      ]),
    );
    const canvas = canvasProgression(graphContents(graph));
    expect(canvas.items.get("record:root")?.label).toBe("Root");
    const references = [...canvas.relations.values()].filter((edge) => edge.reference);
    expect(references.map(({ target }) => canvas.items.get(target)?.label)).toEqual([
      slots.label,
      innate.label,
    ]);
    expect(
      [...canvas.relations.values()].filter((edge) => edge.alternative),
    ).toHaveLength(2);
    expect(shownDependents(canvas, "record:root")).toEqual(["record:benefit"]);
    expect(collapse(graph, "root", "down")?.requirements.size).toBe(0);
  });

  it("preserves whole prerequisites for a dependent connected through another open path", () => {
    const branch = dependentWithSharedPrerequisites();
    const source = withDependents(overview([branch, dependent("near")]));
    const another = dependent("another");
    another.requirements = [requirement("near", "/root")];
    const expanded = expand(
      source,
      "near",
      "down",
      overview([
        { ...branch, witnesses: [{ path: "/near", alternative: false }] },
        another,
      ]),
    );
    const remaining = collapse(expanded, "near", "down")!;
    expect(graphContents(remaining).items.has("record:branch")).toBe(true);
    expect(remaining.requirements.get("record:branch")).toEqual(branch.requirements);
    expect(graphContents(remaining).items.has("record:another")).toBe(false);
    expect(collapse(remaining, "near", "down")).toBeUndefined();
  });

  it("rebuilds hidden dependents from the cached page without duplicating visible records", () => {
    const root = overview([
      dependent("near"),
      dependentWithSharedPrerequisites(),
      dependent("other"),
    ]);
    const hidden = hide(withDependents(root), "root");
    expect([...graphContents(hidden).items.keys()].sort()).toEqual([
      "record:near",
      "record:other",
      "record:root",
    ]);
    const expanded = expand(hidden, "root", "down", root);
    expect(graphContents(expanded).items.has("record:branch")).toBe(true);
    expect(graphContents(collapse(expanded, "root", "down")!).items.size).toBe(1);
  });

  it("removes a former Hide focus when it is connected only through the collapsed side", () => {
    const root = overview([dependent("doctor"), dependent("another")]);
    root.prerequisites = [requirement("earlier", "/earlier")];
    const focused = hide(withDependents(root), "doctor");
    const reopened = expand(focused, "root", "down", root);
    const collapsed = collapse(reopened, "root", "down")!;
    expect([...graphContents(collapsed).items.keys()]).toEqual(["record:root"]);
    const doctor = collapse(focused, "doctor", "up")!;
    expect([...graphContents(doctor).items.keys()]).toEqual(["record:doctor"]);
  });

  it("drops a detached cycle when the branch connecting it to the selection collapses", () => {
    const source = withDependents(overview([dependentWithSharedPrerequisites()]));
    const opened = expand(source, "near", "up", {
      ...overview(),
      prerequisites: [requirement("branch", "/branch")],
    });
    const collapsed = collapse(opened, "root", "down")!;
    expect([...graphContents(collapsed).items.keys()]).toEqual(["record:root"]);
    expect(collapsed.requirements.size).toBe(0);
  });

  it("rejects invalid witnesses and adds a valid relationship to an existing card", () => {
    const malformed = dependent("skipped");
    malformed.witnesses = [{ path: "/different", alternative: false }];
    const first = overview(["a", "b"].map(dependent));
    first.prerequisites = [requirement("elsewhere", "/earlier")];
    const graph = withDependents(first);
    const root = graphContents(graph).items.get("record:root")!;
    const duplicates = overview(["a", "b", "a"].map(dependent).concat(malformed));
    const following = overview([dependent("elsewhere")]);
    expect(expandGraphBranch(graph, root, [requiredBy(duplicates)])).toBeUndefined();
    const expanded = expand(graph, "root", "down", duplicates, following);
    expect(graphContents(expanded).items.size).toBe(graphContents(graph).items.size);
    expect([...graphContents(expanded).relations.values()]).toContainEqual(
      expect.objectContaining({ source: "record:root", target: "record:elsewhere" }),
    );
    expect(expandGraphBranch(expanded, root, [requiredBy(following)])).toBeUndefined();
  });

  it("draws one witnessed authored clause and locates it after another clause joins it", () => {
    const record = dependent("branch");
    const alternatives = group(
      "any_of",
      "/first",
      requirement("root", "/first/0"),
      requirement("other", "/first/1"),
    );
    const separate = requirement("independent", "/second");
    const third = requirement("last", "/third");
    record.requirements = [
      group("all_of", "/requirements", alternatives, separate, third),
    ];
    record.witnesses = [{ path: "/first/0", alternative: true }];
    const graph = start(overview(), "Root");
    const root = graphContents(graph).items.get("record:root")!;
    const [choice] = branchChoices(root, requiredBy(overview([record])));
    const first = addGraphChoices(graph, root, [choice])!;
    const firstCanvas = canvasProgression(graphContents(first));
    expect(firstCanvas.items.has("record:other")).toBe(true);
    expect(firstCanvas.items.has("record:independent")).toBe(false);
    const firstConnector = choiceConnector(choiceConnectors(firstCanvas), choice);
    expect(firstConnector).toBeDefined();

    const subject = firstCanvas.items.get("record:branch")!;
    const incoming = [
      ...branchChoices(subject, {
        kind: "prerequisites",
        prerequisites: record.requirements,
      }),
    ];
    expect(incoming.map(({ label }) => label)).toEqual([
      "Any of",
      "independent",
      "last",
    ]);
    const both = addGraphChoices(first, subject, [incoming[1]])!;
    const bothCanvas = canvasProgression(graphContents(both));
    expect(bothCanvas.items.has("record:independent")).toBe(true);
    expect(bothCanvas.items.has("record:last")).toBe(false);
    const all = addGraphChoices(both, subject, [incoming[2]])!;
    expect(all.requirements.get("record:branch")).toEqual(record.requirements);
    expect(choiceConnector(choiceConnectors(bothCanvas), choice)).toBe(firstConnector);
  });

  it("keeps the exact reverse witness inside ANY and shows the other requirement", () => {
    const branch = dependent("branch");
    branch.requirements = [
      group(
        "all_of",
        "/all",
        group(
          "any_of",
          "/any",
          requirement("root", "/root"),
          requirement("alternative", "/alternative"),
        ),
        requirement("other", "/other"),
      ),
    ];
    branch.witnesses = [{ path: "/root", alternative: true }];
    const graph = graphContents(withDependents(overview([branch])));
    const all = JSON.stringify(["record:branch", "/all"]);
    const any = JSON.stringify(["record:branch", "/any"]);
    expect([...graph.relations.values()]).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          source: "record:root",
          target: any,
          alternative: true,
        }),
        expect.objectContaining({
          source: "record:alternative",
          target: any,
          alternative: true,
        }),
        expect.objectContaining({ source: any, target: all, alternative: false }),
        expect.objectContaining({
          source: "record:other",
          target: all,
          alternative: false,
        }),
        expect.objectContaining({
          source: all,
          target: "record:branch",
          alternative: false,
        }),
      ]),
    );
    expect([...graph.relations.values()]).toHaveLength(5);
  });

  it("starts with prerequisites only and adds a complete direction across pages", () => {
    const first = overview(["a", "b", "c"].map(dependent));
    const second = overview(["b", "d", "e"].map(dependent));
    first.prerequisites = [requirement("e", "/earlier")];
    const initial = start(first, "Root");
    expect([...graphContents(initial).items.keys()]).toEqual([
      "record:root",
      "record:e",
    ]);
    const expanded = expand(initial, "root", "down", first, second);
    const { items, relations } = graphContents(expanded);
    expect([...items.keys()].sort()).toEqual(
      ["a", "b", "c", "d", "e", "root"].map((id) => `record:${id}`),
    );
    expect(
      [...relations.values()].filter(({ source }) => source === "record:root"),
    ).toHaveLength(5);
  });

  it("collapses an ALL made redundant by a visible chain and keeps the source requirements", () => {
    const source = sharedPrerequisites();
    const join = JSON.stringify(["record:branch", "/all"]);
    expect(canvasProgression(graphContents(source)).items.has(join)).toBe(true);
    const graph = graphContents(openNear(source, [requirement("root", "/medic")]));
    const canvas = canvasProgression(graph);
    expect(canvas.items.has(join)).toBe(false);
    expect([...canvas.relations.values()]).toEqual([
      expect.objectContaining({ source: "record:near", target: "record:branch" }),
      expect.objectContaining({ source: "record:root", target: "record:near" }),
    ]);
    expect(graph.items.has(join)).toBe(true);
    expect(
      [...graph.relations.values()].filter(({ target }) => target === join),
    ).toHaveLength(2);
  });

  it("lists authored inputs even when the canvas simplifies one line into an All group", () => {
    const model = startGraph(
      navigation("root"),
      [
        group(
          "all_of",
          "/all",
          requirement("base", "/base"),
          requirement("near", "/near"),
          requirement("separate", "/separate"),
        ),
      ],
      "Root",
    );
    const graph = graphContents(openNear(model, [requirement("base", "/near/base")]));
    const join = JSON.stringify(["record:root", "/all"]);
    const canvas = canvasProgression(graph);
    expect(canvas.items.has(join)).toBe(true);
    const [inputs] = inspectorGroups(
      join,
      "up",
      graph,
      [...canvas.relations.values()],
      [],
    );
    expect(inputs.title).toBe("All of");
    expect(inputs.rows).toEqual([
      expect.objectContaining({
        item: expect.objectContaining({ label: "base" }),
        connector: undefined,
      }),
      expect.objectContaining({
        item: expect.objectContaining({ label: "near" }),
        connector: expect.any(String),
      }),
      expect.objectContaining({
        item: expect.objectContaining({ label: "separate" }),
        connector: expect.any(String),
      }),
    ]);
  });

  it("keeps repeated authored clauses distinct from unavailable text and missing links", () => {
    const text = {
      body: { kind: "authored_text" },
      label: "Animal Companion",
    } satisfies Omit<ProgressionRequirementView, "path">;
    const graph = graphContents(
      startGraph(
        navigation("root"),
        [
          { ...text, path: "/0" },
          { ...text, path: "/1" },
          {
            ...text,
            path: "/2",
            body: { kind: "unavailable" },
            label: "Reference unavailable",
          },
          { ...requirement("lost", "/3"), navigation: undefined },
        ],
        "Root",
      ),
    );
    const cards = [...graph.items.values()].filter((item) => item.kind !== "record");
    expect(cards.map((item) => item.kind)).toEqual([
      "authored_text",
      "authored_text",
      "unavailable",
      "unavailable",
    ]);
    expect(cards.every((item) => !item.navigation && !item.subjectKey)).toBe(true);
    expect(graph.relations.size).toBe(4);
  });

  it("lists the independent prerequisite inputs without a separate conjunction row", () => {
    const prerequisites = [
      group(
        "all_of",
        "/requirements",
        requirement("base", "/requirements/0/expression"),
        requirement("near", "/requirements/1/expression"),
      ),
    ];
    const model = startGraph(navigation("root"), prerequisites, "Root");
    const graph = graphContents(model);
    const subject = graph.items.get("record:root")!;
    const inspected = [
      ...branchChoices(subject, { kind: "prerequisites", prerequisites }),
    ];
    const painted = [...graph.relations.values()];
    const connectors = choiceConnectors(graph);

    for (const choices of [[], inspected]) {
      const [group] = inspectorGroups(
        "record:root",
        "up",
        graph,
        painted,
        choices.map((choice) => ({
          choice,
          connector: choiceConnector(connectors, choice),
        })),
      );
      expect(group.title).toBe("Prerequisites");
      expect(
        group.rows.map((row) => ("choice" in row ? row.choice.label : row.item.label)),
      ).toEqual(["base", "near"]);
    }
  });

  it("starts with the supported proficiency chain, keeps each real occurrence and restores the group after a cut", () => {
    const trained: ProgressionRequirementView = {
      body: {
        kind: "proficiency",
        subject: { kind: "skill", name: "Medicine" },
        minimum: "trained",
        rank_label: "Trained",
      },
      path: "/first",
      label: "Trained in Medicine",
      shareable: true,
      subject_key: "medicine-trained",
    };
    const battle = {
      ...requirement("battle", "/second"),
      shareable: true,
      has_prerequisites: true,
    };
    const tree = [group("all_of", "/requirements", trained, battle)];
    const starter = startGraph(navigation("medic"), tree, "Medic");
    const child = { ...trained, path: "/battle-training" };
    const seed = (prerequisites: ProgressionRequirementView[]) =>
      seedPrerequisiteChains(starter, tree, [{ record_key: "battle", prerequisites }]);
    for (const other of [
      [{ ...child, shareable: false }],
      [{ ...child, subject_key: "medicine-expert" }],
      [group("any_of", "/alt", child, requirement("other", "/other"))],
      [group("all_of", "/requirements", child, requirement("other", "/other"))],
      [battle],
    ])
      expect(seed(other).requirements.size).toBe(1);
    const model = seed([child]);
    const full = graphContents(model);
    const canvas = canvasProgression(full);
    const training = "requirement:medicine-trained";
    expect([...canvas.items.keys()].sort()).toEqual([
      "record:battle",
      "record:medic",
      training,
    ]);
    const connectors = choiceConnectors(canvas);
    const first = witnessId("record:medic", trained.path);
    const second = witnessId("record:medic", battle.path);
    const third = witnessId("record:battle", child.path);
    const singleUse = cutGraph(model, { uses: [third] })!;
    expect(graphContents(singleUse).items.has(training)).toBe(true);
    const withoutTraining = cutGraph(model, { node: training })!;
    expect(graphContents(withoutTraining).items.has(training)).toBe(false);
    expect(graphContents(withoutTraining).items.has("record:battle")).toBe(true);
    expect(new Set(withoutTraining.hidden?.keys())).toEqual(new Set([first, third]));
    expect(connectors.has(first)).toBe(false);
    expect(canvas.indirect?.get(first)).toBe("battle");
    expect(canvas.relations.get(connectors.get(second)!)).toMatchObject({
      source: "record:battle",
      target: "record:medic",
      witnesses: [{ id: second, clause: battle }],
    });
    expect(canvas.relations.get(connectors.get(third)!)).toMatchObject({
      source: training,
      target: "record:battle",
      witnesses: [{ id: third, clause: child }],
    });
    const selected = canvas.items.get("record:medic")!;
    const [choice] = branchChoices(selected, {
      kind: "prerequisites",
      prerequisites: tree,
    });
    const pinned = addGraphChoices(model, selected, [choice])!;
    const direct = canvasProgression(graphContents(pinned));
    expect(choiceConnectors(direct).has(first)).toBe(true);
    expect(direct.indirect?.get(first)).toBe("battle");
    const cut = collapseGraphBranch(model, "record:battle", "up", full, canvas)!;
    const restored = canvasProgression(graphContents(cut));
    expect(choiceConnectors(restored).has(first)).toBe(true);
    expect(choiceConnectors(restored).has(third)).toBe(false);
    const source = restored.items.get(training)!;
    const reverse = requiredBy(
      overview([
        {
          ...dependent("battle"),
          requirements: [{ ...child, shareable: undefined }],
          witnesses: [{ path: child.path, alternative: false }],
        },
      ]),
    );
    const redraw = (proof: ProgressionRequirementView) => {
      const choices = branchChoices(source, reverse, (owner) =>
        owner === "battle" ? [proof] : undefined,
      );
      return canvasProgression(graphContents(addGraphChoices(cut, source, choices)!));
    };
    expect(redraw(child).relations).toEqual(canvas.relations);
    expect(redraw(child).indirect?.get(first)).toBe("battle");
    for (const other of [
      { ...child, subject_key: "medicine-expert" },
      { ...child, path: "/wrong" },
    ]) {
      expect(choiceConnectors(redraw(other)).has(first)).toBe(true);
    }
    expect([...restored.items.values()].some((item) => item.kind === "all_of")).toBe(
      true,
    );
  });

  it("does not seed a cycle between sibling prerequisites", () => {
    const a = { ...requirement("a", "/a"), shareable: true, has_prerequisites: true };
    const b = { ...requirement("b", "/b"), shareable: true, has_prerequisites: true };
    const tree = [group("all_of", "/requirements", a, b)];
    const seeded = seedPrerequisiteChains(
      startGraph(navigation("owner"), tree, "Owner"),
      tree,
      [
        { record_key: "a", prerequisites: [b] },
        { record_key: "b", prerequisites: [a] },
      ],
    );
    expect([...seeded.requirements.keys()]).toEqual(["record:owner"]);
  });

  it("keeps the pruned conjunction child available to show and follows the retained connection", () => {
    const prerequisites = [
      group(
        "all_of",
        "/requirements",
        requirement("base", "/base"),
        requirement("near", "/near"),
      ),
    ];
    const model = startGraph(navigation("root"), prerequisites, "Root");
    const contents = graphContents(
      openNear(model, [requirement("base", "/near/base")]),
    );
    const painted = canvasProgression(contents);
    const selected = painted.items.get("record:root")!;
    const connectors = choiceConnectors(painted);
    const inspected = [
      ...branchChoices(selected, { kind: "prerequisites", prerequisites }),
    ];
    const [prerequisiteGroup] = inspectorGroups(
      "record:root",
      "up",
      contents,
      [...painted.relations.values()],
      inspected.map((choice) => ({
        choice,
        connector: choiceConnector(connectors, choice),
      })),
    );
    const retained = [...painted.relations.values()].find(
      ({ source, target }) => source === "record:near" && target === "record:root",
    );
    expect(retained).toBeDefined();
    expect(prerequisiteGroup.rows).toMatchObject([
      { choice: { kind: "prerequisite", label: "base" }, connector: undefined },
      {
        choice: { kind: "prerequisite", label: "near" },
        connector: retained?.id,
      },
    ]);
  });

  it("keeps an explicit requirement when the other input reaches it through an alternative", () => {
    const graph = graphContents(
      openNear(sharedPrerequisites(), [
        group(
          "any_of",
          "/any",
          requirement("root", "/medic"),
          requirement("other", "/other"),
        ),
      ]),
    );
    expect(canvasProgression(graph).relations).toEqual(graph.relations);
  });

  it("keeps separate sources and qualifications even on the same record card", () => {
    const base = requirement("root", "/medic");
    for (const other of [
      { ...base, navigation: { ...navigation("root"), field: "description" } },
      { ...base, link_suffix: " at level 2" },
      {
        ...base,
        body: {
          kind: "record",
          record_key: "root",
          qualification: "qualified_identity",
        } as const,
      },
    ]) {
      const graph = graphContents(openNear(sharedPrerequisites(), [other]));
      expect(canvasProgression(graph).relations).toEqual(graph.relations);
    }
  });

  it("keeps both inputs when the prerequisites refer to each other", () => {
    const source = withDependents({
      ...overview([dependentWithSharedPrerequisites()]),
      prerequisites: [requirement("near", "/near")],
    });
    const graph = graphContents(openNear(source, [requirement("root", "/medic")]));
    expect(canvasProgression(graph).relations).toEqual(graph.relations);
  });

  it("retains a prerequisite shared by records in a cycle", () => {
    const graph = graphContents(
      openNear(sharedPrerequisites(), [
        group(
          "all_of",
          "/all",
          requirement("root", "/root"),
          requirement("branch", "/branch"),
        ),
      ]),
    );
    expect(canvasProgression(graph).relations).toEqual(graph.relations);
  });
});

function sharedPrerequisites() {
  return withDependents(overview([dependentWithSharedPrerequisites()]));
}

function openNear(graph: GraphModel, prerequisites: ProgressionRequirementView[]) {
  return expand(graph, "near", "up", { ...overview(), prerequisites });
}

function dependentWithSharedPrerequisites() {
  const branch = dependent("branch");
  branch.requirements = [
    group("all_of", "/all", requirement("root", "/root"), requirement("near", "/near")),
  ];
  return branch;
}

function addBranch(graph: GraphContents) {
  const next = structuredClone(graph);
  next.items.set("record:new", {
    kind: "record",
    label: "New",
    navigation: navigation("new"),
  });
  next.relations.set("root-to-new", {
    id: "root-to-new",
    source: "record:root",
    target: "record:new",
    alternative: false,
  });
  return next;
}

function coordinates(layout: GraphLayout) {
  return Object.fromEntries(layout.nodes.map(({ id, position }) => [id, position]));
}

function fixtureSize(kind: string) {
  return kind === "all_of" || kind === "any_of"
    ? { width: 58, height: 26 }
    : { width: 158, height: 58 };
}

function fixtureLayout(
  graph: GraphContents,
  previous: GraphLayout,
  anchor = "record:root",
  change: LayoutChange = "down",
) {
  return layoutProgression(
    graph,
    new Map([...graph.items].map(([id, item]) => [id, fixtureSize(item.kind)])),
    previous,
    anchor,
    change,
  );
}

function placedGraph(
  graph: GraphContents,
  positions: Record<string, GraphPoint>,
): GraphLayout {
  return {
    nodes: [...graph.items].map(([id, data]) => ({
      id,
      data,
      ariaLabel: data.label,
      position: positions[id],
      size: fixtureSize(data.kind),
    })),
    edges: [],
  };
}

describe("Progression graph layout", () => {
  it("keeps the expanded card centered when its dimensions change", async () => {
    const graph = graphContents(start(overview(), "Root"));
    const baseSize = fixtureSize("record");
    const sizes = new Map([["record:root", baseSize]]);
    const layout = await layoutProgression(graph, sizes);
    const { x, y } = coordinates(layout)["record:root"];
    const size = { width: 178, height: 66 };
    sizes.set("record:root", size);
    sizes.set("record:new", { width: 128, height: 36 });
    const result = await layoutProgression(
      addBranch(graph),
      sizes,
      layout,
      "record:root",
    );
    expect(result.nodes.find(({ id }) => id === "record:root")).toMatchObject({
      position: { x: x - 10, y: y - 4 },
      size,
    });
  });

  it("keeps detouring and direct inputs separate at a shared join", async () => {
    const graph = graphContents(sharedPrerequisites());
    const join = JSON.stringify(["record:branch", "/all"]);
    const positions = new Map([
      ["record:root", { x: 52, y: 168 }],
      ["record:near", { x: 12, y: 262 }],
      [join, { x: -8, y: 356 }],
      ["record:branch", { x: -158, y: 418 }],
    ]);
    const elk = vi.spyOn(ELK.prototype, "layout").mockResolvedValueOnce({
      id: "progression",
      children: [...positions].map(([id, position]) => ({ id, ...position })),
    });
    const { edges } = await layoutProgression(
      graph,
      new Map([...graph.items].map(([id, data]) => [id, fixtureSize(data.kind)])),
    ).finally(() => elk.mockRestore());
    const detour = edges.find(
      ({ source, target }) => source === "record:root" && target === join,
    );
    const direct = edges.find(
      ({ source, target }) => source === "record:near" && target === join,
    );
    expect(detour?.targetHandle).toBe("up");
    expect(direct?.targetHandle).toBe("up");
    expect(detour?.data?.route?.slice(-1)[0].x).toBeLessThan(
      direct?.data?.route?.slice(-1)[0].x ?? Number.NaN,
    );
  });

  it.each(["hide", "reflow"] as const)(
    "lays out the full graph for %s regardless of previous positions or order",
    async (change) => {
      const graph = graphContents(sharedPrerequisites());
      const expanded = addBranch(graph);
      const previous = await layoutProgression(
        graph,
        new Map([...graph.items].map(([id, data]) => [id, fixtureSize(data.kind)])),
      );
      const history = {
        ...previous,
        nodes: previous.nodes.map((node, index) => ({
          ...node,
          position: { x: 200 * (index + 1), y: 150 * (index + 1) },
        })),
      };
      const reordered = {
        items: new Map([...expanded.items].reverse()),
        relations: new Map([...expanded.relations].reverse()),
      };
      const anchor = "record:near";
      const fromFirst = await fixtureLayout(expanded, previous, anchor, change);
      const fromSecond = await fixtureLayout(reordered, history, anchor, change);
      expect(coordinates(fromFirst)[anchor]).toEqual(coordinates(previous)[anchor]);
      expect(coordinates(fromSecond)[anchor]).toEqual(coordinates(history)[anchor]);
      const relative = (layout: GraphLayout) => {
        const { x, y } = coordinates(layout)[anchor];
        return Object.fromEntries(
          layout.nodes.map(({ id, position }) => [
            id,
            { x: position.x - x, y: position.y - y },
          ]),
        );
      };
      expect(relative(fromFirst)).toEqual(relative(fromSecond));
    },
  );

  it.each([false, true])(
    "only compacts when collapsing leaves an interior gap (%s)",
    async (interior) => {
      const graph = withDependents(
        overview([dependentWithSharedPrerequisites(), dependent("down-only")]),
      );
      const before = canvasProgression(graphContents(graph));
      const retained = {
        items: new Map([...before.items].filter(([id]) => id !== "record:down-only")),
        relations: new Map(
          [...before.relations].filter(
            ([, edge]) => edge.target !== "record:down-only",
          ),
        ),
      };
      const join = JSON.stringify(["record:branch", "/all"]);
      const prior = placedGraph(before, {
        "record:root": { x: 0, y: 0 },
        "record:near": { x: 190, y: 0 },
        [join]: { x: 50, y: 310 },
        "record:branch": { x: 0, y: 376 },
        "record:down-only": { x: interior ? 0 : 420, y: 140 },
      });
      const result = await fixtureLayout(retained, prior, "record:root", "collapse");
      const resultBoxes = coordinates(result);
      expect(resultBoxes["record:root"]).toEqual({ x: 0, y: 0 });
      if (interior) {
        expect(resultBoxes[join].y).toBeLessThanOrEqual(310 - 58);
      } else {
        const expected = coordinates(prior);
        delete expected["record:down-only"];
        expect(resultBoxes).toEqual(expected);
      }
    },
  );

  it("adds a branch in open space without moving previously placed cards", async () => {
    const graph = graphContents(withDependents(overview([dependent("side")])));
    const previous = placedGraph(graph, {
      "record:root": { x: 0, y: 0 },
      "record:side": { x: -350, y: 94 },
    });
    const result = await fixtureLayout(addBranch(graph), previous);
    expect(coordinates(result)).toMatchObject(coordinates(previous));
    expect(coordinates(result)["record:new"]).toEqual({ x: 0, y: 94 });
  });

  it("uses full reflow when the anchored neighborhood still collides with a fixed card", async () => {
    const source = withDependents(
      overview([
        dependent("blocker"),
        dependent("lower"),
        dependent("lower2"),
        dependent("lower3"),
      ]),
    );
    const blocker = dependent("middle");
    blocker.requirements = [requirement("blocker", "/root")];
    const middle = dependent("far");
    middle.requirements = [requirement("middle", "/root")];
    const graph = graphContents(
      expand(
        expand(source, "blocker", "down", overview([blocker])),
        "middle",
        "down",
        overview([middle]),
      ),
    );
    const previous = placedGraph(graph, {
      "record:root": { x: 0, y: 0 },
      "record:blocker": { x: 0, y: 94 },
      "record:lower": { x: 0, y: 188 },
      "record:lower2": { x: 0, y: 282 },
      "record:lower3": { x: 0, y: 376 },
      "record:middle": { x: 400, y: 94 },
      "record:far": { x: 400, y: 188 },
    });
    const positions = {
      "record:root": { x: 0, y: 0 },
      "record:new": { x: 0, y: 94 },
      "record:blocker": { x: 0, y: 188 },
      "record:lower": { x: 0, y: 282 },
      "record:lower2": { x: 0, y: 376 },
      "record:lower3": { x: 0, y: 470 },
      "record:middle": { x: 400, y: 188 },
      "record:far": { x: 400, y: 282 },
    };
    const elk = vi.spyOn(ELK.prototype, "layout").mockImplementation(async (input) => {
      const graph = input as { id: string; children: { id: keyof typeof positions }[] };
      return {
        ...graph,
        children: graph.children.map((node) => ({ ...node, ...positions[node.id] })),
      };
    });
    const result = await fixtureLayout(addBranch(graph), previous).finally(() =>
      elk.mockRestore(),
    );
    expect(coordinates(result)).toEqual(positions);
  });

  it("keeps the same geometry when the visible graph is unchanged", async () => {
    const graph = canvasProgression(graphContents(sharedPrerequisites()));
    const sizes = new Map(
      [...graph.items].map(([id, item]) => [id, fixtureSize(item.kind)]),
    );
    const before = await layoutProgression(graph, sizes);
    const after = await layoutProgression(graph, sizes, before, "record:root");
    expect(coordinates(after)).toEqual(coordinates(before));
  });
});

describe("qualified graph visits", () => {
  const muse = { kind: "choice" as const, key: "muse" };
  function candidates(scope: string, count: number): GraphBranchPage {
    const to = "classfeatures:Enigma";
    return {
      kind: "graph",
      subject: muse,
      offset: 0,
      direction: "outgoing",
      page: {
        links: [],
        dependents: [],
        decisions: {
          direct_options: {
            entries: [
              {
                id: scope,
                title: "Enigma",
                context: [],
                navigation: navigation(to),
                actions: [
                  {
                    subject: { kind: "record", record_key: to },
                    visit_scope: scope,
                    witness: "pick:" + scope,
                    title: "Enigma",
                    option_count: count,
                    role: "decision",
                  },
                ],
                option_count: count,
                requirements: { kind: "included", tree: [], witnesses: [] },
                routes: [
                  {
                    ...offer("pick:" + scope, scope, to),
                    mechanism: { kind: "build_choice", choice: "muse", picks: 1 },
                  },
                ],
              },
            ],
          },
        },
      },
    };
  }
  it.each([true, false])(
    "retains both Enigma occurrences, collapses one and restores its own count (reduced first %s)",
    (reducedFirst) => {
      const root = startGraph(navigation("root"), [], "Source");
      const item = root.nodes.get(root.anchor)!;
      const sources: GraphBranchPage = {
        kind: "graph",
        subject: { kind: "record", record_key: "root" },
        direction: "outgoing",
        offset: 0,
        page: {
          links: [],
          dependents: [],
          decisions: {
            choices: ["Bard", "Bard Dedication"].map((scope) => ({
              subject: muse,
              visit_scope: scope,
              role: "decision",
              title: "Choose a muse",
              witness: "muse",
              option_count: 6,
            })),
          },
        },
      };
      const choices = [...branchChoices(item, sources)];
      if (reducedFirst) choices.reverse();
      let graph = addGraphChoices(root, item, choices)!;
      const draws = choices.map(({ item }) => {
        const source = item.target?.visit_scope;
        if (!source) throw new Error("Missing source scope");
        const count = source === "Bard" ? 7 : 8;
        const [choice] = branchChoices(item, candidates(source, count));
        graph = addGraphChoices(graph, item, [choice])!;
        return { item, choice, count };
      });
      const [left, right] = draws;
      const first = graphItemId(left.choice.item)!;
      const second = graphItemId(right.choice.item)!;
      expect(first).not.toBe(second);
      const contents = graphContents(graph);
      expect(contents.items.get(first)?.optionCount).toBe(left.count);
      expect(contents.items.get(second)?.optionCount).toBe(right.count);
      expect(contents.relations.size).toBe(4);
      const smaller = collapseGraphBranch(
        graph,
        graphItemId(left.item)!,
        "down",
        contents,
        canvasProgression(contents),
        [left.choice],
      )!;
      expect(graphContents(smaller).items.has(first)).toBe(false);
      expect(graphContents(smaller).items.get(second)?.optionCount).toBe(right.count);
      expect(
        graphContents(addGraphChoices(smaller, left.item, [left.choice])!).items.get(
          first,
        )?.optionCount,
      ).toBe(left.count);
    },
  );

  it("follows a drawn source while retaining the reverse link's member constraint", () => {
    const target = { ...muse, visit_scope: "Bard" };
    const graph = startGraphForItem({
      kind: "condition",
      label: "Choose a muse",
      target,
    });
    const choice = graph.nodes.get(graph.anchor)!;
    const [member] = branchChoices(choice, candidates("Bard", 7));
    const drawn = graphContents(addGraphChoices(graph, choice, [member])!);
    const [reverse] = branchChoices(drawn.items.get(graphItemId(member.item)!)!, {
      kind: "graph",
      direction: "incoming",
      offset: 0,
      subject: { kind: "record", record_key: "classfeatures:Enigma" },
      page: {
        links: [],
        dependents: [],
        decisions: {
          choices: [
            {
              role: "decision",
              witness: "pick:Bard",
              title: "Choose a muse",
              subject: muse,
              visit_scope: "Bard with Enigma",
              qualifications: ["Select Enigma."],
            },
          ],
        },
      },
    });
    expect(graphItemId(reverse.item)).toBe(subjectId(target));
    expect(reverse.item.linkTarget?.visit_scope).toBe("Bard with Enigma");
    expect(choiceConnector(choiceConnectors(drawn), reverse)).toBeTruthy();
  });

  it("uses the same authored prerequisite in both directions for a shared pool member card", () => {
    const leaf = requirement("parry", "/parry");
    const model = startGraph(navigation("riposte"), [leaf], "Riposte");
    const contents = graphContents(model);
    const parry = {
      ...contents.items.get("record:parry")!,
      displayKey: "record:parry",
      target: { kind: "record" as const, record_key: "parry", visit_scope: "duelist" },
    };
    const [dependent] = branchChoices(parry, {
      kind: "required_by",
      page: {
        entries: [
          {
            navigation: navigation("riposte"),
            title: "Riposte",
            requirements: [leaf],
            witnesses: [{ path: leaf.path, alternative: false }],
          },
        ],
      },
    });
    expect(choiceConnector(choiceConnectors(contents), dependent)).toBeDefined();
    const reverse = addGraphChoices(startGraphForItem(parry), parry, [dependent])!;
    const [prerequisite] = branchChoices(model.nodes.get(model.anchor)!, {
      kind: "prerequisites",
      prerequisites: [leaf],
    });
    expect(
      choiceConnector(choiceConnectors(graphContents(reverse)), prerequisite),
    ).toBeDefined();
  });

  it.each([
    [false, false],
    [true, false],
    [false, true],
    [true, true],
  ])(
    "draws a shared dependent independently (general first %s, reference %s)",
    (generalFirst, reference) => {
      const root = startGraph(navigation("muse"), [], "Enigma", 1, undefined, {
        target: { kind: "record", record_key: "muse", visit_scope: "dedication" },
      });
      const scoped = root.nodes.get(root.anchor)!;
      const general = { ...scoped, target: undefined };
      const loreRequirement: ProgressionRequirementView = {
        ...requirement("muse", "/lore-muse"),
        body: { kind: "authored_text" },
        subject_key: "selected-muse",
      };
      const [lore] = branchChoices(scoped, {
        kind: "required_by",
        page: {
          entries: [
            {
              navigation: navigation("lore"),
              title: "Bardic Lore",
              requirements: [loreRequirement],
              witnesses: [{ path: loreRequirement.path, alternative: false }],
            },
          ],
        },
      });
      const grant: GraphChoice = {
        kind: "access",
        id: "grant",
        label: "Enigma",
        item: general,
        source: graphItemId(general)!,
        target: graphItemId(lore.item)!,
        route: offer("grant", "muse", "lore"),
      };
      const graph = addGraphChoices(addGraphChoices(root, scoped, [lore])!, lore.item, [
        grant,
      ])!;
      const leaf = requirement("muse", "/muse");
      if (reference) {
        leaf.body = { kind: "authored_text" };
        leaf.subject_key = "selected-muse";
      }
      const response: GraphBranchPage = {
        kind: "required_by",
        page: {
          entries: [
            {
              navigation: navigation("later"),
              title: "Ritual Researcher",
              requirements: [leaf],
              witnesses: [{ path: leaf.path, alternative: false }],
            },
          ],
        },
      };
      const [a, b] = generalFirst ? [general, scoped] : [scoped, general];
      const [first] = branchChoices(a, response);
      const [second] = branchChoices(b, response);
      const drawn = (model: GraphModel) => {
        const connectors = choiceConnectors(graphContents(model));
        return [first, second].map((choice) => !!choiceConnector(connectors, choice));
      };
      const one = addGraphChoices(graph, a, [first])!;
      expect(drawn(one)).toEqual([true, false]);
      const both = addGraphChoices(one, b, [second])!;
      expect(drawn(both)).toEqual([true, true]);
      expect(drawn(one)).toEqual([true, false]);
      const contents = graphContents(both);
      for (const [item, choice, other] of [
        [a, first, second],
        [b, second, first],
      ] as const) {
        const shared = [...contents.relations.values()]
          .filter((edge) => edge.source === graphItemId(item))
          .flatMap((edge) => sharedReferenceChoices(both, contents, edge));
        expect(shared.map((c) => c.label)).toEqual(
          reference ? ["Ritual Researcher"] : [],
        );
        const pruned = collapseGraphBranch(
          both,
          graphItemId(item)!,
          "down",
          contents,
          canvasProgression(contents),
          reference ? shared : [choice],
        )!;
        const connectors = choiceConnectors(graphContents(pruned));
        expect(choiceConnector(connectors, choice)).toBeUndefined();
        expect(choiceConnector(connectors, other)).toBeTruthy();
        expect(drawn(addGraphChoices(pruned, item, [choice])!)).toEqual([true, true]);
      }
    },
  );

  it("keeps earlier cantrip draws separate when the dedication answer changes", () => {
    const node = (record_key: string) => ({
      subject: { kind: "record" as const, record_key },
      label: record_key,
      navigation: navigation(record_key),
    });
    const psi = node("Psi Development");
    const mind = node("The Tangible Dream");
    const graph = startGraph(psi.navigation, [], psi.label, undefined, undefined, {
      optionCount: 18,
    });
    const item = graph.nodes.get(graph.anchor)!;
    const owner = (visit_scope: string) => ({ ...psi.subject, visit_scope });
    const cantrip = (label: string, spell: string) =>
      [
        ...branchChoices(
          item,
          {
            kind: "graph",
            subject: psi.subject,
            direction: "outgoing",
            offset: 0,
            page: {
              links: [],
              dependents: [],
              contributions: [
                {
                  neighbor: node(spell),
                  route: offer(spell, psi.label, spell),
                  contribution: {
                    decision_field: "/fields/psi",
                    decision_id: "psi",
                    group_id: "dream",
                    input: mind,
                    provider: psi,
                    picks: 1,
                    role: "offers",
                    instruction: "Choose one",
                    junction: "Cantrip",
                    input_label: "Mind",
                    input_condition: "Selected mind",
                    guidance: "Other cantrip",
                  },
                },
              ],
            },
          },
          undefined,
          { owner: owner(label), label },
        ),
      ][0];

    const shield = cantrip(mind.label, "Shield");
    const afterShield = mind.label + " · Shield";
    const afterFigment = mind.label + " · Figment";
    const first = cantrip(afterShield, "Imaginary Weapon");
    const second = cantrip(afterFigment, "Imaginary Weapon");
    const original = addGraphChoices(graph, item, [shield])!;
    const offered = new Map(
      [first, cantrip(afterShield, "Figment")].map((choice) => [choice.id, choice]),
    );
    retainContributions(
      graphContents(original),
      graph.anchor,
      "down",
      offered,
      subjectId(owner(afterShield)),
    );
    expect([...offered.values()].map((c) => c.label)).toEqual([
      "Imaginary Weapon",
      "Figment",
    ]);

    const model = addGraphChoices(original, item, [first, second])!;
    const contents = graphContents(model);
    expect(contents.items.get(graph.anchor)?.optionCount).toBe(18);
    expect([...contents.items.values()].filter((item) => item.decision)).toHaveLength(
      3,
    );
    const connectors = choiceConnectors(contents);
    const paths = [first, second].map((choice) =>
      contents.relations.get(choiceConnector(connectors, choice)!)!,
    );
    expect(paths[0].id).not.toBe(paths[1].id);
    expect(paths.map((edge) => edge.access?.[0].path?.label)).toEqual([
      afterShield,
      afterFigment,
    ]);
    const reverse = new Map<string, GraphChoice>();
    retainContributions(contents, "record:Imaginary Weapon", "up", reverse);
    expect(
      contributionSections({
        kind: "contributes_to",
        title: "Contributes to",
        key: "awards",
        rows: [...reverse.values()].map((choice) => ({ choice })),
      }).map(({ rows }) => rows.length),
    ).toEqual([1, 1]);
    expect([...reverse.values()].map((choice) => choice.item.linkTarget)).toEqual([
      owner(afterShield),
      owner(afterFigment),
    ]);

    const cut = collapseGraphBranch(
      model,
      graph.anchor,
      "down",
      contents,
      canvasProgression(contents),
      [first],
    )!;
    const retained = graphContents(cut);
    const remaining = choiceConnectors(retained);
    expect(choiceConnector(remaining, first)).toBeUndefined();
    expect(choiceConnector(remaining, second)).toBeTruthy();
    expect(choiceConnector(remaining, shield)).toBeTruthy();
    expect(retained.items.get("record:Imaginary Weapon")?.visitLabel).toBe(
      afterFigment,
    );
  });

  it("uses the drawn mind as a joint input and keeps the other path when removed", () => {
    const node = (record_key: string) => ({
      subject: { kind: "record" as const, record_key },
      label: record_key,
      navigation: navigation(record_key),
    });
    const graph = startGraph(navigation("mind"), [], "Mind", 1, undefined, {
      target: { ...node("mind").subject, visit_scope: "psychic" },
      optionCount: 3,
    });
    const scoped = graph.nodes.get(graph.anchor)!;
    const general = { ...scoped, target: undefined };
    const response: GraphBranchPage = {
      kind: "graph",
      subject: node("mind").subject,
      direction: "outgoing",
      offset: 0,
      page: {
        links: [],
        dependents: [],
        contributions: [
          {
            neighbor: node("spell"),
            route: offer("spell", "feat", "spell"),
            contribution: {
              decision_field: "/fields/psi",
              decision_id: "psi",
              group_id: "dream",
              input: node("mind"),
              provider: { ...node("feat"), option_count: 18 },
              picks: 1,
              role: "offers",
              instruction: "Choose one",
              junction: "Cantrip",
              input_label: "Mind",
              input_condition: "Selected mind",
              guidance: "Other cantrip",
            },
          },
        ],
      },
    };
    const [throughClass] = branchChoices(scoped, response);
    const [ordinary] = branchChoices(general, response);
    const one = addGraphChoices(graph, scoped, [throughClass])!;
    const drawn = graphContents(one);
    expect(drawn.items.has("record:mind")).toBe(false);
    expect(drawn.items.get(graph.anchor)?.optionCount).toBe(3);
    expect(drawn.items.get("record:feat")?.optionCount).toBe(18);
    expect(choiceConnector(choiceConnectors(drawn), throughClass)).toBeTruthy();
    expect(choiceConnector(choiceConnectors(drawn), ordinary)).toBeUndefined();
    const reverse = (contents: GraphContents) => {
      const links = response.page.contributions!.map((link) => ({
        ...link,
        neighbor: node("feat"),
      }));
      const spell = contents.items.get("record:spell")!;
      const candidates = [
        ...branchChoices(spell, {
          ...response,
          subject: node("spell").subject,
          direction: "incoming",
          page: { links, dependents: [] },
        }),
      ];
      const choices = new Map(candidates.map((choice) => [choice.id, choice]));
      retainContributions(contents, "record:spell", "up", choices);
      const connectors = choiceConnectors(contents);
      return sectionOptions(
        [...choices.values()].map((choice) => ({
          choice,
          connector: choiceConnector(connectors, choice),
        })),
        "up",
      );
    };
    expect(reverse(drawn)).toMatchObject({
      total: 1,
      shown: 1,
      choices: [{ id: throughClass.id }],
    });
    const both = addGraphChoices(one, general, [ordinary])!;
    const contents = graphContents(both);
    const decisions = [...contents.items.values()].filter((item) => item.decision);
    expect(decisions).toHaveLength(2);
    const comparison = reverse(contents);
    expect(comparison).toMatchObject({ total: 2, shown: 2 });
    const inputs = contributionSections({
      kind: "contributes_to",
      title: "Contributes to",
      key: "awards",
      rows: comparison.display,
    });
    expect(inputs.map(({ rows }) => rows.length)).toEqual([1, 1]);
    const remaining = collapseGraphBranch(
      both,
      "record:spell",
      "up",
      contents,
      canvasProgression(contents),
      [throughClass],
    )!;
    const shown = choiceConnectors(graphContents(remaining));
    expect(choiceConnector(shown, ordinary)).toBeTruthy();
    expect(choiceConnector(shown, throughClass)).toBeUndefined();
  });

  it("keeps a scoped record reference separate from the witnessed condition", () => {
    const root = startGraph(navigation("muse"), [], "Enigma", 1, undefined, {
      target: { kind: "record", record_key: "muse", visit_scope: "dedication" },
    });
    const enigma = root.nodes.get(root.anchor)!;
    const condition: ProgressionRequirementView = {
      ...requirement("muse", "/muse"),
      body: { kind: "authored_text" },
      subject_key: "selected-muse",
    };
    const [choice] = branchChoices(enigma, {
      kind: "required_by",
      page: {
        entries: [
          {
            navigation: navigation("later"),
            title: "Later",
            requirements: [condition],
            witnesses: [{ path: condition.path, alternative: false }],
          },
        ],
      },
    });
    const reference: GraphChoice = {
      id: "reference",
      kind: "access",
      source: root.anchor,
      target: "requirement:selected-muse",
      label: "Selected muse",
      item: {
        kind: "authored_text",
        label: "Selected muse",
        subjectKey: "selected-muse",
      },
      route: {
        kind: "reference",
        id: "reference",
        label: "References",
        level: null,
        evidence: null,
      },
    };
    const referenced = addGraphChoices(root, enigma, [reference])!;
    expect(
      choiceConnector(choiceConnectors(graphContents(referenced)), choice),
    ).toBeUndefined();
    const contents = graphContents(addGraphChoices(referenced, enigma, [choice])!);
    expect(choiceConnector(choiceConnectors(contents), choice)).toBeTruthy();
    const edges = [...contents.relations.values()];
    expect(edges).toContainEqual(
      expect.objectContaining({
        source: root.anchor,
        target: "requirement:selected-muse",
        reference: true,
      }),
    );
    expect(edges).toContainEqual(
      expect.objectContaining({
        source: "requirement:selected-muse",
        target: "record:later",
      }),
    );
    expect(contents.items.has("record:muse")).toBe(false);
  });
});

describe("qualified offers on a shared drawing", () => {
  const source = { kind: "record" as const, record_key: "ambition" };
  const pool = {
    kind: "pool" as const,
    key: "wizard-feats",
    visit_scope: "via-ambition",
  };
  const owner = {
    kind: "record" as const,
    label: "Natural Ambition",
    target: source,
    navigation: navigation("ambition"),
    optionCount: 212,
  };
  const target = { kind: "record" as const, record_key: "reach" };
  const option = (witness: string) => ({
    id: "member",
    title: "Reach Spell",
    navigation: navigation("reach"),
    context: [],
    requirements: { kind: "included" as const, tree: [], witnesses: [] },
    actions: [
      { subject: target, title: "Reach Spell", witness, role: "decision" as const },
    ],
    routes: [offer(witness, "ambition", "reach")],
  });
  function draws(label: string, local = false) {
    const active = { ...source, visit_scope: label };
    return [
      ...branchChoices(
        owner,
        {
          kind: "graph",
          subject: source,
          direction: "outgoing",
          offset: 0,
          page: {
            links: [],
            dependents: [],
            decisions: {
              choices: local
                ? []
                : [
                    {
                      subject: pool,
                      visit_scope: pool.visit_scope,
                      title: "Wizard feats",
                      role: "pool",
                      witness: "heading",
                      option_count: 5,
                    },
                  ],
              direct_options: local ? { entries: [option("offer")] } : undefined,
            },
          },
        },
        undefined,
        { owner: active, label },
      ),
    ];
  }

  it("keeps source context only where the connector or limit cannot distinguish the card", () => {
    function draw(scope: string, maximum: number) {
      const [choice] = branchChoices(owner, {
        kind: "graph",
        subject: source,
        direction: "outgoing",
        offset: 0,
        page: {
          links: [],
          dependents: [],
          decisions: {
            choices: [
              {
                subject: pool,
                visit_scope: scope,
                title: "Wizard feats",
                role: "pool",
                witness: scope,
                offer_maximum: maximum,
                option_count: 5,
              },
            ],
          },
        },
      });
      return choice;
    }
    const first = draw("via-ambition", 1);
    const second = draw("other", 1);
    const root = startGraphForItem(owner);
    const caption = (graph: GraphModel) =>
      cardContext(graphContents(graph).items.get(subjectId(pool))!);
    const single = addGraphChoices(root, owner, [first])!;
    expect(caption(single)).toBe("Up to level 1");
    expect(caption(startGraphForItem(first.item))).toContain(
      "Through Natural Ambition",
    );
    const both = addGraphChoices(single, owner, [second])!;
    expect(caption(both)).toContain("Through Natural Ambition");
    const contents = graphContents(both);
    const pruned = collapseGraphBranch(
      both,
      both.anchor,
      "down",
      contents,
      canvasProgression(contents),
      [second],
    )!;
    expect(caption(pruned)).toBe("Up to level 1");
    expect(caption(addGraphChoices(single, owner, [draw("higher", 2)])!)).toBe(
      "Up to level 1",
    );
  });

  it("counts the named pool as one drawable step before its members", () => {
    const [destination] = draws("Wizard");
    const base = startGraphForItem(owner);
    const drawing = addGraphChoices(base, owner, [destination])!;
    expect(graphContents(drawing).items.size).toBe(2);
    expect(sectionOptions([{ choice: destination }], "down")).toMatchObject({
      total: 1,
      rowCount: 1,
      shown: 0,
      choices: [destination],
    });
    const [via] = branchChoices(destination.item, {
      kind: "graph",
      subject: pool,
      direction: "outgoing",
      offset: 0,
      page: {
        links: [],
        dependents: [],
        decisions: { direct_options: { entries: [option("offer")] } },
      },
    });
    const reached = addGraphChoices(drawing, destination.item, [via])!;
    const contents = graphContents(reached);
    expect(contents.relations.size).toBe(2);
    expect(choiceConnector(choiceConnectors(contents), via)).toBeTruthy();
    expect(collapse(reached, "ambition", "down")?.nodes.size).toBe(1);
  });

  it("keeps a shared ordinary record and both scoped connectors independent across collapse", async () => {
    const [wizard] = draws("Wizard", true);
    const [fighter] = draws("Fighter", true);
    const model = addGraphChoices(startGraphForItem(owner), owner, [wizard, fighter])!;
    const contents = graphContents(model);
    expect(contents.items.size).toBe(2);
    expect(contents.items.get(model.anchor)?.optionCount).toBe(212);
    expect(cardContext(contents.items.get(subjectId(target))!)).toContain(
      "Wizard · Fighter",
    );
    expect(contents.relations.size).toBe(1);
    expect(choiceConnector(choiceConnectors(contents), fighter)).toBeTruthy();
    expect(choiceConnector(choiceConnectors(contents), wizard)).toBeTruthy();
    const provider = (contents: GraphContents) =>
      [
        ...branchChoices(contents.items.get(subjectId(target))!, {
          kind: "graph",
          direction: "incoming",
          subject: target,
          offset: 0,
          page: {
            links: [],
            dependents: [],
            decisions: {
              choices: [
                {
                  subject: source,
                  title: "Natural Ambition",
                  role: "provider",
                  witness: "offer",
                },
              ],
            },
          },
        }),
      ][0];
    expect(
      choiceConnector(choiceConnectors(contents), provider(contents)),
    ).toBeUndefined();
    const remaining = collapseGraphBranch(
      model,
      model.anchor,
      "down",
      contents,
      canvasProgression(contents),
      [wizard],
    )!;
    const kept = graphContents(remaining);
    expect(kept.items.get(subjectId(target))?.visitLabel).toBe("Fighter");
    expect(choiceConnector(choiceConnectors(kept), wizard)).toBeUndefined();
    expect(choiceConnector(choiceConnectors(kept), fighter)).toBeTruthy();
    expect(provider(kept)).toMatchObject({
      id: fighter.id,
      route: { path: { label: "Fighter" } },
    });
    const measured = await layoutProgression(
      contents,
      new Map([...contents.items].map(([id, item]) => [id, fixtureSize(item.kind)])),
      undefined,
      model.anchor,
    );
    expect(measured.edges[0].ariaLabel).toContain("Wizard");
    expect(measured.edges[0].ariaLabel).toContain("Fighter");
  });

  it("keeps both slot actions usable after the first satisfies the distinct feat count", () => {
    const entry = option("first");
    entry.routes.push(offer("second", "ambition", "reach", 14));
    entry.actions.push({ ...entry.actions[0], witness: "second" });
    const actions = [
      ...branchChoices(owner, {
        kind: "graph",
        subject: source,
        direction: "outgoing",
        offset: 0,
        page: {
          links: [],
          dependents: [],
          decisions: { direct_options: { entries: [entry] } },
        },
      }),
    ];
    expect(actions).toHaveLength(2);
    const rows = sectionOptions(
      [{ choice: actions[0], connector: "first" }, { choice: actions[1] }],
      "down",
    );
    expect(rows).toMatchObject({ total: 1, shown: 1 });
    expect(rows.display).toHaveLength(2);
    expect(rows.choices.map((choice) => choice.id)).toEqual(actions.map((c) => c.id));
  });

  it("draws the member's actual pool destination and keeps Read on the original record", () => {
    const target = { kind: "pool" as const, key: "elf-feats" };
    const [choice] = branchChoices(owner, {
      kind: "graph",
      subject: source,
      direction: "outgoing",
      offset: 0,
      page: {
        links: [],
        dependents: [],
        decisions: {
          direct_options: {
            entries: [
              {
                ...option("elf"),
                title: "Elf",
                navigation: navigation("elf"),
                actions: [
                  {
                    subject: target,
                    visit_scope: "adopted",
                    title: "Elf feats",
                    witness: "elf",
                    role: "pool",
                    option_count: 50,
                  },
                ],
              },
            ],
          },
        },
      },
    });
    expect(choice).toMatchObject({
      label: "Elf",
      read: navigation("elf"),
      item: { label: "Elf feats", optionCount: 50 },
    });
    expect(choice.item.navigation).toBeUndefined();
    expect(graphItemId(choice.item)).toBe(
      subjectId({ ...target, visit_scope: "adopted" }),
    );
    expect(sectionOptions([{ choice }], "down").total).toBe(1);
    const [member, next] = branchChoices(choice.item, {
      kind: "graph",
      subject: target,
      direction: "outgoing",
      offset: 0,
      page: {
        links: [],
        dependents: [],
        decisions: {
          direct_options: {
            entries: [
              { ...option("member"), level: 1, routes: [], actions: [] },
              {
                ...option("next"),
                id: "next",
                level: 5,
                navigation: navigation("next"),
                routes: [],
                actions: [],
              },
            ],
          },
        },
      },
    });
    expect(member).toMatchObject({
      kind: "access",
      route: { kind: "build_link", role: "membership" },
    });
    expect(
      levelSections({
        kind: "direct_options",
        key: "direct_options",
        title: "Options",
        rows: [{ choice: member }, { choice: next }],
      }).map((group) => group.title),
    ).toEqual(["Level 1", "Level 5"]);
  });

  it("groups collection members by offered level while showing their printed level", () => {
    const shadowcaster = {
      kind: "condition" as const,
      target: pool,
      label: "Shadowcaster feats",
    };
    const choices = [
      ...branchChoices(shadowcaster, {
        kind: "graph",
        subject: pool,
        direction: "outgoing",
        offset: 0,
        page: {
          links: [],
          dependents: [],
          decisions: {
            direct_options: {
              entries: [
                { ...option("member"), level: 12, routes: [], actions: [] },
                {
                  ...option("shadow"),
                  title: "Shadow Illusion",
                  id: "shadow",
                  level: 12,
                  navigation: navigation("shadow"),
                  routes: [offer("shadow", "shadowcaster", "shadow", 14, 12)],
                  actions: [],
                },
              ],
            },
          },
        },
      }),
    ];
    const levels = levelSections({
      kind: "direct_options",
      key: "direct_options",
      title: "Options",
      rows: choices.map((choice) => ({ choice })),
    });
    expect(levels.map((group) => group.title)).toEqual(["Level 12", "Level 14"]);
    expect(choices[1].item.level).toBe(12);
    expect(
      inspectorRowPresentation(levels[1].rows[0], shadowcaster, "down", levels[1])
        .facts,
    ).toContain("Printed level 12");
  });

  it("neutralizes only an explicit anchor without mutating a narrowed input", () => {
    const scoped = {
      ...owner,
      target: { ...source, visit_scope: "Wizard" },
      optionCount: 5,
    };
    expect(graphAnchor(scoped)).toBe(scoped);
    const broad = graphAnchor(scoped, {
      subject: source,
      title: "Natural Ambition",
      witness: "anchor",
      role: "provider",
      option_count: 212,
    });
    expect(broad.optionCount).toBe(212);
    expect(graphItemId(broad)).toBe(subjectId(source));
    expect(scoped.optionCount).toBe(5);
  });
});
