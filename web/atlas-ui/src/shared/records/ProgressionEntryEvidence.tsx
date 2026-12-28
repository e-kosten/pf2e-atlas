import type { MouseEvent, ReactNode } from "react";
import { AtlasLink } from "../../app/AtlasLink";
import { recordDestination } from "../../app/destinations";
import type {
  ProgressionRouteQualificationView,
  RecordNavigationView,
} from "../../generated/atlas";

export function ProgressionEntryEvidence({
  qualification,
  onReference,
  renderLink,
}: {
  qualification: ProgressionRouteQualificationView;
} & (
  | {
      onReference: (
        event: MouseEvent<HTMLElement>,
        record: RecordNavigationView,
      ) => void;
      renderLink?: never;
    }
  | {
      renderLink: (
        record: RecordNavigationView,
        label: string,
        path: string,
      ) => ReactNode;
      onReference?: never;
    }
)) {
  return qualification.entry_evidence?.map(({ kind, path, support, label }) => (
    <div key={path}>
      {kind === "prior_companion_grant" ? "Earlier grant" : "On normal entry"}
      {" · "}
      {renderLink ? (
        renderLink(support, label, path)
      ) : (
        <AtlasLink
          className="atlas-inline-link"
          {...recordDestination({ recordKey: support.record_key, selection: support })}
          onClick={(event) => onReference(event, support)}
        >
          {label}
        </AtlasLink>
      )}
    </div>
  ));
}
