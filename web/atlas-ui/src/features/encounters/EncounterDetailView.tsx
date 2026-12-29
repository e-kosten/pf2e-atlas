import { encounterKeys } from "../../shared/queries/savedQueries";
import { readEncounterReview, reviewGuards } from "./reviewSnapshot";
import { useRouter } from "@tanstack/react-router";
import { useContextualBack } from "../../app/contextualBack";
import { EntityActionsMenu } from "../../shared/ui/actions/EntityActionsMenu";
import { canFocusTabElement } from "../../app/DesktopTabContext";
import { CopyEntityLink } from "../../app/CopyEntityLink";
import { useSavedWritesPaused } from "../../shared/feedback/SavedWritesPaused";
import { WorkspaceContextBar } from "../../shared/layout/WorkspaceContextBar";
import {
  referenceQueryMeta,
  refreshPublishedReference,
} from "../../shared/queries/referenceQueries";
import { restoreOverlayFocus } from "../../shared/ui/overlays/restoreOverlayFocus";
import { EncounterRecoveryModal } from "./EncounterRecoveryModal";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { navigateDestination } from "../../app/navigation";
import { encountersDestination } from "../../app/destinations";
import { EncounterModalProvider } from "./EncounterModal";
import { usePageTitle } from "../../shared/browser/usePageTitle";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, Grid, Spin } from "antd";
import { Dice5, Play } from "lucide-react";
import { useLayoutEffect, useRef, useState } from "react";
import { getEncounterConditionDefinitions } from "../../api/atlasApi";
import { useEncounterStrike } from "./useEncounterStrike";
import { useArchiveError } from "../directory/archiveAction";
import { ArchiveBadge } from "../directory/DirectoryActions";
import { useEncounterMutations } from "./useEncounterMutations";
import { useEncounterQuery } from "./useEncounterQuery";
import { EncounterInspectorPane } from "./EncounterInspectorPane";
import { EncounterSettingsEditor } from "./EncounterSettingsEditor";
import { useEncounterSettingsOpening } from "./useEncounterSettingsOpening";
import { SettingsOpeningError } from "../../shared/ui/overlays/SettingsOpeningError";
import { EncounterTurnReview } from "./EncounterTurnReview";
import { useEncounterTurnReview } from "./useEncounterTurnReview";
import { EncounterRosterPane } from "./EncounterRosterPane";
import {
  EncounterDifficulty,
  type EncounterDifficultyProps,
} from "./EncounterDifficulty";
import { InitiativeRollModal } from "./InitiativeRollModal";
import { WorkspaceLayout } from "../../shared/layout/WorkspaceLayout";
import { useRecordPreview } from "../../shared/records/useRecordPreview";
type EncounterDetailViewProps = {
  route: { slug: string };
  onCloseDirectEditor?: (slug: string) => void;
};
const ENCOUNTER_WIDTH_SPECS = {
  filter: { defaultWidth: 360, minWidth: 300 },
  results: { defaultWidth: 620, minWidth: 420 },
  detail: { defaultWidth: 360, minWidth: 320 },
};
export function EncounterDetailView(props: EncounterDetailViewProps) {
  return <EncounterDetail key={props.route.slug} {...props} />;
}
function EncounterDetail({ route, onCloseDirectEditor }: EncounterDetailViewProps) {
  const atlasRouter = useRouter();
  const client = useQueryClient();
  const screens = Grid.useBreakpoint();
  const narrow = screens.md === false;
  const [participantOpen, setParticipantOpen] = useState(false);
  const host = useRef<HTMLDivElement>(null);
  const settingsTrigger = useRef<HTMLButtonElement>(null);
  const recoveryTrigger = useRef<HTMLElement | null>(null);
  const rosterPosition = useRef({ page: 0, pane: 0 });
  const [removalKey, setRemovalKey] = useState<string | null>(null);
  const removedParticipantFocus = useRef<{
    key: string;
    index: number;
    actions: Element | null;
  } | null>(null);
  const focusDestination = useRef<"participant" | "roster" | null>(null);
  const followAfterRefresh = useRef(false);
  function focusParticipant() {
    host.current
      ?.querySelector<HTMLElement>(".encounter-record-pane")
      ?.focus({ preventScroll: true });
    const toolbar = host.current?.querySelector(".encounter-mobile-navigation");
    if (toolbar) {
      const bounds = toolbar.getBoundingClientRect();
      if (bounds.top < 0 || bounds.bottom > window.innerHeight)
        toolbar.scrollIntoView({ block: "nearest" });
    }
  }
  useLayoutEffect(() => {
    const destination = focusDestination.current;
    if (!destination) return;
    focusDestination.current = null;
    if (destination === "participant") {
      focusParticipant();
    } else {
      const pane = host.current?.querySelector<HTMLElement>(
        ".encounter-roster__participants",
      );
      if (pane) pane.scrollTop = rosterPosition.current.pane;
      window.scrollTo({ top: rosterPosition.current.page });
      host.current
        ?.querySelector<HTMLElement>("[data-participant-key][aria-pressed=true]")
        ?.focus({ preventScroll: true });
    }
  }, [participantOpen, narrow]);
  const [selectedParticipantKey, setSelectedParticipantKey] = useState<string | null>(
    null,
  );
  const [directEditorOpen, setDirectEditorOpen] = useState(!!onCloseDirectEditor);
  const editing = useEncounterSettingsOpening("runner");
  const closeEditor = (slug?: string) => {
    if (directEditorOpen) {
      setDirectEditorOpen(false);
      onCloseDirectEditor?.(slug ?? encounter.data?.encounter.slug ?? route.slug);
    } else {
      editing.close();
    }
  };
  const [recoveryMode, setRecoveryMode] = useState<
    "reset_encounter" | "rest_overnight" | { participantKey: string } | null
  >(null);
  const closeRecovery = () => {
    setRecoveryMode(null);
    restoreOverlayFocus(recoveryTrigger.current, null);
  };
  const [initiativeOpen, setInitiativeOpen] = useState(false);
  const initiativeOpener = useRef<HTMLElement>(null);
  const encounter = useEncounterQuery(route.slug);
  const encounterKey = encounter.data?.encounter.encounter_key;
  useLayoutEffect(() => {
    const removal = removedParticipantFocus.current;
    const participants = encounter.data?.participants;
    if (
      !removal ||
      !participants ||
      participants.some((p) => p.participant_key === removal.key)
    )
      return;
    removedParticipantFocus.current = null;
    // Only restore focus lost with the removed row. A user may have moved to
    // another control while the write or its canonical refresh was pending.
    if (
      document.activeElement !== document.body &&
      !removal.actions?.contains(document.activeElement)
    )
      return;
    const neighbor = participants[Math.min(removal.index, participants.length - 1)];
    const target = neighbor
      ? Array.from(
          host.current?.querySelectorAll<HTMLElement>("[data-participant-key]") ?? [],
        ).find((element) => element.dataset.participantKey === neighbor.participant_key)
      : host.current?.querySelector<HTMLElement>(
          ".encounter-roster__management button",
        );
    target?.focus({ preventScroll: true });
  }, [encounter.data]);
  usePageTitle(encounter.data?.encounter.name ?? "Encounter");
  const mutations = useEncounterMutations(route.slug, encounterKey);
  const archiveError = useArchiveError(
    mutations.errorKind === "archive" ? mutations.error : null,
    mutations.archiveTarget,
    encounter.error || mutations.refreshError
      ? undefined
      : encounter.data?.encounter.archived,
    mutations.clearArchiveError,
  );
  const [openedSettings, setOpenedSettings] = useState(false);
  const showPreparedSettings = editing.open && (openedSettings || !mutations.pending);
  if (showPreparedSettings !== openedSettings) setOpenedSettings(showPreparedSettings);
  const preparingSettings =
    editing.preparing || (editing.open && !showPreparedSettings);
  const editEncounterOpen =
    showPreparedSettings || (directEditorOpen && !!encounterKey);
  const strikes = useEncounterStrike({
    encounterRef: encounterKey ?? route.slug,
    revision: encounter.data?.revision ?? 0,
    generation: encounter.data?.artifact_generation ?? null,
    participants: encounter.data?.participants ?? [],
    mutations,
  });
  const paused = useSavedWritesPaused();
  const mutationDisabled =
    paused ||
    mutations.pending ||
    !!mutations.refreshError ||
    !!encounter.error ||
    !encounter.data;
  const selected =
    encounter.data?.participants.find(
      (participant) => participant.participant_key === selectedParticipantKey,
    ) ??
    encounter.data?.participants.find(
      (participant) =>
        participant.participant_key === encounter.data?.current_turn_participant_key,
    ) ??
    encounter.data?.participants[0];
  const conditionDefinitions = useQuery({
    meta: referenceQueryMeta,
    queryKey: [
      "encounter-condition-definitions",
      encounterKey,
      selected?.participant_key,
      encounter.data?.artifact_generation,
      encounter.data?.revision.toString(),
    ],
    queryFn: ({ signal, client }) => {
      const { revision, artifact_generation: generation } = encounter.data!;
      return readEncounterReview(
        client,
        encounterKey!,
        revision,
        generation ?? null,
        () =>
          getEncounterConditionDefinitions(
            encounterKey!,
            selected!.participant_key,
            signal,
            reviewGuards(revision, generation ?? null),
          ),
      );
    },
    retry: false,
    enabled: !!encounterKey && !!selected,
    placeholderData: (previous, previousQuery) =>
      previousQuery &&
      previousQuery.queryKey[1] === encounterKey &&
      previousQuery.queryKey[2] === selected?.participant_key &&
      previousQuery.queryKey[3] === encounter.data?.artifact_generation
        ? previous
        : undefined,
  });
  const recordPreview = useRecordPreview({
    encounterRef: encounterKey ?? route.slug,
    identity: selected?.participant_key ?? "",
    generation: encounter.data?.artifact_generation ?? null,
    parentRecordKey: selected?.record_key,
    conditions: selected?.conditions,
    encounterRevision: encounter.data?.revision,
    presentation: selected?.presentation,
    reloadEncounter: () => encounter.refetch({ throwOnError: true }),
  });
  function returnToRoster() {
    focusDestination.current = "roster";
    setParticipantOpen(false);
    recordPreview.closeForNavigation();
  }
  const participantHistory = useContextualBack(
    (key: string | null) => {
      if (key === null) {
        returnToRoster();
      } else if (
        encounter.data?.participants.some(
          (participant) => participant.participant_key === key,
        )
      ) {
        revealParticipant(key, false);
      } else {
        returnToRoster();
      }
    },
    () => (participantOpen ? selectedParticipantKey : null),
  );
  function revealParticipant(key: string, interactive = true) {
    if (interactive && narrow && !participantOpen) participantHistory.enter(null, key);
    setSelectedParticipantKey(key);
    recordPreview.closeForNavigation();
    setParticipantOpen(true);
    if (narrow) {
      if (!participantOpen) {
        rosterPosition.current = {
          page: window.scrollY,
          pane:
            host.current?.querySelector(".encounter-roster__participants")?.scrollTop ??
            0,
        };
      }
      if (participantOpen) focusParticipant();
      else focusDestination.current = "participant";
    }
  }
  const followTurn = (view: typeof encounter.data) => {
    if (view?.current_turn_participant_key) {
      revealParticipant(view.current_turn_participant_key, false);
      const reader = host.current?.querySelector<HTMLElement>(".encounter-record-pane");
      if (reader) reader.scrollTop = 0;
      followAfterRefresh.current = false;
    }
  };
  const advanceTurn = async (expectedRevision: number) => {
    // Pin the outgoing inspector before the canonical current turn changes.
    if (encounter.data?.current_turn_participant_key)
      setSelectedParticipantKey(encounter.data.current_turn_participant_key);
    try {
      const result = await mutations.run({ kind: "advance", expectedRevision });
      if (result.active && "boundary_key" in result.receipt)
        return { receipt: result.receipt, refreshed: result.refreshed };
    } catch {
      await turnReview.refresh();
    }
  };
  const turnReview = useEncounterTurnReview({
    enabled: !!encounterKey,
    encounterRef: encounterKey ?? route.slug,
    mutations,
    onAdvance: advanceTurn,
    onPresent: (participantKey, event) => {
      setSelectedParticipantKey(participantKey);
      setParticipantOpen(true);
      recordPreview.close();
      focusDestination.current = null;
      if (event === "start") {
        const reader = host.current?.querySelector<HTMLElement>(
          ".encounter-record-pane",
        );
        if (reader) reader.scrollTop = 0;
      }
    },
    onFinish: () =>
      followTurn(
        client.getQueryData<typeof encounter.data>(["encounter", encounterKey]),
      ),
    expectedRevision: encounter.data?.revision ?? 0,
    generation: encounter.data?.artifact_generation ?? null,
  });
  const disabled = mutationDisabled || turnReview.preparing;
  const needsInitiative =
    turnReview.data?.next_turn_unavailable_reason === "no_initiative_participants";
  const canRollInitiative = encounter.data?.participants.some(
    (row) =>
      row.participant_kind !== "pc" && row.participant_kind !== "initiative_entry",
  );
  const rollInitiativeAction = (inInspector: boolean) => (
    <Button
      type={inInspector ? "primary" : "text"}
      disabled={disabled || !canRollInitiative}
      icon={<Dice5 size={14} aria-hidden="true" />}
      onClick={(event) => {
        initiativeOpener.current = event.currentTarget;
        setInitiativeOpen(true);
      }}
    >
      Roll initiative
    </Button>
  );
  const turnAction = (
    <Button
      disabled={
        disabled ||
        !encounter.data?.participants.length ||
        turnReview.placeholder ||
        !!turnReview.data?.next_turn_unavailable_reason
      }
      loading={turnReview.preparing ? { delay: 200 } : false}
      icon={<Play size={14} aria-hidden="true" />}
      type="primary"
      onClick={() => void turnReview.begin()}
    >
      {encounter.data?.current_turn_participant_key ? "Next turn" : "Start turn"}
    </Button>
  );
  const encounterSummary = encounter.data?.encounter ?? null;
  const difficulty: EncounterDifficultyProps | undefined = encounter.data
    ? {
        encounterKey: encounter.data.encounter.encounter_key,
        artifactGeneration: encounter.data.artifact_generation,
        revision: encounter.data.revision,
        value: encounter.data.difficulty,
        onPreview: mutations.previewDifficulty,
        onReference: recordPreview.open,
        disabled: mutationDisabled,
        onSave: async (reference) => {
          await mutations.run({
            kind: "difficulty",
            request: {
              expected_revision: encounter.data!.revision,
              reference,
            },
          });
        },
      }
    : undefined;
  const recovery =
    mutations.refreshError &&
    !(editEncounterOpen && mutations.errorKind === "metadata") ? (
      <ErrorNotice
        error={mutations.refreshError}
        outcome={mutations.refreshOutcome}
        type="warning"
        title={mutations.refreshMessage}
        action={
          <Button
            loading={mutations.pending}
            disabled={mutations.pending}
            onClick={() =>
              void mutations.retryRefresh().then((view) => {
                if (
                  !view ||
                  turnReview.resumeAfterEncounterRefresh(view.encounter.encounter_key)
                )
                  return;
                if (followAfterRefresh.current) followTurn(view);
                else if (turnReview.open) void turnReview.refresh();
              })
            }
          >
            Retry encounter refresh
          </Button>
        }
      />
    ) : null;
  return (
    <EncounterModalProvider area={host}>
      <div
        ref={host}
        onFocusCapture={(event) => {
          const removal = removedParticipantFocus.current;
          if (removal && !removal.actions?.contains(event.target))
            removedParticipantFocus.current = null;
        }}
        className={`encounter-detail-view${participantOpen ? " encounter-detail-view--participant" : ""}`}
      >
        <div>
          <WorkspaceContextBar
            title={
              encounterSummary?.archived ? (
                <>
                  {encounterSummary.name}
                  <ArchiveBadge />
                </>
              ) : (
                (encounterSummary?.name ?? "Encounter")
              )
            }
            actions={
              encounterSummary && (
                <CopyEntityLink
                  primary={!editEncounterOpen && !onCloseDirectEditor}
                  kind="encounter"
                  identity={encounterSummary.encounter_key}
                  title={encounterSummary.name}
                  actions={(copy) => (
                    <EntityActionsMenu
                      label="Encounter actions"
                      trigger={settingsTrigger}
                      disabled={disabled}
                      loading={preparingSettings}
                      items={[
                        { key: "edit", label: "Edit encounter", disabled },
                        ...(copy && !editEncounterOpen && !onCloseDirectEditor
                          ? [{ key: "copy", label: "Copy link" }]
                          : []),
                        { type: "divider" },
                        {
                          key: "archive",
                          label: encounterSummary.archived
                            ? "Restore encounter"
                            : "Archive encounter",
                          disabled,
                        },
                        { key: "rest", label: "Rest overnight", disabled },
                        { key: "reset", label: "Reset encounter", disabled },
                      ]}
                      onAction={(key, opener) => {
                        recoveryTrigger.current = opener;
                        if (key === "copy") {
                          copy?.();
                        } else if (key === "archive") {
                          void mutations
                            .run({
                              kind: "archive",
                              archived: !encounterSummary.archived,
                            })
                            .catch(() => {
                              // The mutation owner presents the failure and refreshes uncertain writes.
                            })
                            .finally(() =>
                              restoreOverlayFocus(
                                () => (canFocusTabElement(opener) ? opener : null),
                                undefined,
                              ),
                            );
                        } else if (key === "edit") {
                          if (encounterKey) {
                            mutations.clearSettingsError();
                            editing.begin(encounterKey, opener);
                          }
                        } else {
                          setRecoveryMode(
                            key === "rest" ? "rest_overnight" : "reset_encounter",
                          );
                        }
                      }}
                    />
                  )}
                />
              )
            }
          />
          <SettingsOpeningError
            error={editing.error}
            title="Encounter settings could not load"
            onRetry={() => {
              settingsTrigger.current?.focus({ preventScroll: true });
              editing.retry();
            }}
          />
          {encounter.error && !mutations.refreshError && !editEncounterOpen && (
            <ErrorNotice
              error={encounter.error}
              title={
                encounter.data
                  ? "Encounter could not refresh"
                  : "Encounter could not load"
              }
              description={
                encounter.data ? "Previously loaded encounter shown." : undefined
              }
              action={
                <Button
                  loading={encounter.isFetching}
                  onClick={() => void encounter.refetch()}
                >
                  Retry encounter
                </Button>
              }
            />
          )}
          {recovery}
          {turnReview.error && !turnReview.open && !encounter.error && (
            <ErrorNotice
              error={turnReview.error}
              compact
              title="Turn reminders unavailable"
              action={
                <Button
                  loading={turnReview.loading}
                  onClick={() => void turnReview.refresh()}
                >
                  Retry turn review
                </Button>
              }
            />
          )}
          {archiveError && !mutations.refreshError && (
            <ErrorNotice
              error={archiveError}
              title="Archive change could not be confirmed"
            />
          )}
          {mutations.errorMessage &&
            ["turn", "advance", "reorder", "participant", "add-party"].includes(
              mutations.errorKind ?? "",
            ) && (
              <ErrorNotice
                error={mutations.error}
                title={
                  mutations.errorKind === "reorder"
                    ? "Roster order could not be changed"
                    : mutations.errorKind === "participant"
                      ? "Participant could not be updated"
                      : mutations.errorKind === "add-party"
                        ? "Party could not be added"
                        : "Turn could not be changed"
                }
                description={mutations.errorMessage}
              />
            )}
        </div>
        {narrow && participantOpen && (
          <div className="encounter-mobile-navigation">
            <Button
              onClick={() => {
                if (!participantHistory.back()) returnToRoster();
              }}
            >
              Back to roster
            </Button>
            {needsInitiative &&
            canRollInitiative &&
            !encounter.data?.current_turn_participant_key
              ? rollInitiativeAction(true)
              : turnAction}
          </div>
        )}
        {!encounter.data && encounter.isPending && (
          <div className="detail-empty" role="status" aria-label="Loading encounter">
            <Spin delay={250} />
          </div>
        )}
        {encounter.data && (
          <WorkspaceLayout
            filterHeaderActions={difficulty && <EncounterDifficulty {...difficulty} />}
            filter={
              <EncounterRosterPane
                onRefreshAddition={async () => {
                  const result = await encounter.refetch();
                  if (!result.isSuccess) return;
                  const latest = result.data;
                  if (
                    latest.artifact_generation !== encounter.data?.artifact_generation
                  ) {
                    await refreshPublishedReference(client, false);
                  } else if (latest.revision === encounter.data?.revision) {
                    await client.invalidateQueries({
                      queryKey: encounterKeys.comparisons(
                        latest.encounter.encounter_key,
                      ),
                    });
                  }
                }}
                key={encounter.data.encounter.encounter_key}
                pending={mutations.pending}
                encounterSummary={encounterSummary ?? undefined}
                encounterRevision={encounter.data.revision}
                difficulty={difficulty}
                removingKey={
                  mutations.pending && mutations.errorKind === "remove"
                    ? removalKey
                    : null
                }
                removeError={
                  mutations.errorKind === "remove" &&
                  mutations.errorMessage &&
                  removalKey
                    ? { participantKey: removalKey, message: mutations.errorMessage }
                    : undefined
                }
                onRoll={async (request) => {
                  const result = await mutations.run({ kind: "initiative", request });
                  if (!("rolls" in result.receipt))
                    throw new Error("Missing roll receipt");
                  return result.receipt;
                }}
                rollInitiativeAction={rollInitiativeAction(false)}
                recovery={recovery}
                disabled={disabled}
                error={
                  mutations.errorKind === "add-record"
                    ? mutations.errorMessage
                    : undefined
                }
                currentTurnParticipantKey={
                  encounter.data?.current_turn_participant_key ?? null
                }
                loading={encounter.isLoading}
                onAddRecord={async (encounterKey, request) => {
                  const result = await mutations.run({
                    kind: "add-record",
                    encounterKey,
                    request,
                  });
                  return result.active && result.refreshed;
                }}
                onAddParty={async (request) => {
                  await mutations.run({ kind: "add-party", request });
                }}
                initiativeEntryError={
                  mutations.errorKind === "add-initiative-entry"
                    ? mutations.errorMessage
                    : undefined
                }
                onAddInitiativeEntry={async (request) => {
                  const result = await mutations.run({
                    kind: "add-initiative-entry",
                    request: {
                      ...request,
                      expected_revision: encounter.data!.revision,
                    },
                  });
                  return result.active;
                }}

                turnAction={turnAction}
                needsInitiative={needsInitiative}
                onRemove={(participant, opener) => {
                  if (removedParticipantFocus.current) return;
                  setRemovalKey(participant.participant_key);
                  removedParticipantFocus.current = {
                    key: participant.participant_key,
                    index: encounter.data!.participants.findIndex(
                      (p) => p.participant_key === participant.participant_key,
                    ),
                    actions: opener.closest(".encounter-roster__actions"),
                  };
                  void mutations
                    .run({
                      kind: "remove",
                      participantKey: participant.participant_key,
                    })
                    .catch(() => {
                      removedParticipantFocus.current = null;
                      // The mutation owner retains the row and displays the failure.
                    });
                }}
                onSelect={revealParticipant}
                onReorder={async (participantKey, targetParticipantKey, placement) => {
                  const result = await mutations.run({
                    kind: "reorder",
                    request: {
                      participant_key: participantKey,
                      target_participant_key: targetParticipantKey,
                      placement,
                    },
                  });
                  return result.active && result.refreshed;
                }}
                onSetTurn={(participant) => {
                  followAfterRefresh.current = true;
                  void mutations
                    .run({ kind: "turn", participantKey: participant.participant_key })
                    .then((result) => {
                      if (result.active && result.refreshed) followTurn(result.view);
                    })
                    .catch(() => {
                      followAfterRefresh.current = false;
                    });
                }}
                onUpdate={(participantKey, request) =>
                  mutations.run({ kind: "participant", participantKey, request })
                }
                participants={encounter.data?.participants ?? []}
                selectedParticipantKey={selected?.participant_key ?? null}
                slug={encounterSummary?.encounter_key ?? route.slug}
              />
            }
            results={
              <EncounterInspectorPane
                onReset={
                  selected
                    ? () => {
                        recoveryTrigger.current =
                          document.activeElement instanceof HTMLElement
                            ? document.activeElement
                            : null;
                        setRecoveryMode({ participantKey: selected.participant_key });
                      }
                    : undefined
                }
                currentTurnKey={encounter.data?.current_turn_participant_key}
                onTurnResources={async (participant, action) => {
                  if (!encounter.data) return;
                  await mutations.run({
                    kind: "turn-resources",
                    participantKey: participant.participant_key,
                    request: {
                      expected_encounter_revision: encounter.data.revision,
                      turn_key: participant.turn_resources?.turn_key ?? null,
                      action,
                    },
                  });
                }}
                onBeginStrike={strikes.launch}
                onPrepareStrike={strikes.prepare}
                renderStrikeContext={strikes.renderContext}
                onConditionRecovery={async (request) => {
                  const result = await mutations.run({
                    kind: "condition-lifecycle",
                    request,
                  });
                  if (!("check" in result.receipt))
                    throw new Error("Recovery result unavailable.");
                  return result.receipt;
                }}
                onResolveHpLifecycle={async (request) => {
                  const result = await mutations.run({
                    kind: "resolve-hp-lifecycle",
                    request,
                  });
                  return result.active && result.refreshed;
                }}
                encounterKey={encounterKey ?? route.slug}
                artifactGeneration={encounter.data?.artifact_generation ?? null}
                encounterRevision={encounter.data?.revision ?? 0}
                pending={mutations.pending}
                recovery={recovery}
                spellError={
                  mutations.errorKind === "spell" ? mutations.errorMessage : undefined
                }
                onAdjustment={async (participantKey, request) => {
                  const result = await mutations.run({
                    kind: "gm-adjustment",
                    participantKey,
                    request,
                  });
                  return { active: result.active, refreshed: result.refreshed };
                }}
                onManualTracker={async (participantKey, request) => {
                  const result = await mutations.run({
                    kind: "manual-tracker",
                    participantKey,
                    request,
                  });
                  return { active: result.active, refreshed: result.refreshed };
                }}
                onAbilityState={async (ability, action) => {
                  const participant = selected;
                  if (!participant || !encounter.data) return false;
                  const result = await mutations.run({
                    kind: "ability-state",
                    participantKey: participant.participant_key,
                    request: {
                      expected_encounter_revision: encounter.data.revision,
                      expected_participant_revision: participant.revision,
                      navigation: ability.navigation,
                      rule_ordinal: ability.rule_ordinal,
                      action,
                    },
                  });
                  return result.active && result.refreshed;
                }}
                onSpellAction={async (participant, action, expectedRevision) => {
                  try {
                    const result = await mutations.run({
                      kind: "spell",
                      participantKey: participant.participant_key,
                      request: {
                        expected_revision: expectedRevision ?? participant.revision,
                        action,
                      },
                    });
                    return result.active && result.refreshed;
                  } catch {
                    return false;
                  }
                }}
                onHpAction={async (participant, action) => {
                  const result = await mutations.run({
                    kind: "hp",
                    participantKey: participant.participant_key,
                    request: {
                      expected_revision: participant.revision,
                      action,
                    },
                  });
                  return result.active && result.refreshed;
                }}
                disabled={disabled}
                conditionsDisabled={
                  conditionDefinitions.isPending ||
                  conditionDefinitions.isPlaceholderData ||
                  !!conditionDefinitions.error
                }
                conditionError={conditionDefinitions.error}
                errorKind={mutations.errorKind}
                onRetryConditions={() => void conditionDefinitions.refetch()}
                error={mutations.errorMessage}
                onAddCondition={async ({
                  participant_key: participantKey,
                  ...request
                }) => {
                  const result = await mutations.run({
                    kind: "add-condition",
                    participantKey,
                    request,
                  });
                  return result.active && result.refreshed;
                }}
                onRemoveCondition={async (
                  participantKey,
                  conditionId,
                  expectedRevision,
                ) => {
                  const result = await mutations.run({
                    kind: "remove-condition",
                    participantKey,
                    conditionId,
                    expectedRevision,
                  });
                  return result.active && result.refreshed;
                }}
                onPreviewCondition={mutations.previewCondition}
                onResolveDrained={async (request) => {
                  const result = await mutations.run({
                    kind: "resolve-drained",
                    request,
                  });
                  return result.active && result.refreshed;
                }}
                onLifeSettings={async (participantKey, settings) => {
                  const result = await mutations.run({
                    kind: "life-settings",
                    participantKey,
                    request: {
                      expected_encounter_revision: encounter.data!.revision,
                      ...settings,
                    },
                  });
                  return result.active && result.refreshed;
                }}
                onRecoverPersistent={async (request) => {
                  const result = await mutations.run({
                    kind: "persistent-recovery",
                    request,
                  });
                  if (!("success" in result.receipt))
                    throw new Error("Recovery result unavailable.");
                  return result.receipt;
                }}
                onUpdate={async (participantKey, request) => {
                  const result = await mutations.run({
                    kind: "participant",
                    participantKey,
                    request,
                  });
                  return (
                    result.active &&
                    (result.refreshed ||
                      selected?.participant_kind === "initiative_entry")
                  );
                }}
                onUpdateCondition={async (
                  participantKey,
                  { condition_id: conditionId, ...request },
                ) => {
                  const result = await mutations.run({
                    kind: "update-condition",
                    participantKey,
                    conditionId,
                    request,
                  });
                  return result.active && result.refreshed;
                }}
                participant={selected}
                participants={encounter.data?.participants ?? []}
                conditionDefinitions={conditionDefinitions.data?.conditions ?? []}
                damageTypes={conditionDefinitions.data?.damage_types ?? []}
                standardRecoveryDc={
                  conditionDefinitions.data?.standard_persistent_recovery_dc
                }
                preview={recordPreview}
              />
            }
            collapsiblePanes={[]}
            labels={{
              filter: encounterSummary
                ? `Roster (${encounterSummary.participant_count})`
                : "Roster",
              results: "Participant",
            }}
            selectedRecordKey={
              selected?.record_key ?? selected?.participant_key ?? null
            }
            widthSpecs={ENCOUNTER_WIDTH_SPECS}
          />
        )}
        <EncounterTurnReview
          key={turnReview.contextKey}
          open={turnReview.open}
          event={turnReview.event}
          hasNext={turnReview.hasNext}
          boundaryKey={turnReview.boundaryKey}
          data={turnReview.data}
          participants={encounter.data?.participants ?? []}
          pending={mutations.pending}
          disabled={disabled}
          loading={turnReview.loading}
          error={turnReview.error}
          actionError={
            mutations.errorKind === "remove-condition"
              ? mutations.errorMessage
              : undefined
          }
          recovery={recovery}
          receipt={turnReview.receipt}
          outcomes={turnReview.outcomes}
          onRetry={() => void turnReview.refresh()}
          onCancel={turnReview.close}
          afterClose={() => {
            if (!turnReview.open)
              restoreOverlayFocus(
                host.current?.querySelector<HTMLElement>(".encounter-record-pane") ??
                  null,
                null,
              );
          }}
          encounterRef={encounterKey ?? route.slug}
          generation={encounter.data?.artifact_generation ?? null}
          onLifecycle={async (request) => {
            const receipt = await turnReview.execute({
              kind: "condition-lifecycle",
              request,
            });
            if (!receipt || !("check" in receipt))
              throw new Error("Condition result unavailable.");
            return receipt;
          }}
          onApplyPersistent={async (request) => {
            const receipt = await turnReview.execute({
              kind: "persistent-damage",
              request,
            });
            if (!receipt || !("groups" in receipt))
              throw new Error("Damage result unavailable.");
            return receipt;
          }}
          onRecoverPersistent={async (request) => {
            const receipt = await turnReview.execute({
              kind: "persistent-recovery",
              request,
            });
            if (!receipt || !("success" in receipt))
              throw new Error("Recovery result unavailable.");
            return receipt;
          }}
          onRemoveTracker={(reminder) => {
            const participant = encounter.data?.participants.find(
              (p) => p.participant_key === reminder.participant_key,
            );
            if (!participant) return Promise.resolve();
            return turnReview.execute({
              kind: "manual-tracker",
              participantKey: reminder.participant_key,
              request: {
                expected_encounter_revision: turnReview.data!.expected_revision,
                expected_participant_revision: participant.revision,
                action: { kind: "remove", tracker_key: reminder.tracker_key },
              },
            });
          }}
          onRemove={(reminder) =>
            turnReview.execute({
              kind: "remove-condition",
              participantKey: reminder.participant_key,
              conditionId: reminder.condition_id,
              expectedRevision: turnReview.data!.expected_revision,
            })
          }
        />
        {recoveryMode && encounter.data && (
          <EncounterRecoveryModal
            encounter={encounter.data}
            mode={recoveryMode}
            mutations={mutations}
            onClose={closeRecovery}
          />
        )}
        {encounter.data && (editEncounterOpen || (editing.data && !editing.open)) && (
          <EncounterSettingsEditor
            encounter={encounter.data}
            readError={encounter.error}
            retryRead={() => void encounter.refetch()}
            refreshing={encounter.isFetching}
            afterClose={editing.clear}
            mutations={mutations}
            disabled={disabled}
            open={editEncounterOpen}
            onClose={closeEditor}
            onDeleted={() =>
              navigateDestination(encountersDestination(), undefined, atlasRouter)
            }
          />
        )}
        {initiativeOpen && encounter.data && (
          <InitiativeRollModal
            onSetTotal={async (key, value) => {
              const participant = encounter.data?.participants.find(
                (p) => p.participant_key === key,
              );
              if (!participant) throw new Error("Participant unavailable");
              await mutations.run({
                kind: "participant",
                participantKey: key,
                request: {
                  expected_revision: participant.revision,
                  initiative: value ?? null,
                },
              });
            }}
            encounterKey={encounter.data.encounter.encounter_key}
            participants={encounter.data.participants.filter(
              (row) => row.participant_kind !== "initiative_entry",
            )}
            disabled={disabled}
            onClose={() => {
              if (mutations.pending) return;
              setInitiativeOpen(false);
              restoreOverlayFocus(() => {
                const opener = initiativeOpener.current;
                if (canFocusTabElement(opener)) return opener;
                return (
                  host.current?.querySelector<HTMLButtonElement>(
                    ".encounter-mobile-navigation button:last-child:not(:disabled)",
                  ) ?? null
                );
              }, undefined);
            }}
            onRoll={async (request) => {
              const result = await mutations.run({ kind: "initiative", request });
              if (!("rolls" in result.receipt)) throw new Error("Missing roll receipt");
              return result.receipt;
            }}
          />
        )}
      </div>
    </EncounterModalProvider>
  );
}
