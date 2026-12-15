import { useDirectory } from "../directory/useDirectory";
import { ArchiveBadge, useDirectoryActions } from "../directory/DirectoryActions";
import { SavedTagSummary } from "../../shared/ui/SavedTagSummary";
import { useAtlasRouter } from "../../app/router";
import { useSavedWritesPaused } from "../../shared/feedback/SavedWritesPaused";
import { AtlasLink } from "../../app/AtlasLink";
import { navigateDestination } from "../../app/navigation";
import { encounterDestination } from "../../app/destinations";
import { usePageTitle } from "../../shared/browser/usePageTitle";
import { useQuery, useQueryClient, type QueryFilters } from "@tanstack/react-query";
import { Button } from "antd";
import type { ColumnType, ColumnsType } from "antd/es/table";
import { Plus } from "lucide-react";
import { type ReactNode, useState } from "react";
import {
  deleteEncounter,
  getEncounters,
  getEncounterSettings,
} from "../../api/atlasApi";
import type {
  EncounterSettingsView,
  EncounterIndexView as EncounterIndex,
  EncounterSummaryView,
} from "../../generated/atlas";
import { formatDate } from "../../shared/ui/formatDate";
import { IndexTable } from "../../shared/ui/tables/IndexTable";
import { EntityIndexPage } from "../../shared/ui/pages/EntityIndexPage";

import { encounterTurnText, setEncounterArchived } from "./encounterSummary";
import { CreateEncounterModal } from "./EncounterModals";
import { EncounterSettingsEditor } from "./EncounterSettingsEditor";
import { useEncounterSettingsOpening } from "./useEncounterSettingsOpening";
import { SettingsOpeningError } from "../../shared/ui/overlays/SettingsOpeningError";
import { useEncounterSettingsMutations } from "./useEncounterMutations";
type EncounterIndexViewProps = {
  route: Record<string, never>;
};
export function EncounterIndexView(_props: EncounterIndexViewProps) {
  const atlasRouter = useAtlasRouter();
  usePageTitle("Encounters");
  const paused = useSavedWritesPaused();
  const queryClient = useQueryClient();
  const [createOpen, setCreateOpen] = useState(false);
  const editing = useEncounterSettingsOpening("directory");
  const encounters = useQuery({ queryKey: ["encounters"], queryFn: getEncounters });
  const directory = useDirectory("encounters", encounters.data?.encounters);
  async function refresh(row: EncounterSummaryView) {
    const key = row.encounter_key;
    const affected: QueryFilters = {
      predicate: ({ queryKey: [kind, ref, target], state }) => {
        if (kind === "encounters") return true;
        if (kind === "encounter" || kind === "encounter-settings") return ref === key;
        // A pending resolution can still publish into the canonical cache. Once
        // bound, leave the route alone even if a new encounter reuses its slug.
        if (state.status !== "pending") return false;
        if (kind === "encounter-route") return ref === row.slug || ref === key;
        return kind === "settings-opening" && target === key;
      },
    };
    // Invalidation alone reuses an in-flight first read without cached data.
    await queryClient.cancelQueries(affected);
    await queryClient.invalidateQueries(affected);
  }
  const actions = useDirectoryActions({
    kind: "encounter",
    paused,
    query: encounters,
    rows: encounters.data?.encounters,
    keyOf: (row) => row.encounter_key,
    readError: () => queryClient.getQueryState(["encounters"])?.error,
    editing,
    focus: directory.focus,
    archive: async (row) => {
      await setEncounterArchived(row.encounter_key, !row.archived);
      await refresh(row);
    },
    remove: async (row) => {
      const receipt = await deleteEncounter(row.encounter_key);
      queryClient.removeQueries({
        predicate: (query) => {
          const [kind, ref] = query.queryKey;
          return (
            query.getObserversCount() === 0 &&
            ((kind === "encounter-settings" && ref === receipt.encounter_key) ||
              (kind === "encounter" && ref === receipt.encounter_key))
          );
        },
      });
      await refresh(row);
    },
    refresh,
    present: (row) =>
      !!queryClient
        .getQueryData<EncounterIndex>(["encounters"])
        ?.encounters.some((item) => item.encounter_key === row.encounter_key),
  });
  return (
    <EntityIndexPage
      actions={
        <Button
          disabled={paused || actions.pending}
          icon={<Plus size={16} />}
          onClick={() => setCreateOpen(true)}
          type="primary"
        >
          New encounter
        </Button>
      }
      className="encounter-index-view"
      overlays={
        <>
          {actions.dialog}
          {editing.data && (
            <EncounterIndexEditor
              key={editing.data.encounter.encounter_key}
              initialDetail={editing.data}
              open={editing.open}
              onClose={editing.close}
              afterClose={() => {
                editing.clear();
                directory.focus.restore();
              }}
            />
          )}
          <CreateEncounterModal
            open={createOpen}
            onCancel={() => setCreateOpen(false)}
            onCreated={(slug) => {
              setCreateOpen(false);
              navigateDestination(
                encounterDestination({
                  slug,
                }),
                undefined,
                atlasRouter,
              );
            }}
          />
        </>
      }
      {...directory.page}
      summary={directory.summary}
      title="Encounters"
    >
      {actions.notice}
      <SettingsOpeningError
        error={editing.error}
        title="Encounter settings could not load"
        onRetry={() => {
          editing.opener?.focus({ preventScroll: true });
          editing.retry();
        }}
      />
      <IndexTable
        {...encounterColumns(actions.actions)}
        dataSource={directory.visible}
        loading={encounters.isLoading || encounters.isFetching}
        locale={{
          emptyText: encounters.isLoading
            ? null
            : encounters.error && !encounters.data
              ? "Encounters unavailable"
              : directory.empty,
        }}
        onActivateRow={(encounter) =>
          navigateDestination(
            encounterDestination({
              slug: encounter.slug,
            }),
            undefined,
            atlasRouter,
          )
        }
        rowKey={(encounter) => encounter.encounter_key}
      />
    </EntityIndexPage>
  );
}
function EncounterIndexEditor({
  initialDetail,
  open,
  onClose,
  afterClose,
}: {
  initialDetail: EncounterSettingsView;
  open: boolean;
  onClose: () => void;
  afterClose: () => void;
}) {
  const encounterKey = initialDetail.encounter.encounter_key;
  const encounter = useQuery({
    queryKey: ["encounter-settings", encounterKey],
    queryFn: () => getEncounterSettings(encounterKey),
    staleTime: 20_000,
  });
  const mutations = useEncounterSettingsMutations(encounterKey);
  return (
    <EncounterSettingsEditor
      encounter={encounter.data ?? initialDetail}
      readError={encounter.error}
      retryRead={() => void encounter.refetch()}
      refreshing={encounter.isFetching}
      mutations={mutations}
      open={open}
      onClose={onClose}
      onDeleted={onClose}
      afterClose={afterClose}
    />
  );
}

function encounterColumns(renderActions: (row: EncounterSummaryView) => ReactNode) {
  const nameLink = (encounter: EncounterSummaryView) => (
    <span className="index-row-link__title">
      <AtlasLink {...encounterDestination({ slug: encounter.slug })}>
        {encounter.name}
      </AtlasLink>
      {encounter.archived && <ArchiveBadge />}
    </span>
  );
  const columns: ColumnsType<EncounterSummaryView> = [
    {
      title: "Name",
      minWidth: 240,
      dataIndex: "name",
      render: (_, encounter) => nameLink(encounter),
    },
    {
      title: "Tags",
      width: 220,
      render: (_, row) => (
        <SavedTagSummary tags={row.tags} label={row.name + " tags"} />
      ),
    },
    {
      title: "Turn",
      key: "turn",
      width: 260,
      render: (_, encounter) => encounterTurnText(encounter),
    },
    { title: "Participants", dataIndex: "participant_count", width: 120 },
    { title: "Updated", dataIndex: "updated_at", width: 180, render: formatDate },
  ];
  const actions: ColumnType<EncounterSummaryView> = {
    title: <span className="sr-only">Actions</span>,
    key: "actions",
    width: 112,
    render: (_, encounter) => renderActions(encounter),
  };
  return {
    columns: [...columns, actions],
    compact: {
      below: 1140,
      columns: [
        {
          title: "Name",
          dataIndex: "name",
          render: (_, encounter) => (
            <div className="index-row-summary">
              {nameLink(encounter)}
              <div className="index-row-summary__facts">
                {encounterTurnText(encounter) && (
                  <span>{encounterTurnText(encounter)}</span>
                )}
                <span>
                  {encounter.participant_count.toLocaleString()}{" "}
                  {encounter.participant_count === 1 ? "participant" : "participants"}
                </span>
                <SavedTagSummary
                  tags={encounter.tags}
                  label={encounter.name + " tags"}
                />
              </div>
            </div>
          ),
        },
        { ...actions, width: 96 },
      ] satisfies ColumnsType<EncounterSummaryView>,
    },
  };
}
