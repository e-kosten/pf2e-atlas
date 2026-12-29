import { Button } from "antd";
import { ChevronDown, ChevronRight, Plus, Minus, RotateCw } from "lucide-react";
import { useId, type MouseEventHandler, type ReactNode } from "react";
import { loadingFeedbackDelay } from "../ui/LoadingStatus";
import type { Operation } from "./progressionGraphSession";

type Command = {
  operation?: Operation;
  run: MouseEventHandler<HTMLElement>;
};

function GraphCommand({
  action,
  label,
  scope,
  command,
}: {
  action: "draw" | "remove";
  label: string;
  scope: string;
  command: Command;
}) {
  const retry = command.operation?.status === "failed";
  return (
    <Button
      size="small"
      type="text"
      title={retry ? "Retry" : label + " for " + scope}
      icon={
        retry ? (
          <RotateCw size={15} />
        ) : action === "draw" ? (
          <Plus size={16} />
        ) : (
          <Minus size={16} />
        )
      }
      data-inspector-action={action}
      aria-label={
        retry ? `Retry ${label.toLowerCase()} for ${scope}` : `${label} for ${scope}`
      }
      loading={
        command.operation?.status === "pending"
          ? { delay: loadingFeedbackDelay }
          : false
      }
      onClick={command.run}
    />
  );
}

// Keep the controlled body mounted at the same position when a second
// family arrives and a formerly plain list acquires a group header.
export function ProgressionInspectorGroup({
  title,
  subject,
  label,
  open,
  grouped,
  total,
  shown,
  rowCount,
  draw,
  drawLabel,
  remove,
  toggle,
  highlight,
  children,
}: {
  title: string;
  subject?: ReactNode;
  label: string;
  grouped: boolean;
  open: boolean;
  total?: number;
  shown: number;
  rowCount?: number;
  draw?: Command;
  drawLabel?: string;
  remove?: Command;
  toggle: () => void;
  highlight: (active: boolean) => void;
  children: ReactNode;
}) {
  const bodyId = useId();
  const Heading = subject ? "div" : "h6";
  const count = rowCount ?? total;
  const progress = total
    ? `${shown} of ${total}${count === total ? "" : " direct"} on graph`
    : undefined;
  return (
    <>
      {grouped && (
        <div
          className="progression-graph__group-header"
          data-open={open}
          onPointerEnter={(event) => {
            if (event.pointerType !== "touch") highlight(true);
          }}
          onPointerLeave={() => highlight(false)}
          onFocus={() => highlight(true)}
          onBlur={() => highlight(false)}
        >
          <Heading
            role={subject ? "heading" : undefined}
            aria-level={subject ? 6 : undefined}
            className="progression-graph__group-title"
            aria-label={count ? `${label} (${count})` : label}
            data-subject={subject ? "" : undefined}
          >
            <Button
              type="text"
              size="small"
              data-inspector-action="disclosure"
              aria-controls={bodyId}
              aria-expanded={open}
              aria-label={label}
              aria-description={progress}
              icon={open ? <ChevronDown size={16} /> : <ChevronRight size={16} />}
              onClick={toggle}
            >
              {!subject && title}
              {!subject && !!count && (
                <span className="progression-graph__progress">
                  {count === total
                    ? shown
                      ? progress
                      : `(${count})`
                    : `(${count})${progress ? " · " + progress : ""}`}
                </span>
              )}
            </Button>
            {subject}
          </Heading>
          {subject && progress && (
            <span className="progression-graph__progress">{progress}</span>
          )}
          {(draw || remove) && (
            <div
              className="progression-graph__commands"
              role="group"
              aria-label={`Graph actions for ${label}`}
            >
              {draw && (
                <GraphCommand
                  action="draw"
                  label={
                    remove || shown ? "Draw remaining" : (drawLabel ?? "Draw on graph")
                  }
                  scope={label}
                  command={draw}
                />
              )}
              {remove && (
                <GraphCommand
                  action="remove"
                  label="Remove from graph"
                  scope={label}
                  command={remove}
                />
              )}
            </div>
          )}
        </div>
      )}
      <div
        id={bodyId}
        hidden={grouped && !open}
        className={grouped ? "progression-graph__group-body" : undefined}
      >
        {(!grouped || open) && children}
      </div>
    </>
  );
}
