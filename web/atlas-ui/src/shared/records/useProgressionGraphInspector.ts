import { isCollection } from "./progressionContextQueries";
import { subjectId, type GraphPath } from "./progressionGraphModel";
import {
  useOpeningInspection,
  type useProgressionGraph,
} from "./progressionGraphSession";
import type { GraphFrame } from "./progressionGraphTransition";
import {
  inspectorGroups,
  completedInspectorSection,
} from "./progressionGraphInspection";
import { optionRulesFor } from "./progressionSections";

export function useProgressionGraphInspector(
  graph: ReturnType<typeof useProgressionGraph>,
) {
  const { selected, activeTarget, connector } = graph;
  const selectionKey = activeTarget ? subjectId(activeTarget) : selected;
  const upstream = useOpeningInspection(selectionKey, graph.inspection.get("up"));
  const collection = isCollection(activeTarget, graph.context);
  const showPreparedAnswers =
    !!graph.context?.controls?.length || collection || activeTarget?.kind === "choice";
  const downstream = useOpeningInspection(
    selectionKey,
    graph.inspection.get("down"),
    showPreparedAnswers,
  );
  // Keep the two direction groups separate. Only current, complete reads
  // can qualify a section, while the drawing can already have visible rows.
  function inspectorFor(frame: GraphFrame) {
    const { contents } = frame;
    const item =
      graph.preview ??
      contents.items.get(selected) ??
      contents.items.get(frame.graph.anchor)!;
    const paths = new Map<string, GraphPath>();
    for (const edge of connector ? [connector] : frame.canvas.relations.values()) {
      if (
        connector
          ? edge.id !== connector.id
          : edge.target !== selected && edge.source !== selected
      )
        continue;
      for (const route of edge.access ?? []) {
        const path = route.path;
        if (path?.label) paths.set(subjectId(path.owner), path);
      }
    }
    const activeProvider = upstream?.choiceOverview?.active;
    const optionSource =
      (activeTarget?.kind === "choice" || collection) &&
      !graph.ambiguous &&
      downstream?.choiceOverview?.options
        ? activeProvider
        : undefined;
    const instructions = [
      ...(downstream?.optionInstructions ?? []),
      ...(downstream?.choiceOverview?.options
        ? (downstream.choiceOverview.node.qualifications ?? [])
        : []),
    ];
    const optionRules = optionRulesFor(
      optionSource?.choice,
      graph.context,
      instructions,
    );
    const sourceName = graph.ambiguous
      ? undefined
      : (graph.arrival?.label ?? activeProvider?.provider.label);
    const through = sourceName && "Through " + sourceName;
    const qualifications = new Set(
      graph.ambiguous
        ? item.qualifications
        : [
            ...(downstream?.qualifications ?? item.qualifications ?? []),
            ...(collection ? (activeProvider?.choice.qualifications ?? []) : []),
          ],
    );
    if (through) qualifications.delete(through);
    for (const rule of optionSource?.choice.qualifications ?? [])
      qualifications.delete(rule);
    for (const instruction of instructions) qualifications.delete(instruction);
    for (const arrival of item.arrivals ?? [])
      qualifications.delete("Through " + arrival.label);
    const countsDiffer =
      item.arrivals?.some((a) => !!a.count) &&
      new Set(item.arrivals.map((a) => a.count)).size > 1;
    const groups = {
      up: inspectorGroups(
        selected,
        "up",
        contents,
        [...frame.canvas.relations.values()],
        upstream?.rows ?? [],
      ).map((section) =>
        upstream && !upstream.pending && !upstream.error
          ? completedInspectorSection(section)
          : section,
      ),
      down: inspectorGroups(
        selected,
        "down",
        contents,
        [...frame.canvas.relations.values()],
        downstream?.rows ?? [],
        {
          outcomePages: downstream?.outcomePages,
          options: downstream?.choiceOverview?.options,
          optionInstructions: graph.ambiguous ? undefined : optionRules,
        },
      ).map((section) =>
        downstream && !downstream.pending && !downstream.error
          ? completedInspectorSection(section)
          : section,
      ),
    };

    return {
      item,
      paths,
      through,
      countsDiffer,
      activeProvider,
      optionRules,
      qualifications,
      optionSource,
      groups,
    };
  }
  return {
    selectionKey,
    upstream,
    downstream,
    collection,
    retryInspection: graph.retryInspection,
    inspectorFor,
  };
}
