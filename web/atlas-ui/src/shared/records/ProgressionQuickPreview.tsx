import { Button } from "antd";
import { ArrowLeft, X } from "lucide-react";
import { useLayoutEffect, useRef, useSyncExternalStore } from "react";
import { isPrimaryActivation } from "../../app/navigation";
import { PaneIconButton } from "../ui/actions/PaneAction";
import { LoadingStatus } from "../ui/LoadingStatus";
import type { QuickReadBody, RecordReferenceHandler } from "./PreparedContent";
import { ConnectionFacts } from "./ProgressionConnectionDetails";
import { ProgressionError } from "./ProgressionError";
import { ProgressionRecordBody } from "./ProgressionRecordFacts";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";
import { ReferenceHelpProvider } from "./ReferenceHelp";
import type { useProgressionGraph } from "./progressionGraphSession";
import type { QuickEntry } from "./progressionQuickChoices";

type PreviewFacts = NonNullable<
  ReturnType<typeof useProgressionGraph>["quickPreview"]
>["facts"];

// The reference drawer is a sibling of the graph. Attach just its opening
// frame to the live rule, including evidence that arrives after the book.
export function previewTicket(key: string) {
  let current: PreviewFacts | undefined;
  const listeners = new Set<() => void>();
  const snapshot = () => current;
  const subscribe = (notify: () => void) => {
    listeners.add(notify);
    return () => {
      listeners.delete(notify);
    };
  };
  return {
    key,
    token: Symbol(),
    publish(facts: PreviewFacts | undefined) {
      if (current === facts) return;
      current = facts;
      for (const notify of listeners) notify();
    },
    render: (props: QuickReadBody) => (
      <QuickRecord {...props} snapshot={snapshot} subscribe={subscribe} />
    ),
  };
}
export type PreviewTicket = ReturnType<typeof previewTicket>;

function QuickRecord({
  detail,
  onReference,
  fallback,
  snapshot,
  subscribe,
}: QuickReadBody & {
  snapshot: () => PreviewFacts | undefined;
  subscribe: (notify: () => void) => () => void;
}) {
  const facts = useSyncExternalStore(subscribe, snapshot);
  if (!facts || !detail.presentation) return fallback;
  const { body, content } = detail.presentation;
  const hasBody =
    body?.kind === "class" ||
    body?.kind === "spell" ||
    body?.kind === "activity" ||
    content.some(
      (field) => field.role === "description" || field.role === "prerequisite",
    );
  return (
    <div className="progression-graph__quick-record">
      <PreviewRule facts={facts} onReference={onReference} />
      {hasBody ? (
        <div className="progression-graph__facts" data-inspector-row="record">
          <ProgressionRecordBody
            data={detail}
            identityInHost
            onReference={onReference}
          />
        </div>
      ) : (
        fallback
      )}
    </div>
  );
}

function PreviewRule({
  facts,
  onReference,
}: {
  facts: PreviewFacts;
  onReference?: RecordReferenceHandler;
}) {
  const { explanation, pending, error, retry } = facts;
  if (!explanation && !pending && !error) return null;
  return (
    <section className="progression-graph__quick-evidence" aria-label="Connection rule">
      {explanation && (
        <>
          <h5>
            {facts.direction === "up"
              ? "For " + explanation.to.label
              : "From " + explanation.from.label}
          </h5>
          <ConnectionFacts
            preview
            explanation={explanation}
            onReference={(event, record, landing) => {
              if (!onReference || !isPrimaryActivation(event)) return;
              event.preventDefault();
              onReference(record.record_key, event.currentTarget, record, landing);
            }}
          />
        </>
      )}
      {pending && <LoadingStatus label="Loading connection details…" />}
      {error && <ProgressionError error={error} retry={retry} />}
    </section>
  );
}

export function QuickRuleView({
  entry,
  facts,
  back,
  close,
  onReference,
}: {
  entry: QuickEntry;
  facts?: PreviewFacts;
  back: () => void;
  close: () => void;
  onReference?: RecordReferenceHandler;
}) {
  const button = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => {
    button.current?.focus({ preventScroll: true });
  }, []);
  return (
    <ReferenceHelpProvider onReference={onReference}>
      <div className="progression-graph__picker-title">
        <Button
          type="text"
          icon={<ArrowLeft size={15} aria-hidden />}
          ref={button}
          onClick={back}
        >
          Back
        </Button>
        <strong>{entry.title}</strong>
        <PaneIconButton
          icon={<X size={16} aria-hidden />}
          label="Close connections"
          onClick={close}
        />
      </div>
      <div
        className="progression-graph__quick-rule"
        role="region"
        aria-label={"Preview " + entry.title}
      >
        {facts && <PreviewRule facts={facts} onReference={onReference} />}
        {entry.target && (
          <ProgressionSubjectLink
            subject={entry.target}
            mode="graph"
            label={entry.title}
            accessibleLabel={"Explore from " + entry.title}
          >
            Explore from {entry.title}
          </ProgressionSubjectLink>
        )}
      </div>
    </ReferenceHelpProvider>
  );
}
