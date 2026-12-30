import { createContext, useContext } from "react";
import type { GraphDirection } from "./progressionGraphModel";
import type { InspectedChoice } from "./progressionGraphInspection";
import type { useProgressionGraph } from "./progressionGraphSession";
import type { useGraphCanvasCommands } from "./useGraphCanvasCommands";
import type { useQuickPicker } from "./useQuickPicker";
import type { RecordReferenceHandler } from "./PreparedContent";

type Edits = {
  readChoice?: RecordReferenceHandler;
  picker: ReturnType<typeof useQuickPicker>;
  graph: ReturnType<typeof useProgressionGraph>;
  operate: ReturnType<typeof useGraphCanvasCommands>["operate"];
  inspect: (id: string) => void;
  inspectChoice: (
    id: string,
    direction: GraphDirection,
    row: InspectedChoice,
    trigger: HTMLElement,
  ) => void;
};
export const GraphEdits = createContext<Edits | null>(null);
export function useGraphEdits() {
  return useContext(GraphEdits)!;
}
