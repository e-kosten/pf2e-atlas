import type { ReactNode } from "react";
import { RecordPreviewDrawer } from "../shared/records/RecordPreviewDrawer";
import { ReferencePreviewRenderer } from "../shared/records/ReferenceHelpHost";

export function ReferencePreviews({ children }: { children: ReactNode }) {
  return (
    <ReferencePreviewRenderer value={RecordPreviewDrawer}>
      {children}
    </ReferencePreviewRenderer>
  );
}
