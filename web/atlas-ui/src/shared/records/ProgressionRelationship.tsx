import { BookOpen, ScrollText } from "lucide-react";
import type { MouseEventHandler, ReactNode, Ref } from "react";
import { recordDestination } from "../../app/destinations";
import { destinationHref } from "../../app/navigation";
import type { RecordNavigationView } from "../../generated/atlas";
import { InlineContext, InlineIconLink } from "../ui/actions/InlineAction";

export function ProgressionRelationshipIdentity({
  title,
  actions,
  metadata,
  children,
}: {
  title: ReactNode;
  actions?: ReactNode;
  metadata?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <div className="record-progression__identity">
      <div className="record-progression__name">
        <InlineContext actions={actions}>{title}</InlineContext>
      </div>
      {metadata && <div className="record-progression__meta">{metadata}</div>}
      {children}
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
