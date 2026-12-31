import { createContext, useContext } from "react";
import type { useProgressionGraph } from "./progressionGraphSession";
import type { useGraphCanvasCommands } from "./useGraphCanvasCommands";
import type { useQuickPicker } from "./useQuickPicker";
import type { RecordReferenceHandler } from "./PreparedContent";

type Edits = {
  readChoice?: RecordReferenceHandler;
  picker: ReturnType<typeof useQuickPicker>;
  graph: ReturnType<typeof useProgressionGraph>;
  operate: ReturnType<typeof useGraphCanvasCommands>["operate"];
  focusEndpoint: (id: string) => void;
  inspect: (id: string) => void;
};
export const GraphEdits = createContext<Edits | null>(null);
export function useGraphEdits() {
  return useContext(GraphEdits)!;
}
