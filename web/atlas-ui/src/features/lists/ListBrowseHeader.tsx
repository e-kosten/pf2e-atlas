import { DisplayChip } from "../../shared/ui/DisplayChip";
import { returnToOrigin } from "../../app/contextualBack";
import { MarkdownDocument } from "../../shared/documents/MarkdownDocument";
import { AtlasDrawer } from "../../shared/ui/overlays/AtlasDrawer";
import { useAtlasRouter } from "../../app/router";
import { CopyEntityLink } from "../../app/CopyEntityLink";
import { ArchiveBadge } from "../directory/DirectoryActions";
import { useSavedWritesPaused } from "../../shared/feedback/SavedWritesPaused";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { isPrimaryActivation } from "../../app/navigation";
import { listsDestination } from "../../app/destinations";
import { WorkspaceContextBar } from "../../shared/layout/WorkspaceContextBar";
import { Button, Typography } from "antd";
import { EntityActionsMenu } from "../../shared/ui/actions/EntityActionsMenu";
import { useRef, useState } from "react";
import { LoadingStatus } from "../../shared/ui/LoadingStatus";
import { ArrowLeft } from "lucide-react";
import type { SavedListSummaryView } from "../../generated/atlas";
export function ListBrowseHeader({
  error,
  list,
  loading,
  onAddRecords,
  onEdit,
  editPreparing,
  editing,
  onRetry,
  onArchive,
  archivePending,
  refreshOutcome,
}: {
  error?: Error | null;
  list: SavedListSummaryView | undefined;
  loading: boolean;
  onAddRecords: () => void;
  onEdit: (opener: HTMLElement) => void;
  editPreparing?: boolean;
  editing?: boolean;
  onRetry: () => void;
  onArchive?: (opener: HTMLElement) => void;
  archivePending?: boolean;
  refreshOutcome?: "saved" | "uncertain" | "changed";
}) {
  const atlasRouter = useAtlasRouter();
  const actionsTrigger = useRef<HTMLButtonElement>(null);
  const paused = useSavedWritesPaused() || archivePending;
  const errorNotice = error ? (
    <ErrorNotice
      error={error}
      outcome={refreshOutcome}
      title={
        refreshOutcome === "saved"
          ? "Saved, but this list could not refresh"
          : refreshOutcome === "uncertain"
            ? "Archive change could not be confirmed"
            : refreshOutcome === "changed"
              ? "Archive status changed and this list could not refresh"
              : list
                ? "Unable to refresh this list"
                : "Unable to load this list"
      }
      action={<Button onClick={onRetry}>Retry list</Button>}
    />
  ) : null;
  return (
    <div className="list-browse-header">
      <WorkspaceContextBar
        title={
          list && (
            <>
              {list.name}
              {list.archived && <ArchiveBadge />}
            </>
          )
        }
        parentLink={
          <Typography.Link
            className="list-browse-header__parent-link"
            href="/lists"
            onClick={(event) => {
              if (!isPrimaryActivation(event)) return;
              returnToOrigin(
                atlasRouter,
                event,
                (href) => new URL(href, window.location.origin).pathname === "/lists",
              );
              if (event.defaultPrevented) return;
              event.preventDefault();
              void atlasRouter.navigate({ ...listsDestination(), replace: true });
            }}
          >
            <ArrowLeft size={14} aria-hidden="true" />
            Saved lists
          </Typography.Link>
        }
        actions={
          list && (
            <>
              {(list.description || list.tags.length > 0) && (
                <ListAbout
                  list={list}
                  onEdit={onEdit}
                  editable={!paused && !editPreparing && !editing}
                />
              )}
              <CopyEntityLink
                primary={!editing}
                kind="list"
                identity={list.list_key}
                title={list.name}
                actions={(copy) => (
                  <EntityActionsMenu
                    label="List actions"
                    appearance="outlined"
                    trigger={actionsTrigger}
                    loading={editPreparing || archivePending}
                    items={[
                      { key: "edit", label: "Edit list", disabled: paused },
                      ...(!editing && copy
                        ? [{ key: "copy", label: "Copy link" }]
                        : []),
                      { type: "divider" },
                      {
                        key: "archive",
                        label: list.archived ? "Restore list" : "Archive list",
                        disabled: paused || editing || !!error || !onArchive,
                      },
                    ]}
                    onAction={(key, opener) => {
                      if (key === "archive") onArchive?.(opener);
                      if (key === "edit") onEdit(opener);
                      if (key === "copy") copy?.();
                    }}
                  />
                )}
              />
              <Button type="primary" disabled={paused} onClick={onAddRecords}>
                Add records
              </Button>
            </>
          )
        }
      />
      {errorNotice}
      {loading && !list && <LoadingStatus label="Loading list…" />}
      {!loading && !list && !errorNotice && <div>List not found</div>}
    </div>
  );
}

function ListAbout({
  list,
  onEdit,
  editable,
}: {
  list: SavedListSummaryView;
  onEdit: (opener: HTMLElement) => void;
  editable: boolean;
}) {
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  return (
    <>
      <Button
        ref={trigger}
        className="list-context-secondary"
        aria-expanded={open}
        onClick={() => {
          trigger.current?.focus({ preventScroll: true });
          setOpen(true);
        }}
      >
        About
      </Button>
      <AtlasDrawer
        open={open}
        onClose={() => setOpen(false)}
        title="About"
        size="var(--document-drawer-size)"
        extra={
          editable && (
            <Button
              type="text"
              onClick={() => {
                setOpen(false);
                if (trigger.current) onEdit(trigger.current);
              }}
            >
              Edit list
            </Button>
          )
        }
      >
        <div className="list-about">
          {list.description && <MarkdownDocument source={list.description} />}
          {list.tags.length > 0 && (
            <div className="list-about__tags" role="group" aria-label="List tags">
              {list.tags.map((tag) => (
                <DisplayChip key={tag}>{tag}</DisplayChip>
              ))}
            </div>
          )}
        </div>
      </AtlasDrawer>
    </>
  );
}
