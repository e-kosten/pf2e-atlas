import { BookOpen, ScrollText } from "lucide-react";
import type { MouseEventHandler, ReactNode, Ref } from "react";
import { recordDestination } from "../../app/destinations";
import { destinationHref } from "../../app/navigation";
import type { RecordNavigationView } from "../../generated/atlas";
import { InlineContext, InlineIconLink } from "../ui/actions/InlineAction";

export function ProgressionRelationshipTitle({
  children,
  actions,
  alignActions = false,
}: {
  children: ReactNode;
  actions?: ReactNode;
  alignActions?: boolean;
}) {
  if (alignActions) {
    return (
      <div className="record-progression__name record-progression__name--aligned">
        <div className="record-progression__name-content">{children}</div>
        <div className="record-progression__name-actions">{actions}</div>
      </div>
    );
  }
  return (
    <div className="record-progression__name">
      <InlineContext actions={actions}>{children}</InlineContext>
    </div>
  );
}

export function ProgressionReadLink({
  navigation,
  label,
  evidence,
  ref,
  onClick,
}: {
  navigation: RecordNavigationView;
  label: string;
  evidence?: boolean;
  ref?: Ref<HTMLAnchorElement | HTMLButtonElement>;
  onClick: MouseEventHandler<HTMLElement>;
}) {
  const Icon = evidence ? ScrollText : BookOpen;
  return (
    <InlineIconLink
      ref={ref}
      href={destinationHref(
        recordDestination({
          recordKey: navigation.record_key,
          selection: navigation,
        }),
      )}
      label={label}
      title={evidence ? "Source" : undefined}
      icon={<Icon aria-hidden="true" />}
      className="record-progression__read-icon"
      onClick={onClick}
    />
  );
}
