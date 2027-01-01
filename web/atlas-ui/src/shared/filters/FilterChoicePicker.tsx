import { CASTING_PREREQUISITES, PROGRESSION_EFFECTS } from "./queryBuilder";
import { isArtifactGenerationChanged } from "../queries/referenceQueries";
import { ErrorNotice } from "../feedback/ErrorNotice";
import { Button, Checkbox, Space, Spin, Typography } from "antd";
import { useEffect, useState } from "react";
import type {
  FilterEditorFieldView,
  FilterVocabularyScope,
  FilterDiscoveryContext,
  QueryPredicate,
} from "../../generated/atlas";
import { sentenceCase } from "../ui/labels";
import { ChoicePicker, type ChoiceState } from "../ui/pickers/ChoicePicker";
import { ReferenceHelpLink, ReferenceHelpProvider } from "../records/ReferenceHelp";
import { useRecordPreview } from "../records/useRecordPreview";
import { PickerReference } from "../records/PickerReference";
import {
  changeChoiceValue,
  choiceClauses,
  choiceValueState,
  conditionValues,
  withoutCoveredChoices,
} from "./filterControls";
import { kindChoicesWithSelection, kindChoiceTree } from "./kindChoiceTree";
import { filterValueLabel } from "./filterValueLabel";
import {
  findClauseIds,
  useFilterOptionCounts,
  useFilterVocabulary,
  useKindOverflowCounts,
  VOCABULARY_PAGE_SIZE,
} from "./useFilterDiscovery";

type DiscoveryProps = {
  field: FilterEditorFieldView;
  scope: FilterVocabularyScope;
  countContext?: FilterDiscoveryContext;
  countsEnabled?: boolean;
  allowUnaddressedMember?: boolean;
  countQueryKey?: readonly unknown[];
  countLimit?: number;
  selectionContainer?: HTMLElement | null;
  inlineSelections?: boolean;
  applied?: boolean;
  disabled?: boolean;
  editsPending?: boolean;
};

type ChoiceEdit =
  | {
      kind: "condition";
      clause: QueryPredicate | null;
      onChange: (next: QueryPredicate | null) => void;
    }
  | {
      kind: "single";
      value: string | null;
      clauseId: string | null;
      onChange: (next: string | null) => void;
    }
  | {
      kind: "operand";
      shape: "list" | "scalar";
      value: unknown;
      clauseId: string | null;
      allowNarrowing: boolean;
      onChange: (next: unknown) => void;
    };

export function CommonChoicePicker({
  clause,
  onChange,
  ...discovery
}: DiscoveryProps & Omit<Extract<ChoiceEdit, { kind: "condition" }>, "kind">) {
  return (
    <FilterChoicePicker {...discovery} edit={{ kind: "condition", clause, onChange }} />
  );
}

export function QuickSingleChoicePicker({
  value,
  clauseId,
  onChange,
  ...discovery
}: DiscoveryProps & Omit<Extract<ChoiceEdit, { kind: "single" }>, "kind">) {
  return (
    <FilterChoicePicker
      {...discovery}
      edit={{ kind: "single", value, clauseId, onChange }}
    />
  );
}

export function AdvancedVocabularyPicker({
  shape,
  value,
  clauseId,
  allowNarrowing,
  onChange,
  label,
  ...discovery
}: DiscoveryProps &
  Omit<Extract<ChoiceEdit, { kind: "operand" }>, "kind"> & { label: string }) {
  return (
    <FilterChoicePicker
      {...discovery}
      label={label}
      edit={{ kind: "operand", shape, value, clauseId, allowNarrowing, onChange }}
    />
  );
}

function FilterChoicePicker({
  field,
  label = field.label,
  scope,
  edit,
  countContext,
  countsEnabled = true,
  allowUnaddressedMember,
  countQueryKey,
  countLimit = 0,
  selectionContainer,
  inlineSelections,
  applied,
  disabled,
  editsPending,
}: DiscoveryProps & { label?: string; edit: ChoiceEdit }) {
  const selected =
    edit.kind === "condition"
      ? choiceClauses(edit.clause).flatMap(conditionValues)
      : (Array.isArray(edit.value) ? edit.value : edit.value ? [edit.value] : []).map(
          String,
        );
  const [open, setOpen] = useState(false);
  if (disabled && open) setOpen(false);
  const [text, setText] = useState("");
  const [search, setSearch] = useState("");
  const [page, setPage] = useState<{
    identity: string;
    offset: number;
    generation: string | null;
    restart: number;
  }>();
  const [fullCatalogKey, setFullCatalogKey] = useState<string | null>(null);
  const closedChoices = field.short_choices;
  const isActions = field.definition.id === "actions";
  const isCastingSpell = field.definition.id === CASTING_PREREQUISITES + "[].spell";
  const isEffectTarget = field.definition.id === PROGRESSION_EFFECTS + "[].target";
  const isRecord = field.definition.id === "record.key";
  const namedValues = isCastingSpell || isEffectTarget || isRecord;
  const recordLabels = isActions || namedValues;
  const labelGeneration = namedValues
    ? countContext?.expected_artifact_generation
    : undefined;
  const isRootKind = field.definition.id === "kind";
  const [expandedGroups, setExpandedGroups] = useState<ReadonlySet<string>>(new Set());
  const labelScope = JSON.stringify([scope, field.definition.id, labelGeneration]);
  const [retained, setRetained] = useState<{
    scope: string;
    labels: ReadonlyMap<string, string>;
  }>();
  const retainedLabels = retained?.scope === labelScope ? retained.labels : undefined;
  const unresolvedRecords = recordLabels
    ? selected.filter((value) => !retainedLabels?.has(value))
    : [];
  // Contextual suggestions can omit a selected record. Narrow the Record
  // lookup to a selected key instead of hydrating the first page on restore.
  const labelLookup = useFilterVocabulary(
    scope,
    field.definition.id,
    isRecord ? (unresolvedRecords[0] ?? "") : "",
    0,
    unresolvedRecords,
    unresolvedRecords.length > 0,
    undefined,
    labelGeneration,
  );
  const loadSelectedLabels =
    !recordLabels && field.allow_custom_values === false && selected.length > 0;
  const allowNarrowing = edit.kind !== "operand" || edit.allowNarrowing;
  const narrowingContext = countsEnabled && allowNarrowing ? countContext : undefined;
  const clauseId =
    edit.kind !== "condition"
      ? edit.clauseId
      : (findClauseIds(
          countContext?.filter ?? null,
          field.definition.path,
          field.definition.scope,
        )[0] ?? null);
  const narrowingKey = narrowingContext
    ? JSON.stringify([
        scope,
        field.definition.id,
        { ...narrowingContext, filter: null },
      ])
    : null;
  const showAllValues = narrowingKey !== null && fullCatalogKey === narrowingKey;
  // Keep the requested catalog through edits within this chooser session.
  if (fullCatalogKey !== null && !showAllValues) {
    setFullCatalogKey(null);
    setPage(undefined);
  }
  const pageIdentity = JSON.stringify([
    scope,
    field.definition.id,
    search,
    narrowingKey,
    showAllValues,
    countContext?.expected_artifact_generation,
  ]);
  const activePage = page?.identity === pageIdentity ? page : undefined;
  const offset = activePage?.offset ?? 0;
  const connectionKey = countContext?.connection_scope
    ? JSON.stringify(countContext.connection_scope)
    : undefined;
  const [staleConnectionKey, setStaleConnectionKey] = useState<string>();
  const staleConnection =
    connectionKey !== undefined && connectionKey === staleConnectionKey;
  const query = useFilterVocabulary(
    scope,
    field.definition.id,
    search,
    offset,
    selected,
    (open || loadSelectedLabels) && !closedChoices,
    open && narrowingContext && !showAllValues && !staleConnection
      ? { context: narrowingContext, clauseId, allowUnaddressedMember }
      : undefined,
    activePage
      ? activePage.generation
      : staleConnection
        ? undefined
        : countContext?.expected_artifact_generation,
    activePage?.restart,
  );
  if (
    isArtifactGenerationChanged(query.error) &&
    !(activePage?.generation === null && offset === 0)
  ) {
    // Refetch the first option page against the current library. The filter draft,
    // selected values and search input are independent of this cursor.
    // Connected eligibility can include exact targets from the previous library.
    // Keep their guards on the parent and offer the independent vocabulary here.
    if (connectionKey) setStaleConnectionKey(connectionKey);
    setPage({
      identity: pageIdentity,
      offset: 0,
      generation: null,
      restart: query.errorUpdatedAt,
    });
  }
  const total = query.data?.values.total_values ?? 0;
  if (query.isPageCurrent && offset > 0 && offset >= total) {
    setPage(activePage ? { ...activePage, offset: 0 } : undefined);
  }
  function goToPage(nextOffset: number) {
    if (query.isPageCurrent && query.data)
      setPage({
        identity: pageIdentity,
        offset: nextOffset,
        generation: query.data.generation,
        restart: activePage?.restart ?? 0,
      });
  }
  useEffect(() => {
    const timeout = window.setTimeout(() => setSearch(text), 250);
    return () => window.clearTimeout(timeout);
  }, [text]);

  const titleCaseDefense =
    field.definition.path === "type" &&
    ["defenses.immunities", "defenses.weaknesses", "defenses.resistances"].includes(
      field.definition.scope ?? "",
    );
  const displayLabel = (label: string) =>
    titleCaseDefense
      ? label.replace(
          /(^|[\s-])(\p{Ll})/gu,
          (_, prefix: string, letter: string) =>
            prefix + letter.toLocaleUpperCase("en"),
        )
      : label;
  const catalog = isRootKind
    ? kindChoicesWithSelection(field, selected)
    : field.choices;
  const choices = (closedChoices ? catalog : (query.data?.values.options ?? []))
    // An empty string clears an Advanced operand, so it cannot be a choice.
    .filter(
      (option) =>
        edit.kind !== "operand" ||
        typeof option.value !== "string" ||
        option.value.trim() !== "",
    )
    // A stale action ID can be returned as a fallback label without a resolved record.
    .filter((option) => !isActions || option.help?.destination.kind === "record")
    .map((option) => ({
      value: String(option.value),
      label: displayLabel(option.label),
      help: option.help,
      parent: option.parent_kind,
      searchAliases: option.search_aliases,
    }));
  const hierarchy = isRootKind
    ? kindChoiceTree(choices, text, expandedGroups)
    : undefined;
  const kindRows = hierarchy?.rows;
  function toggleGroup(value: string) {
    setExpandedGroups((previous) => {
      const next = new Set(previous);
      if (next.has(value)) next.delete(value);
      else next.add(value);
      return next;
    });
  }
  // A vocabulary page can disappear when the picker changes search or count scope.
  // Keep the resolved labels of saved selections independently of that page.
  if (unresolvedRecords.length) {
    const learned = [
      ...(labelLookup.isPlaceholderData
        ? []
        : (labelLookup.data?.values.options ?? [])),
      ...(query.isPlaceholderData ? [] : choices),
    ].filter(
      ({ value, help }) =>
        (namedValues || help?.destination.kind === "record") &&
        typeof value === "string" &&
        unresolvedRecords.includes(value),
    );
    if (learned.length) {
      setRetained({
        scope: labelScope,
        labels: new Map([
          ...(retainedLabels ?? []),
          ...learned.map(({ value, label }) => [String(value), label] as const),
        ]),
      });
    }
  }
  function labelForValue(value: string) {
    const label =
      choices.find((option) => option.value === value)?.label ??
      retainedLabels?.get(value);
    if (label !== undefined) return label;
    if (!recordLabels)
      return displayLabel(sentenceCase(filterValueLabel(field, value)));
    const loading = labelLookup.isPending || labelLookup.isFetching;
    if (isRecord) return loading ? "Loading record…" : "Record unavailable";
    if (isEffectTarget) return loading ? "Loading target…" : "Target unavailable";
    if (isCastingSpell) return loading ? "Loading spell…" : "Spell unavailable";
    return loading ? "Loading action…" : "Unavailable action";
  }
  const contextualCounts =
    countsEnabled && query.isPageCurrent ? query.data?.counts : undefined;
  const kindOverflow = isRootKind && choices.length > countLimit;
  const optionCountContext =
    countContext && query.data?.generation
      ? { ...countContext, expected_artifact_generation: query.data.generation }
      : countContext;
  const requestCounts =
    open && countsEnabled && !staleConnection && (closedChoices || query.isPageCurrent);
  // Count the whole Kind tree when it fits in one request so expansion doesn't
  // fetch a new batch. Larger catalogs prioritize roots in fixed batches.
  const optionCounts = useFilterOptionCounts(
    optionCountContext,
    field.definition.id,
    clauseId,
    [
      ...new Set([
        ...selected,
        ...choices
          .filter(
            (choice) =>
              isRootKind ||
              !closedChoices ||
              choice.label.toLowerCase().includes(text.trim().toLowerCase()),
          )
          .map((choice) => choice.value),
      ]),
    ]
      .filter((value) => !contextualCounts?.has(value))
      .map((value) =>
        field.definition.field_type === "boolean" ? value === "true" : value,
      ),
    requestCounts && !kindOverflow,
    countLimit,
    countQueryKey,
    allowUnaddressedMember,
    closedChoices && !isRootKind && edit.kind === "condition" && !field.definition.scope
      ? field.definition
      : undefined,
  );
  const overflowCounts = useKindOverflowCounts(
    optionCountContext,
    clauseId,
    kindOverflow
      ? [
          ...choices.filter((choice) => !choice.parent),
          ...choices.filter((choice) => choice.parent),
        ].map((choice) => choice.value)
      : [],
    requestCounts && kindOverflow
      ? [...selected, ...(kindRows?.map((choice) => choice.value) ?? [])]
      : [],
    countLimit,
    countQueryKey,
  );
  const { counts: extraCounts, pendingValues } = kindOverflow
    ? overflowCounts
    : optionCounts;
  const counts = contextualCounts
    ? new Map([...contextualCounts, ...extraCounts])
    : extraCounts;
  const awaitingKindCount = (value: string) =>
    !text.trim() && (pendingValues?.has(value) ?? false);
  const kindCountsPending = kindRows?.some(({ value }) => awaitingKindCount(value));
  const kindMenuScope = isRootKind && open ? narrowingKey : null;
  const [retainedKindRows, setRetainedKindRows] = useState<{
    scope: string;
    values: string[];
  }>();
  const retainedKinds =
    retainedKindRows?.scope === kindMenuScope ? retainedKindRows.values : [];
  const visibleKindRows = kindRows?.filter(
    (option) =>
      text.trim() ||
      selected.includes(option.value) ||
      (counts.get(option.value) !== 0 &&
        (!awaitingKindCount(option.value) || retainedKinds.includes(option.value))) ||
      // Keep the parent reachable when a selected child has zero results.
      selected.some((value) => hierarchy?.parents.get(value) === option.value),
  );
  // Remember only visible positive rows. During another count read, they can
  // stay usable without displaying an old count or treating an old zero as final.
  if (kindMenuScope && visibleKindRows) {
    const values = visibleKindRows
      .map((option) => option.value)
      .filter(
        (value) =>
          (counts.get(value) ?? 0) > 0 ||
          (awaitingKindCount(value) && retainedKinds.includes(value)),
      );
    if (
      retainedKindRows?.scope !== kindMenuScope ||
      values.length !== retainedKinds.length ||
      values.some((value, index) => value !== retainedKinds[index])
    ) {
      setRetainedKindRows({ scope: kindMenuScope, values });
    }
  } else if (retainedKindRows) {
    setRetainedKindRows(undefined);
  }
  // Contextual pages and record catalogs can carry off-search selections.
  // The Advanced operand already displays these in its field.
  const searchTerm = search.trim().toLowerCase();
  const offSearch =
    edit.kind === "operand" && (query.data?.contextual || recordLabels) && searchTerm
      ? choices.filter(
          ({ value, label }) =>
            selected.includes(value) &&
            !label.toLowerCase().includes(searchTerm) &&
            !value.toLowerCase().includes(searchTerm),
        )
      : [];
  const displayedChoices = offSearch.length
    ? choices.filter((choice) => !offSearch.includes(choice))
    : choices;
  // Record pages count matching roots independently of off-page selections.
  const displayedTotal =
    query.data?.contextual && !isRecord ? total - offSearch.length : total;
  // A retained independent catalog page still describes the rows on screen
  // during pagination. Contextual or invalidated pages have no current totals.
  const showPageTotal =
    text === search &&
    (query.isPageCurrent ||
      (query.data &&
        query.isPlaceholderData &&
        !query.isPageInvalidated &&
        !query.isContextualPending &&
        !query.data.contextual &&
        query.data.offset !== offset));
  const pageSize = BigInt(VOCABULARY_PAGE_SIZE);
  const pages = (BigInt(total) + pageSize - 1n) / pageSize;
  const literal = text.trim();
  const matchingValue =
    literal &&
    choices.find(
      (choice) =>
        choice.value === literal ||
        choice.label.toLowerCase() === literal.toLowerCase(),
    );
  const exact =
    edit.kind === "operand" &&
    field.allow_custom_values !== false &&
    !field.definition.choices.length &&
    literal &&
    !matchingValue
      ? literal
      : null;

  const settled = text === search && !query.isFetching;
  const enterValue = matchingValue
    ? matchingValue.value
    : field.definition.path !== "physical.base_type" || settled
      ? exact
      : null;

  function searchValues(next: string) {
    setText(next);
    setPage(undefined);
  }
  function activate(value: string, next: ChoiceState): void | "close" {
    const option =
      next !== "neutral" && (isActions || edit.kind === "operand")
        ? choices.find((choice) => choice.value === value)
        : undefined;
    if (option && retainedLabels?.get(value) !== option.label) {
      setRetained({
        scope: labelScope,
        labels: new Map(retainedLabels).set(value, option.label),
      });
    }
    if (edit.kind === "condition") {
      edit.onChange(
        changeChoiceValue(
          field.definition,
          edit.clause,
          value,
          next,
          hierarchy?.parents,
        ),
      );
    } else if (edit.kind === "single") {
      edit.onChange(next === "neutral" ? null : value);
      return "close";
    } else if (edit.shape === "scalar") {
      edit.onChange(next === "neutral" ? "" : value);
      if (next !== "neutral") return "close";
    } else {
      const values =
        next === "neutral"
          ? selected.filter((entry) => entry !== value)
          : [...new Set([...selected, value])];
      edit.onChange(
        hierarchy ? withoutCoveredChoices(values, hierarchy.parents) : values,
      );
      if (next !== "neutral") searchValues("");
    }
  }

  const preview = useRecordPreview(undefined, undefined, "inline");
  return (
    <ReferenceHelpProvider onHelp={preview.openHelp} onReference={preview.open}>
      <ChoicePicker
        compact={
          closedChoices &&
          !isRootKind &&
          label.length <= 18 &&
          catalog.length > 0 &&
          catalog.every((choice) => choice.label.length <= 16 && !choice.help)
        }
        inlineSelections={inlineSelections}
        disabled={disabled}
        editsPending={editsPending}
        singleChoice={edit.kind === "single"}
        reading={
          preview.destination
            ? {
                origin: preview.anchor,
                onDismiss: preview.close,
                onBack: preview.readingHistory.canGoBack
                  ? preview.readingHistory.onBack
                  : preview.backToOwner,
                content: <PickerReference preview={preview} label={label} />,
              }
            : undefined
        }
        optionAction={
          !closedChoices || choices.some((choice) => choice.help?.destination)
            ? (option) => {
                const help = choices.find(
                  (choice) => choice.value === option.value,
                )?.help;
                return help?.destination ? (
                  <ReferenceHelpLink
                    help={help}
                    generation={
                      query.data?.generation ??
                      countContext?.expected_artifact_generation ??
                      undefined
                    }
                  >
                    Read<span className="sr-only"> {option.label}</span>
                  </ReferenceHelpLink>
                ) : null;
              }
            : undefined
        }
        selectionContainer={selectionContainer}
        labelForValue={labelForValue}
        id={field.definition.id}
        label={label}
        choices={displayedChoices}
        visibleChoices={visibleKindRows}
        onToggleGroup={isRootKind ? toggleGroup : undefined}
        counts={counts}
        selected={selected}
        applied={applied}
        stateOf={(value) =>
          edit.kind === "condition"
            ? choiceValueState(edit.clause, value)
            : selected.includes(value)
              ? "include"
              : "neutral"
        }
        onChange={activate}
        open={open}
        onOpenChange={(next) => {
          setOpen(next && !disabled);
          if (!next) {
            setFullCatalogKey(null);
            setText("");
            setSearch("");
            setPage(undefined);
          }
        }}
        text={text}
        onTextChange={searchValues}
        emptyMessage={query.error && !closedChoices ? null : "No matching values"}
        filterChoices={closedChoices}
        loading={(!closedChoices && query.isFetching) || kindCountsPending}
        loadingLabel={isRootKind ? "Loading kinds…" : undefined}
        searchPending={
          (!closedChoices && (text !== search || (query.isFetching && !query.data))) ||
          (kindCountsPending && !visibleKindRows?.length)
        }
        pageKey={query.data?.pageKey}
        valueEditing={
          edit.kind === "operand"
            ? {
                triggerText:
                  edit.shape === "scalar" && selected.length
                    ? labelForValue(selected[0])
                    : selected.length
                      ? "Add value"
                      : field.definition.path === "consumable.damage.type"
                        ? "Choose type…"
                        : "Choose " + label.toLowerCase() + "…",
                scalar: edit.shape === "scalar",
                enterValue: enterValue ?? undefined,
                manualValue: settled ? (exact ?? undefined) : undefined,
                onClear: () => edit.onChange(edit.shape === "scalar" ? "" : []),
              }
            : undefined
        }
      >
        {!closedChoices && (
          <div className="common-choice-footer">
            {(showAllValues ||
              query.isContextualPending ||
              (query.data?.contextual && !query.error)) && (
              <Checkbox
                checked={showAllValues}
                onChange={(event) => {
                  setFullCatalogKey(event.target.checked ? narrowingKey : null);
                  setPage(undefined);
                }}
              >
                Show all values
              </Checkbox>
            )}
            <div className="common-choice-progress">
              {showPageTotal && query.data && (
                <Typography.Text type="secondary" role="status">
                  {new Intl.NumberFormat().format(displayedTotal)}{" "}
                  {displayedTotal === 1 ? "value" : "values"}
                  {scope.kind === "saved_list" ? " in this list" : ""}
                  {pages > 1n
                    ? " · Page " +
                      (query.data.offset / VOCABULARY_PAGE_SIZE + 1) +
                      " of " +
                      pages
                    : ""}
                </Typography.Text>
              )}
              <Spin
                size="small"
                spinning={query.isFetching}
                delay={500}
                aria-label="Loading values"
              />
            </div>
            <Space size="small">
              <Button
                size="small"
                aria-label="Previous values"
                disabled={
                  offset === 0 ||
                  !query.isPageCurrent ||
                  text !== search ||
                  query.isFetching
                }
                onClick={() => goToPage(Math.max(0, offset - VOCABULARY_PAGE_SIZE))}
              >
                Previous
              </Button>
              <Button
                size="small"
                aria-label="More values"
                disabled={
                  !query.isPageCurrent ||
                  text !== search ||
                  BigInt(offset) + pageSize >= BigInt(total) ||
                  query.isFetching
                }
                onClick={() => goToPage(offset + VOCABULARY_PAGE_SIZE)}
              >
                Next
              </Button>
            </Space>
          </div>
        )}
        {query.error && !closedChoices && (
          <ErrorNotice
            error={query.error}
            compact
            title="Values could not be loaded"
            action={
              <Button size="small" onClick={() => void query.refetch()}>
                Retry values
              </Button>
            }
          />
        )}
      </ChoicePicker>
    </ReferenceHelpProvider>
  );
}
