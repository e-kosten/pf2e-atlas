import { describe, expect, it } from "vitest";
import type { GraphModel, GraphPath } from "./progressionGraphModel";
import { graphContents } from "./progressionGraphModel";
import { supportingPaths, retractPaths } from "./progressionGraphPaths";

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
  it("matches independent source paths through two joins and every removal subset", () => {
    const records = ["A", "B", "C"];
    for (let mask = 1; mask < 8; mask++) {
      const { graph, connect } = fixture();
      for (const id of records) connect(id, "pool", "offer", [id]);
      connect("pool", "selection", "member", records);
      connect("selection", "common", "consequence", records);
      connect("selection", "restricted", "consequence", ["A", "C"]);
      connect("common", "later", "consequence", ["B"]);
      connect("restricted", "later", "consequence", ["A"]);
      const access = new Map(graph.access);
      const retained = records.filter((_, index) => mask & (1 << index));
      for (const id of records) if (!retained.includes(id)) access.delete(id + "-pool");
      retractPaths(graph, access);
      const view = graphContents({ ...graph, access });
      // Enumerate complete paths independently, using only the fixture rules.
      for (const [result, allowed] of [
        ["common", records],
        ["restricted", ["A", "C"]],
        ["later", ["A", "B"]],
      ] as const) {
        const actual = supportingPaths(view, result)?.nodes;
        expect(records.filter((id) => actual?.has(id))).toEqual(
          retained.filter((id) => allowed.some((a) => a === id)),
        );
      }
      if (mask === 7) {
        expect(view.items.get("later")?.distinction).toBeUndefined();
        expect(view.relations.get("common-later")?.distinction).toBe("Through B");
        expect(view.relations.get("restricted-later")?.distinction).toBe("Through A");
      }
      const selected = view.items.get("selection")!;
      expect(selected.arrivals?.map((a) => a.label)).toEqual(retained);
      expect(selected.optionCount).toBe(mask === 1 ? 1 : mask & 1 ? undefined : 2);
      expect(view.items.get("restricted")?.distinction).toBe(
        mask === 7
          ? "Through A, C"
          : mask === 3
            ? "Through A"
            : mask === 6
              ? "Through C"
              : undefined,
      );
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
