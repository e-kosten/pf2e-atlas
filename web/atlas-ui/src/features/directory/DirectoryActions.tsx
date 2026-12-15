import { useMutation } from "@tanstack/react-query";
import { Button } from "antd";
import { Pencil } from "lucide-react";
import { useRef } from "react";
import {
  useDesktopHistoryGuard,
  useTabCloseGuard,
  type TabCloseGuard,
} from "../../app/DesktopTabContext";
import { isUnconfirmedMutation } from "../../api/apiError";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { PaneIconButton } from "../../shared/ui/actions/PaneAction";
import { EntityActionsMenu } from "../../shared/ui/actions/EntityActionsMenu";
import { useConfirmDangerAction } from "../../shared/ui/actions/useConfirmDangerAction";
import { stopIndexRowAction } from "../../shared/ui/tables/IndexTable";
import { DisplayChip } from "../../shared/ui/DisplayChip";
import { useArchiveAction, useRefreshOutcome } from "./archiveAction";

export function ArchiveBadge() {
  return <DisplayChip className="directory-archive-badge">Archived</DisplayChip>;
}

type Item = { name: string; archived: boolean };
type Kind = "list" | "encounter";

function RowActions({
  name,
  identity,
  kind,
  opening,
  disabled,
  archived,
  onEdit,
  onAction,
}: {
  name: string;
  identity: string;
  kind: Kind;
  opening: boolean;
  disabled: boolean;
  archived: boolean;
  onEdit: (opener: HTMLElement) => void;
  onAction: (key: string, opener: HTMLElement) => void;
}) {
  const trigger = useRef<HTMLButtonElement>(null);
  return (
    <span className="directory-actions" data-key={identity}>
      <PaneIconButton
        label={"Edit " + name}
        size="small"
        icon={<Pencil size={14} />}
        aria-busy={opening}
        disabled={disabled}
        loading={opening ? { delay: 200 } : false}
        onClick={(event) => {
          stopIndexRowAction(event);
          event.currentTarget.focus({ preventScroll: true });
          onEdit(event.currentTarget);
        }}
      />
      <EntityActionsMenu
        label={"More actions for " + name}
        size="small"
        trigger={trigger}
        disabled={disabled}
        items={[
          { key: "archive", label: (archived ? "Restore " : "Archive ") + kind },
          { key: "delete", label: "Delete " + kind, danger: true },
        ]}
        onAction={onAction}
      />
    </span>
  );
}

export function useDirectoryActions<Row extends Item>({
  kind,
  keyOf,
  rows,
  editing,
  paused,
  query,
  readError,
  focus,
  archive,
  remove,
  refresh,
  present,
}: {
  kind: Kind;
  keyOf: (row: Row) => string;
  rows: Row[] | undefined;
  editing: {
    preparing: boolean;
    ref: string | undefined;
    begin: (key: string, opener: HTMLElement) => void;
    abandon: () => void;
  };
  paused: boolean;
  query: { error: Error | null; isFetching: boolean; refetch: () => Promise<unknown> };
  readError: () => Error | null | undefined;
  focus: { remember: (button: HTMLElement) => void; restore: () => void };
  archive: (row: Row) => Promise<unknown>;
  remove: (row: Row) => Promise<unknown>;
  refresh: (row: Row) => Promise<unknown>;
  present: (row: Row) => boolean;
}) {
  const { confirm, dialog } = useConfirmDangerAction();
  const deleteRecovery = useRefreshOutcome(readError);
  const archiveAction = useArchiveAction({
    save: archive,
    refresh,
    readError,
    observed: (row) => rows?.find((item) => keyOf(item) === keyOf(row))?.archived,
    afterAction: focus.restore,
  });
  const deletion = useMutation({
    retry: false,
    mutationFn: remove,
    onMutate: () => {
      archiveAction.dismiss();
      deleteRecovery.record();
    },
    onSettled: async (_receipt, error, row) => {
      if (error) {
        if (!isUnconfirmedMutation(error)) return;
        await refresh(row);
      }
      deleteRecovery.record(error ? "uncertain" : "saved");
    },
  });
  const guard: TabCloseGuard = () => (deletion.isPending ? "pending" : undefined);
  useTabCloseGuard(guard);
  useDesktopHistoryGuard(guard);
  const pending = deletion.isPending || archiveAction.pending;
  const disabled = paused || pending || !!query.error;
  const plural = kind + "s";
  const label = kind === "list" ? "Saved lists" : "Encounters";
  const outcome = archiveAction.outcome ?? deleteRecovery.outcome;
  const title =
    outcome === "saved"
      ? "Saved, but " + plural + " could not refresh"
      : outcome === "uncertain"
        ? (deleteRecovery.outcome ? "Deletion" : "Archive change") +
          " could not be confirmed"
        : outcome === "changed"
          ? "Archive status changed and could not refresh"
          : label + (rows ? " could not refresh" : " could not load");
  return {
    pending,
    dialog,
    notice: (
      <>
        {query.error && (
          <ErrorNotice
            error={query.error}
            title={title}
            outcome={outcome}
            action={
              <Button onClick={() => void query.refetch()} loading={query.isFetching}>
                Retry {plural}
              </Button>
            }
          />
        )}
        {!outcome && archiveAction.notice}
      </>
    ),
    actions: (row: Row) => (
      <RowActions
        name={row.name}
        identity={keyOf(row)}
        kind={kind}
        archived={row.archived}
        opening={editing.preparing && editing.ref === keyOf(row)}
        disabled={disabled}
        onEdit={(opener) => {
          focus.remember(opener);
          editing.begin(keyOf(row), opener);
        }}
        onAction={(key, opener) => {
          editing.abandon();
          focus.remember(opener);
          if (key === "archive") {
            archiveAction.run(row);
            return;
          }
          confirm({
            title: "Delete " + row.name + "?",
            content:
              kind === "list"
                ? "This permanently deletes the list and its saved membership."
                : "This permanently deletes the encounter.",
            okText: "Delete",
            afterClose: focus.restore,
            onConfirm: async () => {
              try {
                await deletion.mutateAsync(row);
              } catch (error) {
                // A lost delete response requires a fresh inclusive read. Dismiss an
                // obsolete confirmation, or offer read recovery on the directory.
                if (!isUnconfirmedMutation(error) || (!readError() && present(row)))
                  throw error;
              }
            },
          });
        }}
      />
    ),
  };
}
