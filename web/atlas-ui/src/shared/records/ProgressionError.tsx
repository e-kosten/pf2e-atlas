import { Button } from "antd";
import { ErrorNotice } from "../feedback/ErrorNotice";
import { progressionNeedsReload } from "./recordExploreQueries";

export function ProgressionError({
  error,
  retry,
  onReload,
  reloadLabel = "Reload record",
}: {
  error: unknown;
  retry?: () => void;
  onReload?: () => void;
  reloadLabel?: string;
}) {
  const reload = progressionNeedsReload(error);
  return (
    <ErrorNotice
      error={error}
      title="Unable to load progression"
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
