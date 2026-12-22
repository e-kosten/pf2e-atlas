import { Button } from "antd";
import { ChevronDown, ChevronRight } from "lucide-react";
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
  const title = command.operation?.status === "failed" ? "Retry" : label;
  return (
    <Button
      size="small"
      data-inspector-action={action}
      aria-label={
        title === "Retry"
          ? `Retry ${label.toLowerCase()} for ${scope}`
          : `${label} for ${scope}`
      }
      loading={
        command.operation?.status === "pending"
          ? { delay: loadingFeedbackDelay }
          : false
      }
      onClick={command.run}
    >
      {title}
    </Button>
  );
}

// Keep the controlled body mounted at the same position when a second
// family arrives and a formerly plain list acquires a group header.
export function ProgressionInspectorGroup({
  title,
  label,
  open,
  grouped,
  total,
  shown,
  draw,
  remove,
  toggle,
  highlight,
  children,
}: {
  title: string;
  label: string;
  grouped: boolean;
  open: boolean;
  total?: number;
  shown: number;
  draw?: Command;
  remove?: Command;
  toggle: () => void;
  highlight: (active: boolean) => void;
  children: ReactNode;
}) {
  const bodyId = useId();
  const progress = total ? `${shown} of ${total} on graph` : undefined;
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
          <h6 aria-label={total ? `${label} (${total})` : label}>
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
              {title}
              {progress && (
                <span className="progression-graph__progress">
                  {shown ? progress : `(${total})`}
                </span>
              )}
            </Button>
          </h6>
          {(draw || remove) && (
            <div
              className="progression-graph__commands"
              role="group"
              aria-label={`Graph actions for ${label}`}
            >
              {draw && (
                <GraphCommand
                  action="draw"
                  label={remove || shown ? "Draw remaining" : "Draw on graph"}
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
