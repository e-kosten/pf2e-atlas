import { Button } from "antd";
import { createContext, useContext, useId, type ReactNode } from "react";
import { AtlasLink } from "../../app/AtlasLink";
import { progressionDestination } from "../../app/destinations";
import { isPrimaryActivation } from "../../app/navigation";
import type { ProgressionMode } from "../../app/progressionLocation";
import type { ProgressionGraphSubject } from "../../generated/atlas";
import { useDelayedLoading } from "../ui/LoadingStatus";

export type SubjectActivation = {
  destination: ProgressionGraphSubject;
  label: string;
  mode?: ProgressionMode;
  link: ReturnType<typeof progressionDestination>;
  fromResults?: boolean;
  trigger: HTMLElement;
  sourceId: string;
};

export const ProgressionActivation = createContext<{
  mode?: ProgressionMode;
  pending?: SubjectActivation & { failed?: true; refresh?: boolean };
  activate: (intent: SubjectActivation) => void;
  retry: () => void;
  cancel: () => number;
  revision: number;
  isCurrent: (revision: number) => boolean;
} | null>(null);

export function ProgressionSubjectLink({
  subject,
  children,
  label,
  accessibleLabel,
  finderResult,
  fromResults,
  mode,
  onActivate,
}: {
  subject: ProgressionGraphSubject;
  children: ReactNode;
  label: string;
  accessibleLabel?: string;
  finderResult?: boolean;
  fromResults?: boolean;
  mode?: ProgressionMode;
  onActivate?: () => void;
}) {
  const context = useContext(ProgressionActivation);
  const effectiveMode = mode ?? context?.mode;
  const link = progressionDestination(subject, effectiveMode);
  const sourceId = useId();
  const pending = context?.pending;
  const local = pending && pending.sourceId === sourceId;
  return (
    <>
      <AtlasLink
        {...link}
        aria-label={accessibleLabel}
        data-progression-subject={JSON.stringify(subject)}
        data-finder-result={finderResult || undefined}
        onClick={(event) => {
          if (!context || !isPrimaryActivation(event)) return;
          event.preventDefault();
          onActivate?.();
          context.activate({
            destination: subject,
            label,
            mode: effectiveMode,
            link,
            fromResults,
            trigger: event.currentTarget,
            sourceId,
          });
        }}
      >
        {children}
      </AtlasLink>
      {local && pending.failed && (
        <span className="progression-subject-feedback" role="alert">
          Could not open {pending.label}.{" "}
          <Button size="small" onClick={context.retry}>
            {pending.refresh ? "Refresh reference data" : "Retry"}
          </Button>
        </span>
      )}
    </>
  );
}

export function ProgressionPreparationStatus({ message }: { message?: string }) {
  const pending = useContext(ProgressionActivation)?.pending;
  const text = pending && !pending.failed ? `Opening ${pending.label}…` : message;
  const visible = useDelayedLoading(Boolean(text), pending);
  return visible && text ? (
    <div className="progression-preparation-status" role="status" title={text}>
      {text}
    </div>
  ) : null;
}

export function ProgressionSectionJumps({
  sections,
  label = "Connection directions",
}: {
  sections: { id: string; label: string }[];
  label?: string;
}) {
  if (sections.length < 2) return null;
  return (
    <div className="progression-subject-list__jumps" role="group" aria-label={label}>
      {sections.map(({ id, label }) => (
        <Button
          key={id}
          size="small"
          onClick={() => {
            const target = document.getElementById(id);
            target?.scrollIntoView({ block: "start" });
            target?.focus({ preventScroll: true });
          }}
        >
          {label}
        </Button>
      ))}
    </div>
  );
}
