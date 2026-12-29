import { useRouter } from "@tanstack/react-router";
import { useQueryClient } from "@tanstack/react-query";
import { Plus } from "lucide-react";
import { type ReactNode, useState } from "react";
import { useDirectory } from "../directory/useDirectory";
import { ArchiveBadge, useDirectoryActions } from "../directory/DirectoryActions";
import {
  useSavedLists,
  toggleListArchive,
  removeSavedList,
  refreshList,
} from "./savedListQueries";
import { rememberReturnOrigin } from "../../app/contextualBack";
import { MarkdownExcerpt } from "../../shared/documents/MarkdownDocument";
import type { AtlasRouter } from "../../app/router";
import { useSavedWritesPaused } from "../../shared/feedback/SavedWritesPaused";
import {
  navigateDestination,
  destinationHref,
  isPrimaryActivation,
} from "../../app/navigation";
import { listDestination } from "../../app/destinations";
import { usePageTitle } from "../../shared/browser/usePageTitle";
import { SavedTagSummary } from "../../shared/ui/SavedTagSummary";
import { Button, Typography } from "antd";
import type { ColumnType, ColumnsType } from "antd/es/table";
import type { SavedListSummaryView, SavedListIndexView } from "../../generated/atlas";
import { IndexTable, RowTitleLink } from "../../shared/ui/tables/IndexTable";
import { EntityIndexPage } from "../../shared/ui/pages/EntityIndexPage";
import { EditListModal } from "./EditListModal";
import { useListSettingsOpening } from "./useListSettingsOpening";
import { SettingsOpeningError } from "../../shared/ui/overlays/SettingsOpeningError";
import { CreateListModal } from "./CreateListModal";
import { formatDate, formatShortDate } from "../../shared/ui/formatDate";
type ListIndexViewProps = {
  route: Record<string, never>;
};
export function ListIndexView(_props: ListIndexViewProps) {
  const atlasRouter = useRouter();
  usePageTitle("Lists");
  const client = useQueryClient();
  const lists = useSavedLists({ includeArchived: true });
  const [createOpen, setCreateOpen] = useState(false);
  const paused = useSavedWritesPaused();
  const editing = useListSettingsOpening();
  const directory = useDirectory("lists", lists.data?.lists);
  const actions = useDirectoryActions({
    kind: "list",
    paused,
    query: lists,
    rows: lists.data?.lists,
    keyOf: (list) => list.list_key,
    readError: () => client.getQueryState(["saved-lists", "all"])?.error,
    editing,
    focus: directory.focus,
    archive: (list) => toggleListArchive(client, list),
    remove: (list) => removeSavedList(client, list.list_key, list.slug),
    refresh: (list) => refreshList(client, list),
    present: (list) =>
      !!client
        .getQueryData<SavedListIndexView>(["saved-lists", "all"])
        ?.lists.some((row) => row.list_key === list.list_key),
  });
  return (
    <EntityIndexPage
      actions={
        <Button
          disabled={paused || actions.pending}
          icon={<Plus size={16} />}
          onClick={(event) => {
            event.currentTarget.focus({ preventScroll: true });
            setCreateOpen(true);
          }}
          type="primary"
        >
          New list
        </Button>
      }
      {...directory.page}
      className="list-index-view"
      overlays={
        <>
          {actions.dialog}
          {editing.data && editing.ref && (
            <EditListModal
              listRef={editing.ref}
              initialList={editing.data}
              open={editing.open}
              onClose={editing.close}
              onDeleted={editing.close}
              afterClose={() => {
                editing.clear();
                directory.focus.restore();
              }}
            />
          )}
          <CreateListModal
            open={createOpen}
            onCancel={() => setCreateOpen(false)}
            onCreated={(slug) => {
              setCreateOpen(false);
              navigateDestination(
                listDestination({
                  slug,
                  selectedRecordKey: null,
                }),
                undefined,
                atlasRouter,
              );
            }}
          />
        </>
      }
      summary={directory.summary}
      title="Saved Lists"
    >
      {actions.notice}
      <SettingsOpeningError
        error={editing.error}
        title="List settings could not load"
        onRetry={() => {
          editing.opener?.focus({ preventScroll: true });
          editing.retry();
        }}
      />
      <IndexTable
        className="list-index-table"
        {...listIndexColumns(atlasRouter, actions.actions)}
        dataSource={directory.visible}
        loading={lists.isLoading || lists.isFetching}
        locale={{
          emptyText: lists.isLoading
            ? null
            : lists.error && !lists.data
              ? "Saved lists unavailable"
              : directory.empty,
        }}
        onActivateRow={(list) =>
          navigateDestination(
            listDestination({
              slug: list.slug,
              selectedRecordKey: null,
            }),
            { returnOrigin: rememberReturnOrigin(atlasRouter).atlasReturnOrigin },
            atlasRouter,
          )
        }
        rowKey={(list) => list.list_key}
      />
    </EntityIndexPage>
  );
}
function listIndexColumns(
  atlasRouter: AtlasRouter,
  renderActions: (list: SavedListSummaryView) => ReactNode,
) {
  const titleLink = (list: SavedListSummaryView, showSlug: boolean) => (
    <RowTitleLink
      href={destinationHref(
        listDestination({ slug: list.slug, selectedRecordKey: null }),
        atlasRouter,
      )}
      onClick={(event) => {
        if (!isPrimaryActivation(event)) {
          return;
        }
        event.preventDefault();
        navigateDestination(
          listDestination({
            slug: list.slug,
            selectedRecordKey: null,
          }),
          { returnOrigin: rememberReturnOrigin(atlasRouter).atlasReturnOrigin },
          atlasRouter,
        );
      }}
      subtitle={showSlug ? list.slug : undefined}
      title={
        <>
          {list.name}
          {list.archived && <ArchiveBadge />}
        </>
      }
    />
  );
  const columns: ColumnsType<SavedListSummaryView> = [
    {
      title: "List",
      key: "identity",
      minWidth: 240,
      width: 280,
      render: (_, list) => titleLink(list, true),
    },
    {
      title: "Description",
      minWidth: 280,
      dataIndex: "description",
      render: (value: string | null) =>
        value ? (
          <Typography.Paragraph
            className="list-index-view__description"
            ellipsis={{ rows: 2 }}
          >
            <MarkdownExcerpt source={value} />
          </Typography.Paragraph>
        ) : (
          ""
        ),
    },
    {
      title: "Tags",
      minWidth: 160,
      width: 240,
      render: (_, list) => (
        <SavedTagSummary tags={list.tags} label={list.name + " tags"} />
      ),
    },
    {
      title: "Items",
      dataIndex: "item_count",
      align: "right",
      width: 96,
      render: (value: number) => value.toLocaleString(),
    },
    {
      title: "Updated",
      dataIndex: "updated_at",
      width: 180,
      render: (value) => formatDate(value),
    },
  ];
  const actions: ColumnType<SavedListSummaryView> = {
    title: <span className="sr-only">Actions</span>,
    key: "actions",
    width: 112,
    render: (_, list) => renderActions(list),
  };
  return {
    columns: [...columns, actions],
    compact: {
      below: 1188,
      columns: [
        {
          title: "List",
          key: "identity",
          render: (_, list) => (
            <div className="index-row-summary">
              {titleLink(list, false)}
              {list.description?.trim() && (
                <div className="list-index-view__compact-description">
                  <MarkdownExcerpt source={list.description} />
                </div>
              )}
              <div className="index-row-summary__facts">
                <span>
                  {list.item_count.toLocaleString()}{" "}
                  {list.item_count === 1 ? "item" : "items"}
                </span>
                <span className="list-index-view__compact-updated">
                  Updated {formatShortDate(list.updated_at)}
                </span>
                <SavedTagSummary tags={list.tags} label={list.name + " tags"} />
              </div>
            </div>
          ),
        },
        { ...actions, width: 96 },
      ] satisfies ColumnsType<SavedListSummaryView>,
    },
  };
}
