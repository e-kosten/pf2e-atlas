import { useRouter } from "@tanstack/react-router";
import { BookOpen } from "lucide-react";
import type { MouseEventHandler, ReactNode, Ref } from "react";
import { recordDestination } from "../../app/destinations";
import { useReferenceRecordNavigation } from "./ReferenceHelp";
import { destinationHref, isPrimaryActivation } from "../../app/navigation";
import type { RecordNavigationView } from "../../generated/atlas";
import { InlineContext, InlineIconLink } from "../ui/actions/InlineAction";

export function ProgressionDisclosure({
  label,
  open,
  onOpenChange,
  children,
}: {
  label: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  children: ReactNode;
}) {
  return (
    <details open={open}>
      <summary
        onClick={(event) => {
          event.preventDefault();
          onOpenChange(!open);
        }}
      >
        {label}
      </summary>
      {children}
    </details>
  );
}

export function ProgressionProviderColumns({
  count,
  hasTiming,
}: {
  count: number;
  hasTiming: () => boolean;
}) {
  if (count < 3 || count > 8 || !hasTiming()) return null;
  return (
    <div className="record-progression__columns" aria-hidden="true">
      <span>Provider</span>
      <span>Access</span>
      <span>Level</span>
    </div>
  );
}

export function optionSummary(count?: number) {
  return count && count > 0
    ? "Leads to " + count + (count === 1 ? " option" : " options")
    : undefined;
}

export function ProgressionRelationshipIdentity({
  title,
  className,
  actions,
  level,
  optionCount,
  facts,
  metadata,
  comparison,
  children,
}: {
  title: ReactNode;
  className?: string;
  actions?: ReactNode;
  level?: number | null;
  optionCount?: number;
  facts?: readonly string[];
  metadata?: ReactNode;
  comparison?: { role: ReactNode; timing?: string; notes: readonly string[] };
  children?: ReactNode;
}) {
  const summary = optionSummary(optionCount);
  return (
    <div
      data-peer={comparison ? "" : undefined}
      className={["record-progression__identity", className].filter(Boolean).join(" ")}
    >
      <div className="record-progression__name">
        <InlineContext actions={actions}>{title}</InlineContext>
        {comparison && summary && (
          <div className="record-progression__meta">{summary}</div>
        )}
        {comparison &&
          facts?.map((fact, index) => (
            <div className="record-progression__meta" key={index}>
              {fact}
            </div>
          ))}
      </div>
      {comparison ? (
        <div className="record-progression__comparison">
          <div className="record-progression__role">{comparison.role}</div>
          {comparison.timing && (
            <span className="record-progression__timing">{comparison.timing}</span>
          )}
          {comparison.notes.map((note, i) => (
            <div className="record-progression__note" key={i}>
              {note}
            </div>
          ))}
          {children}
        </div>
      ) : (
        (level != null || summary || Boolean(facts?.length) || metadata) && (
          <div className="record-progression__meta record-progression__facts">
            {level != null && <span>Level {level}</span>}
            {summary && <span>{summary}</span>}
            {facts?.map((fact, index) => (
              <span key={index}>{fact}</span>
            ))}
            {metadata && <span>{metadata}</span>}
          </div>
        )
      )}
      {!comparison && children}
    </div>
  );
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
  const atlasRouter = useRouter();
  return (
    <InlineIconLink
      ref={ref}
      href={destinationHref(
        recordDestination({
          recordKey: navigation.record_key,
          selection: navigation,
        }),
        atlasRouter,
      )}
      label={label}
      icon={<BookOpen aria-hidden="true" />}
      className="record-progression__read-icon"
      onClick={onClick}
    />
  );
}

export function ReadRecord({
  navigation,
  label,
}: {
  navigation: RecordNavigationView;
  label: string;
}) {
  const onReference = useReferenceRecordNavigation();
  return (
    <ProgressionReadLink
      navigation={navigation}
      label={label}
      onClick={(event) => {
        if (!onReference || !isPrimaryActivation(event)) return;
        event.preventDefault();
        onReference(navigation.record_key, event.currentTarget, navigation);
      }}
    />
  );
}
