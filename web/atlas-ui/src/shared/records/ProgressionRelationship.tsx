import { BookOpen } from "lucide-react";
import type { MouseEventHandler, ReactNode, Ref } from "react";
import { recordDestination } from "../../app/destinations";
import { destinationHref } from "../../app/navigation";
import type { RecordNavigationView } from "../../generated/atlas";
import { InlineContext, InlineIconLink } from "../ui/actions/InlineAction";

export function ProgressionRelationshipIdentity({
  title,
  className,
  actions,
  level,
  facts,
  metadata,
  children,
}: {
  title: ReactNode;
  className?: string;
  actions?: ReactNode;
  level?: number | null;
  facts?: readonly string[];
  metadata?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <div
      className={["record-progression__identity", className].filter(Boolean).join(" ")}
    >
      <div className="record-progression__name">
        <InlineContext actions={actions}>{title}</InlineContext>
      </div>
      {(level != null || Boolean(facts?.length) || metadata) && (
        <div className="record-progression__meta record-progression__facts">
          {level != null && <span>Level {level}</span>}
          {facts?.map((fact) => (
            <span key={fact}>{fact}</span>
          ))}
          {metadata && <span>{metadata}</span>}
        </div>
      )}
      {children}
    </div>
  );
}

export function progressionLevelFacts({
  feat_level,
  selector_level,
}: {
  feat_level?: number | null;
  selector_level?: number | null;
}): string[] {
  const facts: string[] = [];
  if (feat_level != null) facts.push(`Printed level ${feat_level}`);
  if (selector_level != null) facts.push(`Selector level ${selector_level}`);
  return facts;
}

export function ProgressionReadLink({
  navigation,
  label,
  ref,
  onClick,
}: {
  navigation: RecordNavigationView;
  label: string;
  ref?: Ref<HTMLAnchorElement | HTMLButtonElement>;
  onClick: MouseEventHandler<HTMLElement>;
}) {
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
      icon={<BookOpen aria-hidden="true" />}
      className="record-progression__read-icon"
      onClick={onClick}
    />
  );
}
