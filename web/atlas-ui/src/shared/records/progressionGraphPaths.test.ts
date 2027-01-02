import { cardContext } from "./progressionGraphPresentation";
import { describe, expect, it } from "vitest";
import type {
  GraphModel,
  GraphPath,
  GraphContents,
  GraphRelation,
} from "./progressionGraphModel";
import {
  activeArrival,
  graphInspectionTarget,
  unresolvedVisits,
} from "./progressionGraphVisit";
import type { GraphVisitSnapshot } from "./progressionGraphSession";
import {
  graphContents,
  relationUses,
  cutGraph,
  addGraphChoices,
  startGraphForItem,
  branchChoices,
  linkItem,
  choiceConnectors,
  choiceConnector,
} from "./progressionGraphModel";
import { providerChoice } from "./progressionBranchScan";
import { rootNavigation } from "./useReferenceReading";
import {
  explainConnection,
  projectConnection,
  inspectorRowPresentation,
  projectQuickConnection,
  sectionOptions,
} from "./progressionGraphInspection";
import { supportingPaths, retractPaths } from "./progressionGraphPaths";

import { branchAt, directPeers } from "./progressionGraphBranch";
type Kind = NonNullable<GraphPath["evidence"]>["kind"];
function fixture() {
  const graph: GraphModel = {
    anchor: "pool",
    nodes: new Map(),
    requirements: new Map(),
    access: new Map(),
  };
  function connect(
    source: string,
    target: string,
    kind: Kind,
    offers: string[],
    predecessor?: string,
  ) {
    const id = source + "-" + target;
    for (const label of [source, target])
      graph.nodes.set(label, { label, kind: "record" });
    graph.access.set(id, {
      source,
      target,
      routes: offers.map((offer) => {
        const binding = {
          kind: "record" as const,
          record_key: target,
          visit_scope: offer,
        };
        return {
          kind: "build_link",
          role: "fact",
          label: id,
          id,
          level: null,
          evidence: null,
          path: {
            id: id + offer,
            owner: { ...binding, record_key: source },
            anchor: source,
            witness: "same",
            evidence: {
              kind,
              label: offer,
              step: { offer, provider: offer, purpose: "primary", pool: "pool" },
              target: binding,
              count: offer === "A" ? 1 : 2,
              predecessor,
            },
          },
        };
      }),
    });
  }
  return { graph, connect };
}

describe("support through shared steps", () => {
  it.each([false, true])(
    "keeps independent offers separate from earlier arrivals (via %s)",
    (via) => {
      const { graph, connect } = fixture();
      graph.anchor = "shared";
      connect("A", "shared", "offer", ["A"]);
      connect("B", "shared", "offer", ["B"]);
      connect("shared", "new", "offer", ["fresh"]);
      if (via)
        graph.access.get("shared-new")!.routes[0].path!.via = {
          kind: "record",
          label: "Via",
          displayKey: "via",
        };
      const canvas = graphContents(graph);
      expect([...branchAt(canvas, "A")!.items.keys()].sort()).toEqual(["A", "shared"]);
      expect([...branchAt(canvas, "new")!.items.keys()].sort()).toEqual(
        via ? ["new", "shared", "via"] : ["new", "shared"],
      );
    },
  );

  it("retains nested alternatives as context and stops before their sources", () => {
    const canvas: GraphContents = { items: new Map(), relations: new Map() };
    for (const id of ["a", "b", "c", "any", "all", "fromB", "goal", "other"]) {
      canvas.items.set(id, {
        kind: id === "any" ? "any_of" : id === "all" ? "all_of" : "record",
        label: id,
      });
    }
    for (const [source, target] of [
      ["a", "any"],
      ["b", "any"],
      ["any", "all"],
      ["c", "all"],
      ["all", "goal"],
      ["fromB", "b"],
      ["c", "other"],
    ]) {
      const id = source + "-" + target;
      canvas.relations.set(id, { id, source, target, alternative: target === "any" });
    }
    expect([...branchAt(canvas, "a")!.items.keys()]).toEqual([
      "a",
      "b",
      "c",
      "any",
      "all",
      "goal",
    ]);
    const back = directPeers(canvas, "goal", "up");
    expect(back.map((p) => p.id).sort()).toEqual(["a", "b", "c"]);
    expect([...back.find((p) => p.id === "a")!.labels][0]).toContain("ALL · ANY");
  });

  it("keeps references between included endpoints regardless of insertion order", () => {
    const canvas: GraphContents = { items: new Map(), relations: new Map() };
    for (const label of ["a", "b", "c", "d"])
      canvas.items.set(label, { kind: "record", label });
    for (const [source, target] of [
      ["b", "c"],
      ["a", "b"],
      ["a", "c"],
      ["c", "d"],
    ]) {
      const id = source + target;
      canvas.relations.set(id, {
        id,
        source,
        target,
        reference: true,
        alternative: false,
      });
    }
    expect([...branchAt(canvas, "a")!.relations.keys()]).toEqual(["bc", "ab", "ac"]);
    expect(directPeers(canvas, "a", "down")).toEqual([]);
  });

  it("keeps provider prerequisites without pulling an unrelated result into a contribution", () => {
    const { graph, connect } = fixture();
    connect("input", "provider", "member", ["A"]);
    const route = { ...graph.access.get("input-provider")!.routes[0], path: undefined };
    const canvas: GraphContents = { items: new Map(), relations: new Map() };
    for (const label of ["input", "provider", "result", "other", "prerequisite"])
      canvas.items.set(label, { kind: "record", label });
    for (const [source, target] of [
      ["input", "provider"],
      ["provider", "result"],
      ["prerequisite", "provider"],
      ["provider", "other"],
    ]) {
      const id = source + target;
      const edge: GraphRelation = { id, source, target, alternative: false };
      if (source === "input" || target === "result") {
        edge.leg = source === "input" ? "input" : "result";
        edge.accessOnly = true;
        edge.access = [route];
        edge.contributions = [
          { id: "draw", route } as NonNullable<GraphRelation["contributions"]>[number],
        ];
      }
      canvas.relations.set(id, edge);
    }
    expect([...branchAt(canvas, "input")!.items.keys()]).toEqual([
      "input",
      "provider",
      "result",
    ]);
    expect([...branchAt(canvas, "result")!.items.keys()]).toEqual([
      "input",
      "provider",
      "result",
      "prerequisite",
    ]);
  });

  it("keeps later same-endpoint evidence out of an isolated line's route list", () => {
    const { graph, connect } = fixture();
    connect("A", "pool", "offer", ["A"]);
    connect("B", "pool", "offer", ["B"]);
    connect("pool", "member", "member", ["A", "B"]);
    const canvas = graphContents(graph);
    const peer = canvas.relations.get("pool-member")!;
    const shown = branchAt(canvas, "A")!.relations.get(peer.id)!;
    const projection = projectConnection(
      canvas,
      { kind: "connector", id: peer.id, uses: "A" },
      { ...shown, direct: true, ariaLabel: "Choice" },
    )!;
    const facts = {
      offers: peer.access!.map((route) => ({
        kind: "access" as const,
        route,
        source: "pool",
        target: "member",
        id: route.id,
        label: "Member",
        item: canvas.items.get("member")!,
      })),
    };
    expect(explainConnection(projection, facts).routes).toEqual([peer.access![0]]);
  });

  it("isolates occurrences through both joins, even with both endpoints present", () => {
    const { graph, connect } = fixture();
    for (const id of ["A", "B", "C"]) connect(id, "pool", "offer", [id]);
    connect("pool", "selection", "member", ["A", "B", "C"]);
    connect("selection", "common", "consequence", ["A", "B", "C"]);
    connect("selection", "restricted", "consequence", ["A", "C"]);
    connect("common", "later", "consequence", ["B"]);
    connect("restricted", "later", "consequence", ["A"]);
    const canvas = graphContents(graph);
    const a = branchAt(canvas, "A")!,
      b = branchAt(canvas, "B")!;
    expect([...a.items.keys()].sort()).toEqual([
      "A",
      "common",
      "later",
      "pool",
      "restricted",
      "selection",
    ]);
    expect(a.relations.has("common-later")).toBe(false);
    expect(b.items.has("restricted")).toBe(false);
    expect(b.relations.has("common-later")).toBe(true);
    expect(
      b.relations
        .get("pool-selection")
        ?.access?.map((r) => r.path?.evidence?.step.offer),
    ).toEqual(["B"]);
    expect(directPeers(canvas, "pool", "down")).toHaveLength(1);
    expect(directPeers(canvas, "pool", "up")).toHaveLength(3);
    expect(canvas.relations.get("pool-selection")?.access).toHaveLength(3);
  });
  it("names only surviving providers on otherwise identical cards", () => {
    const { graph, connect } = fixture();
    connect("A", "pool", "offer", ["A"]);
    connect("B", "other", "offer", ["B"]);
    connect("C", "other", "offer", ["C"]);
    for (const key of ["pool", "other"]) graph.nodes.get(key)!.label = "Choose";
    const labels = () => {
      const { items } = graphContents(graph);
      return ["pool", "other"].map((key) => cardContext(items.get(key)!));
    };
    expect(labels()).toEqual(["Through A", "Through B, C"]);
    graph.access.delete("B-other");
    expect(labels()).toEqual(["Through A", "Through C"]);
    graph.nodes.get("other")!.label = "Another choice";
    expect(labels()).toEqual(["", ""]);
  });
  it.each(["A", "B"])(
    "removes only %s from a checked member and keeps the remaining supplier",
    (removed) => {
      const { graph, connect } = fixture();
      for (const id of ["A", "B"]) connect(id, "pool", "offer", [id]);
      connect("pool", "member", "member", ["A", "B"]);
      connect("member", "benefit", "consequence", ["A", "B"]);
      const route = graph.access
        .get("pool-member")!
        .routes.find((r) => r.path?.evidence?.step.offer === removed)!;
      const id = route.path!.id;
      const result = cutGraph(graph, { uses: [id] })!;
      expect(result.excluded?.has(id)).toBe(true);
      for (const key of ["pool-member", "member-benefit"]) {
        expect(
          result.access.get(key)?.routes.map((r) => r.path?.evidence?.step.offer),
        ).toEqual([removed === "A" ? "B" : "A"]);
        expect(graph.access.get(key)?.routes).toHaveLength(2);
      }
    },
  );
  it("matches independent source paths through two joins and every removal subset", () => {
    const records = ["A", "B", "C"];
    for (const [sources, restricted, later, count, distinction] of [
      ["A", "A", "A", 1, undefined],
      ["B", "", "B", 2, undefined],
      ["AB", "A", "AB", undefined, "Through A"],
      ["C", "C", "", 2, undefined],
      ["AC", "AC", "A", undefined, undefined],
      ["BC", "C", "B", 2, "Through C"],
      ["ABC", "AC", "AB", undefined, "Through A, C"],
    ] as const) {
      const { graph, connect } = fixture();
      for (const id of records) connect(id, "pool", "offer", [id]);
      connect("pool", "selection", "member", records);
      connect("selection", "common", "consequence", records);
      connect("selection", "restricted", "consequence", ["A", "C"]);
      connect("common", "later", "consequence", ["B"]);
      connect("restricted", "later", "consequence", ["A"]);
      const access = new Map(graph.access);
      const retained = [...sources];
      for (const id of records) if (!retained.includes(id)) access.delete(id + "-pool");
      retractPaths(graph, access);
      const view = graphContents({ ...graph, access });
      for (const [result, expected] of [
        ["common", sources],
        ["restricted", restricted],
        ["later", later],
      ] as const) {
        const actual = supportingPaths(view, result)?.nodes;
        expect(
          records.filter((id) => actual?.has(id)),
          sources + " to " + result,
        ).toEqual([...expected]);
      }
      if (sources === "ABC") {
        expect(view.items.get("later")?.distinction).toBeUndefined();
        expect(view.relations.get("common-later")?.distinction).toBe("Through B");
        expect(view.relations.get("restricted-later")?.distinction).toBe("Through A");
      }
      const selected = view.items.get("selection")!;
      expect(selected.arrivals?.map((a) => a.label)).toEqual(retained);
      expect(selected.optionCount, sources).toBe(count);
      expect(view.items.get("restricted")?.distinction, sources).toBe(distinction);
    }
  });

  it("retracts a downstream cycle when only an unrelated arrival remains", () => {
    const { graph, connect } = fixture();
    connect("A", "pool", "offer", ["A"]);
    connect("B", "pool", "offer", ["B"]);
    connect("pool", "answer", "member", ["A", "B"]);
    connect("answer", "choice", "offer", ["nested"], "A");
    connect("choice", "last", "member", ["nested"]);
    connect("last", "choice", "consequence", ["nested"]);
    expect(supportingPaths(graphContents(graph), "last")?.nodes.has("B")).toBe(false);
    const access = new Map(graph.access);
    access.delete("A-pool");
    retractPaths(graph, access);
    expect([...access.keys()]).toEqual(["B-pool", "pool-answer"]);
    expect(graph.access.size).toBe(6);
  });
});

describe("shared arrivals", () => {
  it("keeps the source and read in sync when a supplier is drawn beside a general visit", () => {
    const { graph, connect } = fixture();
    connect("provider", "pool", "offer", ["A"]);
    const canvas = graphContents(graph);
    const card = canvas.items.get("pool")!;
    const saved: GraphVisitSnapshot = {
      selected: "pool",
      frame: { graph, canvas } as GraphVisitSnapshot["frame"],
      active: { anchor: "pool", target: { kind: "record", record_key: "pool" } },
    };
    expect(graphInspectionTarget(saved)?.visit_scope).toBeUndefined();
    expect(activeArrival(saved, card)).toBeUndefined();
    saved.active = undefined;
    expect(graphInspectionTarget(saved)?.visit_scope).toBe("A");
    expect(activeArrival(saved, card)?.label).toBe("A");
  });
  it.each([
    ["A", "B"],
    ["B", "A"],
  ])(
    "never chooses a member scope just because %s was drawn first",
    (first, second) => {
      const { graph, connect } = fixture();
      connect("pool", "selection", "member", [first, second]);
      const saved: GraphVisitSnapshot = {
        selected: "selection",
        frame: { graph, canvas: graphContents(graph) } as GraphVisitSnapshot["frame"],
      };
      expect(graphInspectionTarget(saved)).toBeUndefined();
      const candidates = unresolvedVisits(saved)!;
      expect(candidates.map((a) => a.target.visit_scope).sort()).toEqual(["A", "B"]);
      saved.active = {
        anchor: "selection",
        offer: second,
        target: candidates[1].target,
      };
      expect(graphInspectionTarget(saved)?.visit_scope).toBe(second);
      expect(unresolvedVisits(saved)).toBeUndefined();
    },
  );
  it("surviving pool metadata belongs to the remaining offer after a source is removed", () => {
    const { graph, connect } = fixture();
    connect("Combat", "pool", "offer", ["Combat"]);
    const route = graph.access.get("Combat-pool")!.routes[0].path!.evidence!;
    route.target = { kind: "pool", key: "fighter", visit_scope: "Combat" };
    Object.assign(route, {
      title: "Fighter class feats",
      maximum: 8,
      qualifications: ["Choose a feat each day"],
    });
    graph.nodes.set("pool", {
      kind: "condition",
      step: route.step,
      target: { ...route.target, visit_scope: "Improved" },
      label: "First daily feat",
      qualifications: ["First daily choice"],
    });
    expect(graphContents(graph).items.get("pool")).toMatchObject({
      label: "Fighter class feats",
      offerMaximum: 8,
      qualifications: ["Choose a feat each day"],
    });
    // Detaching the last source from the visited pool must not restore
    // the first supplier's title, visit address or qualifications.
    const detached = cutGraph(graph, {
      uses: [graph.access.get("Combat-pool")!.routes[0].path!.id],
    })!;
    expect(graphContents(detached).items.get("pool")).toMatchObject({
      label: "Fighter class feats",
      offerMaximum: 8,
      target: route.target,
      visitLabel: "Through Combat",
      qualifications: ["Choose a feat each day"],
    });
  });
});

describe("provider routes", () => {
  const provider = {
    label: "Adopted Ancestry",
    subject: { kind: "record" as const, record_key: "provider" },
    navigation: rootNavigation("provider"),
  };
  const through = {
    title: "Choose an ancestry",
    subject: { kind: "choice" as const, key: "ancestry" },
    role: "decision" as const,
    visit_scope: "native",
    witness: "first",
    step: {
      provider: "provider",
      purpose: "ancestry",
      pool: "ancestries",
      offer: "first",
    },
  };
  const choice = {
    title: "Elf feats",
    subject: { kind: "pool" as const, key: "elf" },
    role: "pool" as const,
    visit_scope: "elf",
    witness: "second",
    step: { provider: "provider", purpose: "native", pool: "elf", offer: "second" },
  };
  const row = { provider, through, member: "elf", choice };
  it("shows each condition and the cap on the same supplier path in both picker and preview", () => {
    const pool = linkItem(choice);
    const graph = startGraphForItem(pool);
    const supplier = providerChoice(
      pool,
      {
        ...row,
        via: { ...provider, label: "Intermediary" },
        through: {
          ...through,
          qualifications: ["First condition", "Shared condition"],
        },
        choice: {
          ...choice,
          offer_maximum: 8,
          qualifications: ["Shared condition", "Second condition"],
        },
      },
      pool.target!,
    );
    const entry = { choice: supplier };
    const facts = [
      "Through Intermediary",
      "Through Choose an ancestry",
      "First condition",
      "Shared condition",
      "Up to level 8",
      "Second condition",
    ];
    expect(inspectorRowPresentation(entry, pool, "up").facts).toEqual(facts);
    const preview = projectQuickConnection(
      graphContents(graph),
      graph.anchor,
      "up",
      entry,
    );
    expect(preview?.explanation.supplierFacts).toEqual(facts);
    expect(preview?.explanation.routes.map((route) => route.id)).toEqual([
      "first",
      "second",
    ]);
  });
  it("removes the same underlying offer from either visible segment of an intermediate route", () => {
    const pool = linkItem(choice);
    const via = {
      label: "Intermediary",
      subject: { kind: "record" as const, record_key: "intermediate" },
      navigation: rootNavigation("intermediate"),
    };
    const reverse = providerChoice(pool, { provider, choice, via }, pool.target!);
    const model = addGraphChoices(startGraphForItem(pool), pool, [reverse])!;
    const graph = graphContents(model);
    expect(graph.relations.size).toBe(2);
    for (const relation of graph.relations.values()) {
      const cut = cutGraph(model, { uses: relationUses(relation) });
      expect(cut?.access.size).toBe(0);
      expect([...graphContents(cut!).items.keys()]).toEqual(["pool/elf"]);
    }
  });

  it("reverses the actual intermediate answer and matches both forward occurrences without a bypass", () => {
    const pool = linkItem(choice);
    const start = startGraphForItem(pool);
    const reverse = providerChoice(pool, row, pool.target!);
    const model = addGraphChoices(start, pool, [reverse])!;
    const graph = graphContents(model);
    expect(
      [...graph.relations.values()].map(({ source, target }) => [source, target]),
    ).toEqual([
      ["record:provider", "pool/ancestries"],
      ["pool/ancestries", "pool/elf"],
    ]);
    expect(supportingPaths(graph, "pool/elf")?.nodes).toEqual(
      new Set(["record:provider", "pool/ancestries", "pool/elf"]),
    );
    const supplier = graph.items.get("record:provider")!;
    const step = graph.items.get("pool/ancestries")!;
    const [first] = branchChoices(supplier, {
      kind: "graph",
      subject: provider.subject,
      direction: "outgoing",
      offset: 0,
      page: { links: [], dependents: [], decisions: { choices: [through] } },
    });
    const [second] = branchChoices(step, {
      kind: "graph",
      subject: through.subject,
      direction: "outgoing",
      offset: 0,
      page: {
        links: [],
        dependents: [],
        decisions: {
          direct_options: {
            step: through.step,
            entries: [
              {
                title: "Elf",
                navigation: rootNavigation("elf"),
                id: "second",
                routes: [],
                actions: [choice],
                context: [],
                requirements: { kind: "included", tree: [], witnesses: [] },
              },
            ],
          },
        },
      },
    });
    for (const c of [first, second, reverse])
      expect(choiceConnector(choiceConnectors(graph), c)).toBeDefined();
    // Replaying a forward leg already present from the reverse read must not duplicate it.
    const enriched = addGraphChoices(model, step, [second]) ?? model;
    expect(enriched.access.size).toBe(2);
    expect([...enriched.access.values()].map((edge) => edge.routes.length)).toEqual([
      1, 1,
    ]);
  });
  it("keeps the comparison distinct and draws only its own pool", () => {
    const pool = linkItem(choice);
    const same = providerChoice(pool, row, pool.target!);
    const other = providerChoice(
      pool,
      { provider, choice: { ...through, role: "comparison" } },
      pool.target!,
    );
    expect(sectionOptions([{ choice: same }, { choice: other }], "up")).toEqual([
      { choice: same },
      { choice: other },
    ]);
    const graph = graphContents(
      addGraphChoices(startGraphForItem(pool), pool, [other])!,
    );
    expect(
      [...graph.relations.values()].map(({ source, target }) => [source, target]),
    ).toEqual([["record:provider", "pool/ancestries"]]);
  });
});
