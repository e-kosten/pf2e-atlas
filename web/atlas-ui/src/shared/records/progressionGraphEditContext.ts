import { createContext, useContext } from "react";
import type { useProgressionGraph } from "./progressionGraphSession";
import type { useGraphCanvasCommands } from "./useGraphCanvasCommands";
import type { useQuickPicker } from "./useQuickPicker";
import type { RecordReferenceHandler } from "./PreparedContent";

import type { GraphJump, JumpBookmark } from "./progressionGraphTransition";
type Edits = {
  navigate: (command: GraphJump, center?: JumpBookmark["center"]) => void;
  navigationBlocked: boolean;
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
