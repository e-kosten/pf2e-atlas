import { useRouter } from "@tanstack/react-router";
import {
  encounterDirectoryQuery,
  refreshOpenEncounter,
} from "../encounters/encounterQueries";
import { SavedTagField } from "../saved-tags/SavedTagField";
import { normalizeTags } from "../../shared/savedTags";
import { useConfirmDangerAction } from "../../shared/ui/actions/useConfirmDangerAction";
import { literalInputProps } from "../../shared/ui/forms/literalInputProps";
import { searchableSelectProps } from "../../shared/ui/pickers/searchableSelectProps";
import { AtlasApiError, isUnconfirmedMutation } from "../../api/apiError";
import {
  MarkdownEditor,
  type MarkdownEditorHandle,
} from "../../shared/documents/MarkdownEditor";
import { useSavedWritesPaused } from "../../shared/feedback/SavedWritesPaused";
import { useCreatureScenario } from "../../shared/records/CreatureScenarioChoices";
import {
  EncounterAddDifficulty,
  encounterRecordAddition,
  recordAdditionRequest,
  useEncounterAddition,
  type EncounterRecordAddForm,
} from "../encounters/EncounterAddDifficulty";
import { referenceQueryMeta } from "../../shared/queries/referenceQueries";
import { difficultySummary } from "../encounters/EncounterDifficulty";
import { EncounterRecordAdjustment } from "../encounters/EncounterRecordAdjustment";
import { AtlasModal as Modal } from "../../shared/ui/overlays/AtlasModal";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  App,
  Button,
  ConfigProvider,
  Form,
  Input,
  InputNumber,
  Select,
  Tabs,
  Typography,
  type InputRef,
  type RefSelectProps,
} from "antd";
import { ListPlus, Plus } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import {
  addEncounterRecordParticipant,
  addSavedListItem,
  createEncounterWithAddition,
  previewDraftEncounterAddition,
  createSavedList,
  getCreatureAdditionContext,
} from "../../api/atlasApi";
import { encounterDestination, listDestination } from "../../app/destinations";
import {
  destinationHref,
  isPrimaryActivation,
  navigateDestination,
} from "../../app/navigation";
import type {
  CreateEncounterWithAdditionRequest,
  RecordSummaryView,
} from "../../generated/atlas";
import { PaneIconButton } from "../../shared/ui/actions/PaneAction";
import { encounterKeys } from "../../shared/queries/savedQueries";
import { CheckListDirectory } from "../lists/CheckListDirectory";
import { listNameConflictHelp } from "../lists/listNameConflict";
import { invalidateSavedListQueries, useSavedLists } from "../lists/savedListQueries";

type DestinationKind = "list" | "encounter";
type Destination = { key: string; name: string; slug: string };

export function AddToRecordButton({
  recordKey,
  record,
  encounterOnly = false,
}: {
  recordKey: string;
  record?: RecordSummaryView;
  encounterOnly?: boolean;
}) {
  const paused = useSavedWritesPaused();
  const { componentDisabled } = ConfigProvider.useConfig();
  const [open, setOpen] = useState(false);
  const canAddEncounter = record?.kind === "creature" || record?.kind === "hazard";
  const label = encounterOnly
    ? "Add to encounter"
    : canAddEncounter
      ? "Add to list or encounter"
      : record?.journal_pack_kind
        ? "Add journal to list"
        : "Add to list";
  return (
    <>
      <PaneIconButton
        disabled={paused || componentDisabled}
        icon={<ListPlus size={16} />}
        label={label}
        outlined
        tooltip={!open}
        title={open ? "" : label}
        onClick={(event) => {
          event.currentTarget.focus({ preventScroll: true });
          setOpen(true);
        }}
      />
      <AddToRecordModal
        open={open}
        recordKey={recordKey}
        record={record}
        canAddEncounter={canAddEncounter}
        encounterOnly={encounterOnly}
        onClose={() => setOpen(false)}
      />
    </>
  );
}

function AddToRecordModal({
  recordKey,
  record,
  onClose,
  open,
  canAddEncounter,
  encounterOnly,
}: {
  open: boolean;
  canAddEncounter: boolean;
  encounterOnly: boolean;
  recordKey: string;
  record?: RecordSummaryView;
  onClose: () => void;
}) {
  const atlasRouter = useRouter();
  const paused = useSavedWritesPaused();
  const [destinationKind, setKind] = useState<DestinationKind>("list");
  const kind = encounterOnly ? "encounter" : canAddEncounter ? destinationKind : "list";
  const [selection, setSelected] = useState<Destination | null>(null);
  const [creating, setCreating] = useState(false);
  const [createdList, setCreatedList] = useState(false);
  const [listCreateUncertain, setListCreateUncertain] = useState(false);
  const [directoryChecked, setDirectoryChecked] = useState(false);
  const [noteDraft, setNoteDraft] = useState("");
  const [noteOpen, setNoteOpen] = useState(false);
  const noteEditor = useRef<MarkdownEditorHandle>(null);
  const focusNote = useRef(false);
  useLayoutEffect(() => {
    if (noteOpen && focusNote.current) {
      focusNote.current = false;
      noteEditor.current?.focus();
    }
  }, [noteOpen]);
  const [form] = Form.useForm<
    EncounterRecordAddForm & { name?: string; tags?: string[] }
  >();
  const discardTags = useConfirmDangerAction();
  const choiceInput = useRef<RefSelectProps>(null);
  const nameInput = useRef<InputRef>(null);
  const newButton = useRef<HTMLAnchorElement | HTMLButtonElement>(null);
  useEffect(() => {
    if (!open) return;
    // Ant Select synchronously updates its popup on focus; run after React's
    // commit so moving focus cannot flush an update inside a lifecycle.
    const frame = requestAnimationFrame(() => {
      if (creating) nameInput.current?.focus({ preventScroll: true });
      else {
        choiceInput.current?.focus();
        if (!choiceInput.current?.nativeElement.contains(document.activeElement))
          newButton.current?.focus({ preventScroll: true });
      }
    });
    return () => cancelAnimationFrame(frame);
  }, [open, creating, kind]);
  const queryClient = useQueryClient();
  const { message } = App.useApp();
  const inFlight = useRef(false);
  const [unconfirmed, setUnconfirmed] = useState<{
    destination: Destination;
    request: Parameters<typeof addEncounterRecordParticipant>[1];
  } | null>(null);
  const [unconfirmedCreation, setUnconfirmedCreation] =
    useState<CreateEncounterWithAdditionRequest | null>(null);
  const frozen = Boolean(unconfirmed || unconfirmedCreation);
  const hasDraftTags = () =>
    creating && normalizeTags(form.getFieldValue("tags")).length > 0;
  const hasUnsavedDraft = () =>
    !frozen &&
    Boolean(
      noteDraft.trim() ||
      hasDraftTags() ||
      (creating && form.getFieldValue("name")?.trim()),
    );
  const lists = useSavedLists({ enabled: open && kind === "list" });
  const encounters = useQuery({
    ...encounterDirectoryQuery(),
    enabled: open && kind === "encounter",
  });
  const catalog = kind === "list" ? lists : encounters;
  const destinations: Destination[] =
    kind === "list"
      ? (lists.data?.lists ?? [])
          .filter((list) => !list.archived)
          .map((list) => ({
            key: list.list_key,
            name: list.name,
            slug: list.slug,
          }))
      : (encounters.data?.encounters ?? [])
          .filter((encounter) => !encounter.archived)
          .map((encounter) => ({
            key: encounter.encounter_key,
            name: encounter.name,
            slug: encounter.slug,
          }));
  // A recovery request owns its original destination, even if the directory
  // has not seen the new list yet or an encounter has since been archived.
  const current = destinations.find((item) => item.key === selection?.key);
  const selected =
    unconfirmed?.destination ??
    current ??
    (createdList || !catalog.isSuccess ? selection : null);
  if (selection && !selected) setSelected(null);
  const encounterKey =
    open && kind === "encounter" && !creating ? selected?.key : undefined;
  const creature = record?.kind === "creature";
  const detail = useQuery({
    queryKey: ["creature-addition-context", recordKey],
    meta: referenceQueryMeta,
    queryFn: ({ signal }) => getCreatureAdditionContext(recordKey, { signal }),
    enabled: open && kind === "encounter" && creature,
  });
  const { useId } = useCreatureScenario(recordKey);
  const scenario = detail.data?.has_scenario_uses
    ? {
        artifact_generation: detail.data.artifact_generation,
        ...(useId === undefined ? {} : { use_id: useId }),
      }
    : undefined;
  Form.useWatch("quantity", form);
  Form.useWatch("adjustment", form);
  const resolvedAdjustment =
    detail.data?.record_key === recordKey ? detail.data.adjustment : undefined;
  const adjustmentBlocked = kind === "encounter" && creature && !resolvedAdjustment;
  useLayoutEffect(() => {
    if (
      open &&
      kind === "encounter" &&
      creature &&
      !form.isFieldTouched("adjustment")
    ) {
      form.setFields([
        { name: "adjustment", value: resolvedAdjustment, touched: false },
      ]);
    }
  }, [open, kind, creature, form, resolvedAdjustment]);
  const newEncounter = open && creating && kind === "encounter";
  const draftAddition = encounterRecordAddition(recordKey, creature, form, scenario);
  const comparison = useEncounterAddition({
    encounterKey,
    artifactGeneration: creature ? detail.data?.artifact_generation : undefined,
    addition: encounterKey ? draftAddition : null,
    recordName: record?.title ?? recordKey,
    disabled: adjustmentBlocked || frozen,
  });
  async function refreshAdditionBasis() {
    if (creature) await detail.refetch();
    await queryClient.invalidateQueries({
      queryKey: encounterKeys.comparisons(encounterKey),
    });
  }
  const draftValid =
    Number.isInteger(draftAddition.quantity) &&
    draftAddition.quantity >= 1 &&
    draftAddition.quantity <= 50;
  const preview = useQuery({
    meta: referenceQueryMeta,
    queryKey: ["draft-encounter-addition", draftAddition],
    queryFn: ({ signal }) => previewDraftEncounterAddition(draftAddition, signal),
    enabled: newEncounter && draftValid && !adjustmentBlocked && !frozen,
    retry: false,
  });
  const reviewed =
    draftValid && !preview.isFetching && !preview.isError ? preview.data : undefined;
  const waitingForDraft =
    newEncounter &&
    (!reviewed || (scenario && !reviewed.projected.prepared_creature_choice));

  const choices =
    selected && !destinations.some((item) => item.key === selected.key)
      ? [selected, ...destinations]
      : destinations;
  const options = choices.map((item) => ({
    value: item.key,
    label: item.name,
  }));
  const submit = useMutation({
    retry: false,
    mutationFn: async ({
      name,
      note,
      tags,
    }: {
      name?: string;
      note?: string;
      tags: string[];
    }) => {
      let destination = unconfirmed?.destination ?? selected;
      if (unconfirmedCreation || (newEncounter && name)) {
        let request = unconfirmedCreation;
        if (!request) {
          if (!reviewed || !name || waitingForDraft)
            throw new Error("Review the encounter addition first.");
          const addition = encounterRecordAddition(recordKey, creature, form, scenario);
          if (JSON.stringify(addition) !== JSON.stringify(draftAddition))
            throw new Error("Review the updated addition first.");
          if (addition.creature_scenario && reviewed.projected.prepared_creature_choice)
            addition.creature_scenario.expected =
              reviewed.projected.prepared_creature_choice;
          request = {
            name,
            ...(tags.length && { tags }),
            addition: recordAdditionRequest(addition),
            expected_artifact_generation: reviewed.artifact_generation,
          };
        }
        try {
          const receipt = await createEncounterWithAddition(request);
          setUnconfirmedCreation(null);
          void refreshOpenEncounter(queryClient, receipt.encounter_key);
          return {
            destination: {
              key: receipt.encounter_key,
              slug: receipt.encounter_key,
              name: request.name,
            },
            alreadyPresent: false,
            deleted: !receipt.available,
          };
        } catch (error) {
          if (isUnconfirmedMutation(error)) setUnconfirmedCreation(request);
          else {
            setUnconfirmedCreation(null);
            if (creature) void detail.refetch();
            void preview.refetch();
          }
          throw error;
        }
      }
      if (creating && kind === "list" && name) {
        setDirectoryChecked(false);
        let view;
        try {
          view = await createSavedList({
            name,
            tags,
            first_item: { record_ref: recordKey, ...(note ? { note } : {}) },
          });
        } catch (error) {
          setListCreateUncertain(isUnconfirmedMutation(error));
          throw error;
        }
        setListCreateUncertain(false);
        destination = {
          key: view.list.list_key,
          slug: view.list.slug,
          name: view.list.name,
        };
        void invalidateSavedListQueries(queryClient, [
          destination.key,
          destination.slug,
        ]);
        if (!view.attachment || view.attachment.outcome === "failed") {
          // Creation committed. Reuse its key even while the directory lags.
          form.resetFields(["name", "tags"]);
          setSelected(destination);
          setCreating(false);
          setCreatedList(true);
          if (!view.attachment)
            throw new Error("Check this list for the record before trying again.");
          const { error } = view.attachment;
          throw new AtlasApiError(200, error.message, error);
        }
        return {
          destination,
          alreadyPresent: view.attachment.outcome === "already_present",
          deleted: false,
        };
      }
      if (!destination) throw new Error("Choose a destination.");
      if (kind === "list") {
        setDirectoryChecked(false);
        const receipt = await addSavedListItem(destination.key, {
          record_ref: recordKey,
          ...(note ? { note } : {}),
        });
        void invalidateSavedListQueries(queryClient, [
          destination.key,
          destination.slug,
          receipt.slug,
          receipt.list_key,
        ]);
        return {
          destination,
          alreadyPresent: receipt.outcome === "already_present",
          deleted: false,
        };
      }
      const request =
        unconfirmed?.request ??
        comparison.commandFor(
          encounterRecordAddition(recordKey, creature, form, scenario),
        );
      if (!request) throw new Error("Review the updated addition first.");
      let receipt;
      try {
        receipt = await addEncounterRecordParticipant(destination.key, request);
      } catch (error) {
        setUnconfirmed(isUnconfirmedMutation(error) ? { destination, request } : null);
        if (error instanceof AtlasApiError && error.status === 409 && error.appError) {
          await refreshAdditionBasis();
        }
        throw error;
      }
      setUnconfirmed(null);
      void refreshOpenEncounter(queryClient, receipt.encounter_key);
      return { destination, alreadyPresent: false, deleted: false };
    },
    onSuccess: (result) => {
      if (result.deleted) {
        void message.info("The encounter was created and has since been deleted.");
        onClose();
        return;
      }
      const { destination, alreadyPresent } = result;
      const target =
        kind === "list"
          ? listDestination({ slug: destination.slug, selectedRecordKey: null })
          : encounterDestination({ slug: destination.slug });
      void message.success({
        // Feedback chrome must not intercept the next action beneath it.
        styles: { root: { pointerEvents: "none" } },
        content: (
          <>
            {alreadyPresent ? "Already in " : "Added to "}
            <Typography.Link
              style={{ pointerEvents: "auto" }}
              href={destinationHref(target, atlasRouter)}
              onClick={(event) => {
                if (!isPrimaryActivation(event)) return;
                event.preventDefault();
                navigateDestination(target, undefined, atlasRouter);
              }}
            >
              {destination.name}
            </Typography.Link>
          </>
        ),
      });
      onClose();
    },
    onSettled: () => {
      inFlight.current = false;
    },
  });
  const attachmentUncertain =
    kind === "list" &&
    !creating &&
    !!selected &&
    !submit.variables?.name &&
    submit.isError &&
    isUnconfirmedMutation(submit.error);
  const listBlocked = (listCreateUncertain || attachmentUncertain) && !directoryChecked;
  const nameConflict =
    creating && kind === "list"
      ? listNameConflictHelp(submit.error, atlasRouter)
      : undefined;
  const run = (name?: string) => {
    if (
      inFlight.current ||
      paused ||
      listBlocked ||
      (!frozen && !creating && !selected)
    )
      return;
    inFlight.current = true;
    submit.mutate({
      name,
      tags: normalizeTags(form.getFieldValue("tags")),
      note: noteDraft.trim() ? noteDraft : undefined,
    });
  };
  const leaveCreation = (change: () => void) => {
    if (inFlight.current || frozen) return;
    if (!hasDraftTags()) {
      change();
      return;
    }
    discardTags.confirm({
      title: "Discard new " + kind + " details?",
      content: "The new name and tags will be discarded.",
      okText: "Discard",
      onConfirm: () => {
        form.resetFields(["name", "tags"]);
        change();
      },
    });
  };
  const changeMode = (next: boolean) => {
    if (inFlight.current) return;
    setCreating(next);
    setCreatedList(false);
    setListCreateUncertain(false);
    setDirectoryChecked(false);
    submit.reset();
  };
  const cancel = () => {
    if (!inFlight.current) onClose();
  };
  return (
    <Modal
      open={open}
      afterClose={() => {
        // Reopening an unconfirmed add must retain its original destination and ID.
        if (frozen) return;
        setKind("list");
        setSelected(null);
        setCreating(false);
        setCreatedList(false);
        setListCreateUncertain(false);
        setDirectoryChecked(false);
        setNoteOpen(false);
        setNoteDraft("");
        form.resetFields();
        submit.reset();
      }}
      title={
        encounterOnly
          ? "Add to encounter"
          : canAddEncounter
            ? "Add to…"
            : record?.journal_pack_kind
              ? "Add journal to list"
              : "Add to list"
      }
      transitionName=""
      maskTransitionName=""
      confirmLoading={submit.isPending}
      cancelButtonProps={{ disabled: submit.isPending }}
      okButtonProps={{
        disabled:
          paused ||
          (!frozen &&
            (listBlocked ||
              waitingForDraft ||
              adjustmentBlocked ||
              (Boolean(encounterKey) && !comparison.ready) ||
              (!creating && !selected))),
      }}
      closable={{ disabled: submit.isPending }}
      keyboard={!submit.isPending}
      mask={{ closable: !submit.isPending }}
      okText={
        frozen
          ? "Retry to confirm"
          : creating
            ? listCreateUncertain
              ? "Create another list & add"
              : "Create & add"
            : "Add"
      }
      confirmDiscard={{
        when: hasUnsavedDraft,
        onDiscard: cancel,
      }}
      onCancel={cancel}
      onOk={() => {
        if (paused) return;
        if (frozen) run();
        else if (creating || kind === "encounter") form.submit();
        else if (selected) run();
      }}
      footer={(_, { OkBtn, CancelBtn }) => (
        <div className="record-destination-picker__footer">
          {creating && !frozen && (
            <Button
              disabled={submit.isPending}
              onClick={() => leaveCreation(() => changeMode(false))}
            >
              Choose existing {kind}
            </Button>
          )}
          <div className="record-destination-picker__footer-actions">
            <CancelBtn />
            <OkBtn />
          </div>
        </div>
      )}
    >
      {discardTags.dialog}
      {record && (
        <Typography.Text className="record-destination-picker__record">
          {record.title}
        </Typography.Text>
      )}
      {canAddEncounter && !encounterOnly && (
        <Tabs
          activeKey={kind}
          animated={false}
          onChange={(value) =>
            leaveCreation(() => {
              setKind(value as DestinationKind);
              setSelected(null);
              setCreating(false);
              setCreatedList(false);
              setListCreateUncertain(false);
              setDirectoryChecked(false);
              form.resetFields();
              submit.reset();
            })
          }
          items={[
            {
              key: "list",
              label: "Lists",
              disabled: submit.isPending || frozen,
            },
            {
              key: "encounter",
              label: "Encounters",
              disabled: submit.isPending || frozen,
            },
          ]}
        />
      )}
      <div className="record-destination-picker">
        <Form
          className="record-destination-picker__form"
          form={form}
          layout="vertical"
          disabled={paused || submit.isPending || frozen}
          onFinish={({ name }) => {
            if (
              paused ||
              frozen ||
              listBlocked ||
              waitingForDraft ||
              adjustmentBlocked ||
              (encounterKey && !comparison.ready)
            )
              return;
            if (creating && name) run(name.trim());
            else if (selected) run();
          }}
        >
          {creating ? (
            <>
              <Form.Item
                style={{ marginBottom: 0 }}
                name="name"
                label={kind === "list" ? "New list name" : "New encounter name"}
                help={nameConflict}
                validateStatus={nameConflict ? "error" : undefined}
                rules={[{ required: true, whitespace: true, message: "Enter a name." }]}
              >
                <Input
                  {...literalInputProps}
                  ref={nameInput}
                  aria-invalid={nameConflict ? true : undefined}
                  onChange={() => {
                    if (nameConflict) submit.reset();
                  }}
                />
              </Form.Item>
              <SavedTagField open={open} />
            </>
          ) : (
            <>
              <div className="record-destination-picker__choices">
                <Select
                  {...searchableSelectProps}
                  className="record-destination-picker__select"
                  ref={choiceInput}
                  aria-label={kind === "list" ? "Saved list" : "Encounter"}
                  disabled={
                    submit.isPending || frozen || (!destinations.length && !selected)
                  }
                  loading={catalog.isFetching}
                  showSearch={{ optionFilterProp: "label" }}
                  placeholder={
                    kind === "list" ? "Choose a list" : "Choose an encounter"
                  }
                  value={selected?.key ?? null}
                  options={options}
                  onChange={(key) => {
                    if (inFlight.current) return;
                    setSelected(destinations.find((item) => item.key === key) ?? null);
                    setCreatedList(false);
                    setListCreateUncertain(false);
                    setDirectoryChecked(false);
                    submit.reset();
                  }}
                />
                <Button
                  ref={newButton}
                  icon={<Plus size={16} />}
                  disabled={submit.isPending || frozen}
                  onClick={() => changeMode(true)}
                >
                  New {kind}
                </Button>
              </div>
              {!catalog.isLoading &&
                !catalog.error &&
                destinations.length === 0 &&
                !selected && (
                  <Typography.Text type="secondary">
                    {kind === "list"
                      ? "No lists yet. Create a list to add this record."
                      : "No active encounters. Create an encounter to add this record."}
                  </Typography.Text>
                )}
            </>
          )}
          {kind === "encounter" && (
            <div className="record-destination-picker__encounter-fields">
              {creature && (
                <EncounterRecordAdjustment
                  loading={detail.isPending}
                  disabled={adjustmentBlocked || frozen}
                />
              )}
              <Form.Item
                name="quantity"
                label="Quantity"
                initialValue={1}
                preserve={false}
                rules={[
                  {
                    required: true,
                    type: "integer",
                    min: 1,
                    max: 50,
                    message: "Enter a whole number from 1 to 50.",
                  },
                ]}
              >
                <InputNumber {...literalInputProps} min={1} max={50} />
              </Form.Item>
            </div>
          )}
          {kind === "list" && (
            <div className="record-destination-picker__note">
              <div className="record-destination-picker__note-controls">
                <Button
                  type="link"
                  size="small"
                  aria-expanded={noteOpen}
                  onClick={() => {
                    focusNote.current = !noteOpen;
                    setNoteOpen(!noteOpen);
                  }}
                >
                  {noteOpen
                    ? "Hide note"
                    : noteDraft.trim()
                      ? "Edit note (included)"
                      : "Add a note"}
                </Button>
              </div>
              {noteOpen && (
                <MarkdownEditor
                  id="note"
                  label="Note"
                  expandedTitle="List entry note"
                  editorRef={noteEditor}
                  value={noteDraft}
                  onChange={setNoteDraft}
                />
              )}
            </div>
          )}
        </Form>
        {newEncounter && !frozen && (
          <section aria-label="Encounter addition preview" aria-live="polite">
            {reviewed ? (
              <>
                <strong>
                  {draftAddition.quantity === 1 && "1 × "}
                  {reviewed.projected.opposition[0]?.name}
                </strong>
                <div>
                  {reviewed.projected.party_level === null ||
                  reviewed.projected.party_size === null
                    ? "Set the party level and size to see XP and difficulty."
                    : difficultySummary(reviewed.projected)}
                </div>
              </>
            ) : preview.error && draftValid && !adjustmentBlocked ? (
              <ErrorNotice
                error={preview.error}
                title="Addition preview could not load"
                action={
                  <Button
                    size="small"
                    onClick={() => {
                      if (scenario) void detail.refetch();
                      void preview.refetch();
                    }}
                  >
                    Retry
                  </Button>
                }
              />
            ) : draftValid && !adjustmentBlocked ? (
              "Preparing addition…"
            ) : null}
          </section>
        )}
        {encounterKey && !adjustmentBlocked && (
          <EncounterAddDifficulty
            review={comparison}
            refreshBasis={refreshAdditionBasis}
          />
        )}
        {adjustmentBlocked && detail.error && (
          <ErrorNotice
            error={detail.error}
            title="Creature adjustment could not load"
            action={<Button onClick={() => void detail.refetch()}>Retry</Button>}
          />
        )}
        {catalog.error && !creating && (
          <ErrorNotice
            error={catalog.error}
            title={
              kind === "list"
                ? catalog.data
                  ? "Saved lists could not refresh"
                  : "Saved lists could not load"
                : catalog.data
                  ? "Encounters could not refresh"
                  : "Encounters could not load"
            }
            description={
              catalog.data ? "Previously loaded choices remain available." : undefined
            }
            action={
              <Button
                size="small"
                loading={catalog.isFetching}
                disabled={submit.isPending}
                onClick={() => void catalog.refetch()}
              >
                Retry
              </Button>
            }
          />
        )}
        {submit.error && !nameConflict && (
          <ErrorNotice
            error={submit.error}
            outcome={
              attachmentUncertain
                ? "uncertain"
                : createdList
                  ? "saved"
                  : frozen || listCreateUncertain
                    ? "uncertain"
                    : undefined
            }
            description={
              attachmentUncertain
                ? "Check whether the record is in the list before trying again."
                : listCreateUncertain
                  ? "Check the list directory and look for this record in the new list before trying again."
                  : submit.error instanceof AtlasApiError &&
                      submit.error.appError?.code === "encounter_turn_conflict"
                    ? "The encounter changed. Review the updated addition before trying again."
                    : undefined
            }
            action={
              (listCreateUncertain || attachmentUncertain) && (
                <CheckListDirectory
                  attachment={{
                    name: submit.variables?.name ?? "",
                    recordKey,
                    listKey: attachmentUncertain ? selected?.key : undefined,
                  }}
                  onChecked={() => setDirectoryChecked(true)}
                />
              )
            }
            title={
              attachmentUncertain
                ? "List addition could not be confirmed"
                : createdList
                  ? `${selected?.name} was created. The record could not be added.`
                  : listCreateUncertain
                    ? "List creation could not be confirmed"
                    : unconfirmedCreation
                      ? "Encounter creation could not be confirmed"
                      : unconfirmed
                        ? "Addition could not be confirmed"
                        : creating
                          ? `${kind === "list" ? "List" : "Encounter"} could not be created`
                          : "Record could not be added"
            }
          />
        )}
      </div>
    </Modal>
  );
}
