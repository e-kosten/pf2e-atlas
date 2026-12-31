import type { ProgressionTarget } from "../../app/progressionLocation";
import { ErrorNotice } from "../feedback/ErrorNotice";
import { progressionInputElement } from "./progressionPathVisit";
import { Button } from "antd";
import {
  createContext,
  useContext,
  useId,
  type RefObject,
  type ReactNode,
} from "react";
import { AtlasLink } from "../../app/AtlasLink";
import {
  progressionDestination,
  progressionResultsDestination,
} from "../../app/destinations";
import { isPrimaryActivation } from "../../app/navigation";
import type { ProgressionMode, ProgressionFocus } from "../../app/progressionLocation";
import type { PathEdit } from "./progressionContextQueries";
import type { ProgressionLinkView, RecordNavigationView } from "../../generated/atlas";
import { useDelayedLoading } from "../ui/LoadingStatus";

export type SubjectActivation = {
  destination: ProgressionTarget;
  label: string;
  mode?: ProgressionMode;
  link: ReturnType<typeof progressionDestination>;
  fromResults?: boolean;
  openOptions?: boolean;
  trigger: HTMLElement;
  sourceId: string;
  focus?: ProgressionFocus;
  edit?: { change: PathEdit; multiple: boolean; requestedTitle?: string };
  recovery?: { sourceId: string; link: ProgressionLinkView };
};

export type PendingActivation = SubjectActivation & {
  failure?: { error: unknown; refresh: boolean };
};

export const ProgressionActivation = createContext<{
  readerSelection?: RecordNavigationView;
  takeGraphOptions?: () => boolean;
  requestGraphOptions?: (visit: string) => void;
  mode?: ProgressionMode;
  pending?: PendingActivation;
  activate: (intent: SubjectActivation) => void;
  browse: (trigger: HTMLElement) => void;
  retry: () => void;
  reload?: () => void;
  cancel: () => number;
  revision: number;
  isCurrent: (revision: number) => boolean;
} | null>(null);

export function PathEditError({ sourceId }: { sourceId: string }) {
  const activation = useContext(ProgressionActivation);
  const pending = activation?.pending;
  if (
    !activation ||
    !pending?.failure ||
    pending.sourceId !== sourceId ||
    !pending.edit
  )
    return null;
  const { trigger, failure, label } = pending;
  return (
    <ErrorNotice
      title={"Could not update " + label + "."}
      error={failure.error}
      action={
        <>
          <Button size="small" onClick={activation.retry}>
            {failure.refresh ? "Refresh reference data" : "Retry"}
          </Button>
          <Button
            size="small"
            onClick={() => {
              activation.cancel();
              const key = trigger.dataset.progressionInput;
              if (key)
                progressionInputElement(trigger.parentElement, key)?.focus({
                  preventScroll: true,
                });
            }}
          >
            Cancel
          </Button>
        </>
      }
    />
  );
}

export function BrowseSkillsLink() {
  const context = useContext(ProgressionActivation);
  return (
    <AtlasLink
      {...progressionResultsDestination({ category: "skills", text: "" })}
      activeOptions={{ exact: true }}
      state={{ atlasProgressionResultsVisit: crypto.randomUUID() }}
      resetScroll={false}
      onClick={(event) => {
        if (isPrimaryActivation(event)) context?.browse(event.currentTarget);
      }}
    >
      Browse skills
    </AtlasLink>
  );
}

export function SubjectFeedback({ sourceId }: { sourceId: string }) {
  const context = useContext(ProgressionActivation);
  const pending = context?.pending;
  if (!context || pending?.sourceId !== sourceId || !pending.failure) return null;
  return (
    <span className="progression-subject-feedback" role="alert">
      Could not open {pending.label}.{" "}
      <Button size="small" onClick={context.retry}>
        {pending.failure.refresh ? "Refresh reference data" : "Retry"}
      </Button>
    </span>
  );
}

export function ProgressionSubjectLink({
  opener,
  subject: original,
  visitScope,
  children,
  label,
  accessibleLabel,
  finderResult,
  fromResults,
  openOptions,
  mode,
  focus,
  onActivate,
}: {
  opener?: { sourceId: string; trigger: RefObject<HTMLButtonElement | null> };
  subject: ProgressionTarget;
  visitScope?: string;
  children: ReactNode;
  label: string;
  accessibleLabel?: string;
  finderResult?: boolean;
  fromResults?: boolean;
  openOptions?: boolean;
  mode?: ProgressionMode;
  onActivate?: () => void;
  focus?: ProgressionFocus;
}) {
  const context = useContext(ProgressionActivation);
  const subject = visitScope ? { ...original, visit_scope: visitScope } : original;
  const effectiveMode = mode ?? context?.mode;
  const link = progressionDestination(subject, effectiveMode, focus);
  const sourceId = useId();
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
            focus,
            link,
            fromResults,
            openOptions,
            trigger: opener?.trigger.current ?? event.currentTarget,
            sourceId: opener?.sourceId ?? sourceId,
          });
        }}
      >
        {children}
      </AtlasLink>
      {!opener && <SubjectFeedback sourceId={sourceId} />}
    </>
  );
}

export function ProgressionPreparationStatus({ message }: { message?: string }) {
  const pending = useContext(ProgressionActivation)?.pending;
  const text =
    pending && !pending.failure && !pending.recovery
      ? `${pending.edit ? "Updating" : "Opening"} ${pending.label}…`
      : message;
  const visible = useDelayedLoading(Boolean(text), pending);
  return visible && text ? (
    <div className="progression-preparation-status" role="status" title={text}>
      {text}
    </div>
  ) : null;
}
