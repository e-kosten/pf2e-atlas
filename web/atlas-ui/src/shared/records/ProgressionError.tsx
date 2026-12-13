import { Button } from "antd";
import type { MouseEventHandler } from "react";
import { ErrorNotice } from "../feedback/ErrorNotice";
import { progressionNeedsReload } from "./recordExploreQueries";

export function ProgressionError({
  error,
  title = "Unable to load progression",
  retry,
  onReload,
  reloadLabel = "Reload record",
}: {
  error: unknown;
  title?: string;
  retry?: MouseEventHandler<HTMLElement>;
  onReload?: () => void;
  reloadLabel?: string;
}) {
  const reload = progressionNeedsReload(error);
  return (
    <ErrorNotice
      error={error}
      title={title}
      action={
        (reload || retry) && (
          <Button
            size="small"
            onClick={reload ? onReload : retry}
            disabled={reload && !onReload}
          >
            {reload ? reloadLabel : "Retry"}
          </Button>
        )
      }
    />
  );
}
