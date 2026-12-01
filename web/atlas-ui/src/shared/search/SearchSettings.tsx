import { useContextualBack } from "../../app/contextualBack";
import { useDismissOnReadingNavigation } from "../ui/overlays/useDismissOnReadingNavigation";
import {
  Activity,
  useEffect,
  useId,
  useImperativeHandle,
  useRef,
  useState,
  type Ref,
} from "react";
import { useDesktopTab } from "../../app/DesktopTabContext";
import { useQuery } from "@tanstack/react-query";
import {
  Alert,
  App,
  Button,
  Checkbox,
  Collapse,
  Form,
  Grid,
  Select,
  Segmented,
  Space,
  Switch,
  Tooltip,
  Typography,
} from "antd";
import { ArrowLeft, SlidersHorizontal } from "lucide-react";
import type {
  SearchRanking,
  SearchContentScope,
  SimilaritySourceSections,
  SimilaritySeed,
} from "../../generated/atlas";
import {
  INVALID_SIMILARITY_SETTINGS,
  UNKNOWN_SEARCH_RANKING,
  type SearchFormState,
} from "../filters/searchState";
import { similarityPartsQueryOptions } from "./similarityQueries";
import { useSearchProfile } from "./SearchProfileContext";
import {
  DEFAULT_SEARCH_PREFERENCES,
  DEFAULT_SOURCE_SECTIONS,
  DEFAULT_SIMILARITY_PREFERENCES,
  type SimilarityPreferences,
  effectiveMatchDisplay,
  type MatchDisplay,
} from "./searchPreferences";
import {
  selectedSimilarityParts,
  similarityFromPreferences,
  similarityLabel,
  similarityPreferences,
} from "./similarityState";
import { isArtifactGenerationChanged } from "../queries/referenceQueries";
import {
  SimilaritySourceDocument,
  type SimilaritySourceTarget,
} from "./SimilaritySourceDocument";
import { SearchSettingLabel } from "./SearchSettingLabel";
import { SimilarityComparisonSettings } from "./SimilarityComparisonSettings";
import { AtlasModal as Modal } from "../ui/overlays/AtlasModal";
import { LoadingStatus } from "../ui/LoadingStatus";
import { ErrorNotice } from "../feedback/ErrorNotice";
import { SimilaritySectionChoices } from "./SimilaritySectionChoices";

type SettingsDraft = {
  seedIdentity: string;
  model: string | null;
  ranking: SearchRanking;
  searchContent: SearchContentScope;
  sourceSections: SimilaritySourceSections;
  matchDisplay: MatchDisplay | null;
  showSmallerWeights: boolean;
  similarity: SimilarityPreferences;
  parts: string[] | null;
  generation?: string;
};

type SettingsTarget = "settings" | "sections" | "reselect";
export type SearchSettingsHandle = {
  open: (target: SettingsTarget, recordHistory?: boolean) => void;
};

export function SearchSettings({
  ref,
  search,
  seed = null,
  seedTitle,
  generation = null,
  onApply,
  disabled = false,
}: {
  ref?: Ref<SearchSettingsHandle>;
  search: SearchFormState;
  seed?: SimilaritySeed | null;
  seedTitle?: string;
  generation?: string | null;
  onApply: (search: SearchFormState, model: string | null) => void;
  disabled?: boolean;
}) {
  const tab = useDesktopTab();
  const profile = useSearchProfile();
  const { message } = App.useApp();
  const id = useId();
  const wide = Boolean(Grid.useBreakpoint().lg);
  const [sourceView, setSourceView] = useState("sections");
  const [sourceTarget, setSourceTarget] = useState<SimilaritySourceTarget>(null);
  const preferredSimilarity = profile.preferences.recordSimilarity;
  const appliedSimilarity =
    search.similarity ?? similarityFromPreferences(preferredSimilarity);
  const appliedPreferences = similarityPreferences(
    appliedSimilarity,
    preferredSimilarity,
  );
  const appliedParts = selectedSimilarityParts(appliedSimilarity);
  const ranking = search.ranking ?? profile.preferences.ranking;
  const appliedSourceSections =
    search.sourceSections ?? (appliedParts ? "custom" : "all");
  const searchContent = search.searchContent ?? "all";
  const [draft, setDraft] = useState<SettingsDraft | null>(null);
  const display = effectiveMatchDisplay(draft?.matchDisplay ?? null, Boolean(seed));
  const [partsOpen, setPartsOpen] = useState(false);
  const pendingApply = useRef<object | null>(null);
  const pendingClose = useRef<object | null>(null);
  const partsHistory = useContextualBack(setPartsOpen, () => partsOpen);
  function showSections() {
    if (!partsOpen) partsHistory.enter(false, true);
    setPartsOpen(true);
    setSourceVisited(true);
    setSourceView("sections");
  }
  function closeSettings(returnToBase = true) {
    if (returnToBase && pendingClose.current) return;
    pendingApply.current = null;
    const token = {};
    pendingClose.current = token;
    const finish = () => {
      if (pendingClose.current !== token) return;
      pendingClose.current = null;
      setDraft(null);
    };
    if (!partsHistory.retire(returnToBase, finish, finish)) finish();
  }
  const chooseSectionsRef = useRef<HTMLButtonElement>(null);
  const editorHeadingRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (partsOpen) editorHeadingRef.current?.focus();
    else chooseSectionsRef.current?.focus();
  }, [partsOpen]);
  const [sourceVisited, setSourceVisited] = useState(false);
  const [sourceSnapshot, setSourceSnapshot] = useState<{
    seedIdentity: string;
    generation: string;
  } | null>(null);
  const seedIdentity = JSON.stringify(seed);
  const embedded = Boolean(seed?.embedded_path?.length);
  if (draft && draft.seedIdentity !== seedIdentity) setDraft(null);
  const [reloadInventory, setReloadInventory] = useState(0);
  const [sourceRetired, setSourceRetired] = useState(false);
  const inventory = useQuery({
    ...similarityPartsQueryOptions(
      seed,
      draft?.model,
      reloadInventory ? null : (draft?.generation ?? generation),
      reloadInventory,
    ),
    ...(reloadInventory ? { staleTime: 0, refetchOnWindowFocus: false } : {}),
    enabled:
      draft !== null &&
      seed !== null &&
      draft.similarity.method !== "baseline" &&
      draft.model !== null,
  });
  const inventoryChanged =
    isArtifactGenerationChanged(inventory.error) ||
    (draft?.generation &&
      inventory.data &&
      draft.generation !== inventory.data.artifact_generation);
  const inventoryRetired = sourceRetired || Boolean(inventoryChanged);
  if (inventoryChanged && !sourceRetired) {
    setSourceRetired(true);
    setSourceSnapshot(null);
    setSourceTarget(null);
  }
  const allParts = inventory.data?.parts ?? [];
  const available = allParts.filter((part) => part.has_vectors);
  const selectedParts =
    draft?.sourceSections === "core"
      ? (inventory.data?.core?.selectors ?? [])
      : draft?.sourceSections === "all"
        ? available.map((part) => part.selector)
        : (draft?.parts ?? []);
  const selectedCount = selectedParts.length;
  const allSelected =
    available.length > 0 &&
    selectedParts.length === available.length &&
    available.every((part) => selectedParts.includes(part.selector));
  const missingCore =
    draft?.sourceSections === "core" &&
    inventory.data !== undefined &&
    selectedParts.some(
      (selector) => !available.some((part) => part.selector === selector),
    );
  const identitySelected = allParts.some(
    (part) => part.kind === "identity" && selectedParts.includes(part.selector),
  );
  const unsupportedSource =
    embedded &&
    (draft?.similarity.method === "baseline" || draft?.sourceSections === "core");
  const usesParts = draft !== null && draft.similarity.method !== "baseline";
  const missingAllIdentity =
    usesParts &&
    draft.sourceSections === "all" &&
    allParts.some((part) => part.kind === "identity" && !part.has_vectors);
  const missingAllSections =
    usesParts &&
    draft.sourceSections === "all" &&
    allParts.some((part) => part.kind === "section" && !part.has_vectors);
  const unavailableSections = missingCore || missingAllIdentity || missingAllSections;
  const showingSource = Boolean(seed && usesParts && partsOpen);
  if (
    draft &&
    !inventoryRetired &&
    inventory.data &&
    (sourceSnapshot?.seedIdentity !== seedIdentity ||
      sourceSnapshot.generation !== inventory.data.artifact_generation)
  )
    setSourceSnapshot({ seedIdentity, generation: inventory.data.artifact_generation });
  const sourceGeneration = inventoryRetired
    ? null
    : reloadInventory > 0
      ? (inventory.data?.artifact_generation ?? null)
      : (inventory.data?.artifact_generation ??
        (sourceSnapshot?.seedIdentity === seedIdentity
          ? sourceSnapshot.generation
          : null) ??
        draft?.generation ??
        generation);
  const sourceIdentity = JSON.stringify([seed, sourceGeneration, draft?.model]);
  const [targetIdentity, setTargetIdentity] = useState<string | null>(null);
  const currentTarget = targetIdentity === sourceIdentity ? sourceTarget : null;
  const invalidParts =
    usesParts && draft?.sourceSections === "custom" && draft.parts?.length === 0;
  const staleParts =
    usesParts &&
    draft?.sourceSections === "custom" &&
    draft?.parts !== null &&
    draft?.parts !== undefined &&
    inventory.data !== undefined &&
    draft.parts.some(
      (selector) => !available.some((part) => part.selector === selector),
    );
  const uncheckedParts =
    seed !== null &&
    draft !== null &&
    draft.similarity.method !== "baseline" &&
    (inventoryRetired ||
      !inventory.data ||
      inventory.isFetching ||
      inventory.error !== null);
  const invalidDecay =
    draft?.similarity.method === "passages" &&
    (!Number.isFinite(draft.similarity.decay) ||
      draft.similarity.decay < 0 ||
      draft.similarity.decay > 1);
  const keywordSettings = profile.keywordSearch && !seed && draft?.model == null;
  const validModel =
    keywordSettings ||
    profile.profiles.some((item) => item.id === draft?.model && item.stored_vectors);
  const modelLabel =
    profile.profiles.find((item) => item.id === profile.id)?.label ?? profile.id;
  const summary = [
    profile.keywordSearch && !seed ? "Keyword search" : modelLabel,
    profile.keywordSearch && !seed
      ? null
      : seed
        ? similarityLabel(appliedSimilarity)
        : ranking === "rrf"
          ? "Rank-based ranking"
          : "Score-based ranking",
    seed && appliedSimilarity.method !== "baseline"
      ? appliedSourceSections === "core"
        ? "Core sections"
        : appliedParts
          ? `${appliedParts.length} selections`
          : "All sections"
      : null,
  ]
    .filter(Boolean)
    .join("; ");
  useDismissOnReadingNavigation(draft !== null, () => closeSettings(false));

  useImperativeHandle(ref, () => ({ open: openSettings }));

  function openSettings(target: SettingsTarget = "settings", recordHistory = true) {
    if (pendingClose.current) return;
    const sections = target !== "settings";
    const reselect = target === "reselect";
    setSourceView("sections");
    setSourceTarget(null);
    setSourceSnapshot(null);
    if (sections && recordHistory) partsHistory.enter(false, true);
    setPartsOpen(sections);
    setSourceVisited(sections);
    setReloadInventory((current) => (reselect ? current + 1 : 0));
    setSourceRetired(false);
    setDraft({
      seedIdentity,
      model: profile.id,
      ranking,
      searchContent,
      sourceSections: appliedSourceSections,
      matchDisplay: profile.preferences.matchDisplay,
      showSmallerWeights: profile.preferences.showSmallerWeights,
      similarity: appliedPreferences,
      parts: reselect ? [] : appliedParts,
      generation: reselect ? undefined : search.similarityGeneration,
    });
  }
  function reloadSections() {
    setSourceRetired(false);
    setSourceTarget(null);
    setTargetIdentity(null);
    setSourceSnapshot(null);
    setReloadInventory((current) => current + 1);
    setDraft((current) =>
      current
        ? {
            ...current,
            parts: current.parts === null ? null : [],
            generation: undefined,
          }
        : null,
    );
  }
  function apply() {
    if (
      !draft ||
      pendingApply.current ||
      pendingClose.current ||
      !validModel ||
      invalidParts ||
      unsupportedSource ||
      unavailableSections ||
      staleParts ||
      uncheckedParts ||
      invalidDecay
    )
      return;
    const nextSimilarity = seed
      ? similarityFromPreferences(
          draft.similarity,
          draft.sourceSections === "custom" ? draft.parts : null,
        )
      : search.similarity;
    const presentationOnly =
      (draft.matchDisplay !== profile.preferences.matchDisplay ||
        draft.showSmallerWeights !== profile.preferences.showSmallerWeights) &&
      !search.filterError &&
      draft.model === profile.id &&
      draft.ranking === ranking &&
      draft.searchContent === searchContent &&
      draft.sourceSections === appliedSourceSections &&
      draft.similarity.method === appliedPreferences.method &&
      draft.similarity.decay === appliedPreferences.decay &&
      draft.similarity.candidateParts === appliedPreferences.candidateParts &&
      JSON.stringify(draft.parts) === JSON.stringify(appliedParts) &&
      draft.generation === search.similarityGeneration;
    const changedModel =
      keywordSettings || draft.model === profile.id ? null : draft.model;
    const nextPreferences = {
      ...profile.preferences,
      model: changedModel ?? profile.preferences.model,
      searchContent: draft.searchContent,
      sourceSectionsByFamily:
        !embedded &&
        inventory.data?.core &&
        draft.sourceSections !== "custom" &&
        draft.similarity.method !== "baseline"
          ? {
              ...profile.preferences.sourceSectionsByFamily,
              [inventory.data.core.family]: draft.sourceSections,
            }
          : profile.preferences.sourceSectionsByFamily,
      matchDisplay: draft.matchDisplay,
      showSmallerWeights: draft.showSmallerWeights,
      ...(seed
        ? { recordSimilarity: draft.similarity }
        : keywordSettings
          ? {}
          : { ranking: draft.ranking }),
    };
    const token = {};
    pendingApply.current = token;
    const clearPending = () => {
      if (pendingApply.current === token) pendingApply.current = null;
    };
    const applySearch = () => {
      if (pendingApply.current !== token) return;
      clearPending();
      const saved =
        changedModel === null
          ? profile.applyPreferences(nextPreferences)
          : profile.applyPreferences(nextPreferences, changedModel);
      if (!presentationOnly) {
        onApply(
          {
            ...search,
            ranking: seed || keywordSettings ? search.ranking : draft.ranking,
            searchContent: draft.searchContent,
            ...(seed
              ? {
                  similarity: nextSimilarity,
                  sourceSections:
                    nextSimilarity?.method === "baseline"
                      ? undefined
                      : draft.sourceSections,
                  similarityGeneration:
                    nextSimilarity?.method !== "baseline" &&
                    draft.sourceSections === "custom"
                      ? (draft.generation ?? inventory.data?.artifact_generation)
                      : undefined,
                }
              : {}),
            filterError:
              search.filterError === UNKNOWN_SEARCH_RANKING ||
              search.filterError === INVALID_SIMILARITY_SETTINGS
                ? null
                : search.filterError,
          },
          draft.model,
        );
      }
      setDraft(null);
      if (!saved)
        void message.warning(
          "Search settings apply to this tab, but could not be remembered in this browser.",
        );
    };
    if (!partsHistory.retire(true, applySearch, clearPending)) applySearch();
  }
  const modelOptions: { value: string; label: string; disabled?: boolean }[] =
    profile.profiles
      .filter((item) => item.stored_vectors)
      .map((item) => ({ value: item.id, label: item.label }));
  if (draft?.model && !modelOptions.some((item) => item.value === draft.model))
    modelOptions.push({ value: draft.model, label: draft.model, disabled: true });
  const selectionSummary =
    draft?.sourceSections === "core"
      ? "Core sections"
      : draft?.sourceSections === "all"
        ? "All sections"
        : identitySelected
          ? `${selectedCount} selections`
          : `${selectedCount} selected ${selectedCount === 1 ? "section" : "sections"}`;
  const sourcePossessive = seedTitle ? `${seedTitle}’s` : "the record’s";
  const sourceName = seedTitle || "this record";
  const searchContentHelp =
    draft?.searchContent === "core"
      ? "Limits content searches to a core set of fields, like name and description, while omitting details like a creature's spells."
      : "Searches all available content, including details like a creature's spells.";
  const sourceSectionsHelp =
    draft?.sourceSections === "core"
      ? `Uses ${sourcePossessive} name and identity plus the core sections chosen for this record kind.`
      : draft?.sourceSections === "custom"
        ? `Uses only the selected content from ${sourceName}.`
        : embedded
          ? `Uses all indexed sections of ${sourceName}.`
          : `Uses ${sourcePossessive} name and identity plus all available document sections.`;
  const partsHelp = `Choose which sections of this record to use when finding similar records.`;
  const methodHelp =
    draft?.similarity.method === "passages"
      ? "Looks for passages similar to each selected section. Each selected section can match a different passage in the results."
      : draft?.similarity.method === "content-average"
        ? "Averages the selected sections into an overall comparison. Specific details can become less prominent when several different sections are combined."
        : `Uses ${sourcePossessive} name and identifying information. Its description and abilities aren’t used.`;
  const sectionStatus = draft && (
    <>
      {" "}
      {draft.sourceSections === "core" &&
        inventory.data?.core?.representation === "identity_only" && (
          <Typography.Text type="secondary">
            <SearchSettingLabel
              label="Name and identity only"
              help={
                inventory.data.core.fallback_reason === "unmodelled_kind"
                  ? "Core sections aren’t defined for this record kind."
                  : "This record has no available core sections."
              }
            />
          </Typography.Text>
        )}
      {missingCore && (
        <Typography.Paragraph type="danger" role="alert">
          Some core content is unavailable for this model. Choose another model or
          update the collection.
        </Typography.Paragraph>
      )}
      {missingAllIdentity && (
        <Typography.Paragraph type="danger" role="alert">
          Name and identity is unavailable for this model. Choose another model or
          update the collection.
        </Typography.Paragraph>
      )}
      {missingAllSections && (
        <Typography.Paragraph type="danger" role="alert">
          Some sections are unavailable for this model. Choose available sections or
          change the model.
        </Typography.Paragraph>
      )}
      {(invalidParts || staleParts) && (
        <Typography.Paragraph type="danger" role="alert">
          {staleParts
            ? "Some selected sections are unavailable. Choose the sections again."
            : "Select at least one section."}
        </Typography.Paragraph>
      )}
      {inventory.isFetching && <LoadingStatus label="Loading comparison sections…" />}
      {(inventory.error || inventoryRetired) && (
        <ErrorNotice
          error={inventory.error}
          type="error"
          title="Unable to load comparison sections"
          description={
            inventoryRetired
              ? "The reference collection changed. Reload sections to continue."
              : undefined
          }
          action={
            <Button
              onClick={() => {
                if (inventoryRetired) {
                  reloadSections();
                } else void inventory.refetch();
              }}
            >
              {inventoryRetired ? "Reload sections" : "Retry"}
            </Button>
          }
        />
      )}
    </>
  );
  return (
    <>
      {/* Suspend the tooltip's Escape listener while preserving the dialog opener. */}
      <Activity mode={tab?.active === false ? "hidden" : "visible"}>
        <Tooltip
          title={draft === null ? summary : undefined}
          trigger={["hover", "focus"]}
        >
          <Button
            icon={<SlidersHorizontal size={18} aria-hidden="true" />}
            aria-label="Search settings"
            aria-description={summary}
            disabled={disabled}
            onClick={(event) => {
              event.currentTarget.focus({ preventScroll: true });
              openSettings();
            }}
          />
        </Tooltip>
      </Activity>
      <Modal
        title={showingSource ? "Choose sections" : "Search settings"}
        open={draft !== null}
        onCancel={() => closeSettings()}
        onOk={apply}
        okText="Apply"
        width={
          showingSource
            ? "min(1180px, calc(100vw - 32px))"
            : "min(560px, calc(100vw - 32px))"
        }
        destroyOnHidden
        styles={
          showingSource
            ? { body: { overflowY: "hidden", overflowX: "hidden" } }
            : undefined
        }
        classNames={{
          body: showingSource
            ? "search-settings-dialog__body search-settings-dialog__body--source"
            : "search-settings-dialog__body",
        }}
        footer={(_, { OkBtn, CancelBtn }) => (
          <div className="search-settings__footer">
            <Button
              onClick={() => {
                setDraft((current) =>
                  current
                    ? {
                        ...current,
                        model: keywordSettings ? null : profile.defaultId,
                        ranking: keywordSettings
                          ? current.ranking
                          : DEFAULT_SEARCH_PREFERENCES.ranking,
                        searchContent: DEFAULT_SEARCH_PREFERENCES.searchContent,
                        sourceSections: DEFAULT_SOURCE_SECTIONS,
                        matchDisplay: DEFAULT_SEARCH_PREFERENCES.matchDisplay,
                        showSmallerWeights:
                          DEFAULT_SEARCH_PREFERENCES.showSmallerWeights,
                        similarity: DEFAULT_SIMILARITY_PREFERENCES,
                        parts: null,
                        generation: undefined,
                      }
                    : null,
                );
                partsHistory.retire();
                setPartsOpen(false);
              }}
            >
              Reset
            </Button>
            <Space>
              <CancelBtn />
              <OkBtn />
            </Space>
          </div>
        )}

        okButtonProps={{
          disabled:
            !draft ||
            !validModel ||
            invalidParts ||
            unsupportedSource ||
            unavailableSections ||
            staleParts ||
            uncheckedParts ||
            invalidDecay,
        }}
      >
        {draft && (
          <>
            {showingSource && (
              <div
                className="search-settings__editor-header"
                ref={editorHeadingRef}
                tabIndex={-1}
              >
                <Button
                  icon={<ArrowLeft size={16} aria-hidden="true" />}
                  onClick={() => {
                    if (!partsHistory.back()) setPartsOpen(false);
                  }}
                  aria-label="Back to search settings"
                >
                  Search settings
                </Button>
                <SearchSettingLabel
                  label={`Sections from ${sourceName}`}
                  help={partsHelp}
                />
              </div>
            )}
            {showingSource && !wide && (
              <Segmented
                aria-label="Search settings view"
                block
                styles={{
                  label: {
                    paddingBlock: "var(--space-control)",
                    lineHeight: 1.4,
                    whiteSpace: "normal",
                    overflow: "visible",
                    textOverflow: "clip",
                  },
                }}
                value={sourceView}
                options={[
                  { label: "Search settings", value: "sections" },
                  { label: "Source document", value: "document" },
                ]}
                onChange={setSourceView}
              />
            )}
            <div className={showingSource ? "search-settings__workspace" : undefined}>
              <div
                className="search-settings__controls"
                hidden={showingSource && !wide && sourceView !== "sections"}
              >
                <Form layout="vertical" component="div" className="search-settings">
                  {showingSource ? (
                    <>
                      <div className="search-settings__section-summary">
                        <Typography.Text strong>{selectionSummary}</Typography.Text>
                      </div>
                      {sectionStatus}
                      {inventory.data && !uncheckedParts && (
                        <>
                          <Checkbox
                            checked={allSelected}
                            indeterminate={!allSelected && selectedParts.length > 0}
                            onChange={(event) =>
                              setDraft({
                                ...draft,
                                sourceSections: event.target.checked ? "all" : "custom",
                                parts: event.target.checked ? null : [],
                                generation: inventory.data.artifact_generation,
                              })
                            }
                          >
                            Select all
                          </Checkbox>
                          <SimilaritySectionChoices
                            parts={allParts}
                            seed={seed!}
                            onReference={(part, opener) => {
                              setSourceTarget((current) => ({
                                part,
                                opener,
                                visit: (current?.visit ?? 0) + 1,
                              }));
                              setTargetIdentity(sourceIdentity);
                              setSourceView("document");
                            }}
                            selected={selectedParts}
                            onChange={(parts) =>
                              setDraft({
                                ...draft,
                                parts,
                                sourceSections: "custom",
                                generation: inventory.data.artifact_generation,
                              })
                            }
                          />
                        </>
                      )}
                    </>
                  ) : (
                    <>
                      {profile.error && draft.model === profile.id && (
                        <Alert type="error" title={profile.error} />
                      )}
                      {!validModel &&
                        !(profile.error && draft.model === profile.id) && (
                          <Alert
                            type="error"
                            title={
                              modelOptions.length
                                ? "Choose an available embedding model, or use Reset."
                                : "No search model is stored in this collection. Check setup to continue."
                            }
                          />
                        )}
                      {unsupportedSource && (
                        <Alert
                          type="warning"
                          showIcon
                          title="This setting requires a whole record"
                          description={
                            draft.similarity.method === "baseline"
                              ? "Choose a content comparison method in Advanced settings."
                              : "Choose All sections or Custom to compare this document."
                          }
                        />
                      )}
                      {seed &&
                        (usesParts ? (
                          <Form.Item
                            label={
                              <SearchSettingLabel
                                label="Source sections"
                                help={sourceSectionsHelp}
                              />
                            }
                            htmlFor={`${id}-sections`}
                            extra={`Content from ${sourceName} used for comparison.`}
                          >
                            <div className="search-settings__source-choice">
                              <Select
                                className="search-settings__source-preset"
                                id={`${id}-sections`}
                                aria-label="Source sections"
                                value={draft.sourceSections}
                                options={[
                                  { value: "all", label: "All sections" },
                                  ...(embedded
                                    ? []
                                    : [{ value: "core", label: "Core sections" }]),
                                  {
                                    value: "custom",
                                    label: "Custom",
                                    disabled:
                                      !inventory.data ||
                                      inventory.isFetching ||
                                      inventoryRetired,
                                  },
                                ]}
                                onChange={(
                                  sourceSections: SimilaritySourceSections,
                                ) => {
                                  setDraft({
                                    ...draft,
                                    sourceSections,
                                    parts:
                                      sourceSections === "custom"
                                        ? selectedParts
                                        : null,
                                    generation:
                                      sourceSections === "custom"
                                        ? inventory.data?.artifact_generation
                                        : undefined,
                                  });
                                  if (sourceSections === "custom") showSections();
                                }}
                              />
                              <Button
                                className="search-settings__choose"
                                ref={chooseSectionsRef}
                                onClick={showSections}
                              >
                                Choose sections
                              </Button>
                            </div>
                            {sectionStatus}
                          </Form.Item>
                        ) : (
                          <Form.Item label="Source sections">
                            <Typography.Text>Name and identity</Typography.Text>
                          </Form.Item>
                        ))}
                      <Form.Item
                        label={
                          <SearchSettingLabel
                            label="Search content"
                            help={searchContentHelp}
                          />
                        }
                        htmlFor={`${id}-content`}
                      >
                        <Select
                          id={`${id}-content`}
                          aria-label="Search content"
                          value={draft.searchContent}
                          options={[
                            { value: "all", label: "All sections" },
                            { value: "core", label: "Core sections" },
                          ]}
                          onChange={(searchContent) =>
                            setDraft({ ...draft, searchContent })
                          }
                        />
                      </Form.Item>
                      <Collapse
                        defaultActiveKey={
                          !validModel ||
                          (embedded && draft.similarity.method === "baseline")
                            ? ["advanced"]
                            : []
                        }
                        items={[
                          {
                            key: "advanced",
                            label: "Advanced settings",
                            extra: (
                              <Typography.Text type="secondary">
                                {seed
                                  ? similarityLabel(
                                      similarityFromPreferences(draft.similarity),
                                    )
                                  : draft.ranking === "score"
                                    ? "Score-based"
                                    : "Rank-based"}
                              </Typography.Text>
                            ),
                            children: (
                              <>
                                {profile.profiles.filter((item) => item.stored_vectors)
                                  .length > 1 && (
                                  <Form.Item
                                    label={
                                      <SearchSettingLabel
                                        label="Embedding model"
                                        help="Changes which embedding model is used for search and document ranking."
                                      />
                                    }
                                    htmlFor={`${id}-model`}
                                  >
                                    <Select
                                      id={`${id}-model`}
                                      aria-label="Search model"
                                      value={draft.model}
                                      options={modelOptions}
                                      onChange={(model) =>
                                        setDraft({ ...draft, model })
                                      }
                                    />
                                  </Form.Item>
                                )}
                                {!seed ? (
                                  <Form.Item
                                    label={
                                      <SearchSettingLabel
                                        label="Ranking"
                                        help="Search combines word matches with meaning matches. Score-based considers how strongly each record matches. Rank-based considers how high each record appears in those two lists."
                                      />
                                    }
                                    htmlFor={`${id}-ranking`}
                                  >
                                    <Select
                                      id={`${id}-ranking`}
                                      aria-label="Search ranking"
                                      value={draft.ranking}
                                      options={[
                                        { value: "score", label: "Score-based" },
                                        { value: "rrf", label: "Rank-based" },
                                      ]}
                                      onChange={(next) =>
                                        setDraft({ ...draft, ranking: next })
                                      }
                                    />
                                  </Form.Item>
                                ) : (
                                  <SimilarityComparisonSettings
                                    value={draft.similarity}
                                    onChange={(similarity) =>
                                      setDraft({ ...draft, similarity })
                                    }
                                    allowIdentity={!embedded}
                                    methodHelp={methodHelp}
                                    selectedCount={selectedCount}
                                    identitySelected={identitySelected}
                                    invalidDecay={invalidDecay}
                                  />
                                )}
                              </>
                            ),
                          },
                          {
                            key: "details",
                            label: "Explanation details",
                            children: (
                              <>
                                <Form.Item
                                  label={
                                    <SearchSettingLabel
                                      label="Match display"
                                      help={
                                        display === "hidden"
                                          ? "Hides match information. Results and ranking stay the same."
                                          : display === "detailed"
                                            ? "Shows matching sections, plus scores, weights and excerpts for Similar results."
                                            : "Lists matching sections and excerpts."
                                      }
                                    />
                                  }
                                  htmlFor={`${id}-match-display`}
                                >
                                  <Select
                                    id={`${id}-match-display`}
                                    aria-label="Match display"
                                    value={display}
                                    options={[
                                      { value: "hidden", label: "Hidden" },
                                      { value: "sections", label: "Matching sections" },
                                      { value: "detailed", label: "Detailed" },
                                    ]}
                                    onSelect={(matchDisplay: MatchDisplay) =>
                                      setDraft({ ...draft, matchDisplay })
                                    }
                                  />
                                </Form.Item>
                                {seed && display === "detailed" && (
                                  <Form.Item
                                    layout="horizontal"
                                    labelAlign="left"
                                    colon={false}
                                    labelCol={{ flex: "auto" }}
                                    wrapperCol={{ flex: "none" }}
                                    label={
                                      <SearchSettingLabel
                                        label="Show smaller weights"
                                        help="Includes rows whose weight rounds to 0.0%. All selections still contribute to ranking."
                                      />
                                    }
                                    htmlFor={`${id}-smaller-weights`}
                                  >
                                    <Switch
                                      id={`${id}-smaller-weights`}
                                      aria-label="Show smaller weights"
                                      checked={draft.showSmallerWeights}
                                      onChange={(showSmallerWeights) =>
                                        setDraft({ ...draft, showSmallerWeights })
                                      }
                                    />
                                  </Form.Item>
                                )}
                              </>
                            ),
                          },
                        ].filter(({ key }) => !keywordSettings || key !== "advanced")}
                      />
                    </>
                  )}
                </Form>
              </div>
              {seed && (
                <div
                  className="search-settings__document"
                  hidden={!showingSource || (!wide && sourceView !== "document")}
                >
                  <p className="search-settings__comparison-key">
                    {identitySelected
                      ? allParts.some(
                          (part) =>
                            part.kind === "section" &&
                            selectedParts.includes(part.selector),
                        )
                        ? "Name and identity and the highlighted sections are used for comparison."
                        : "Only name and identity are used for comparison."
                      : "Only highlighted sections are used for comparison."}
                  </p>
                  {sourceVisited &&
                    sourceGeneration !== null &&
                    !isArtifactGenerationChanged(inventory.error) && (
                      <SimilaritySourceDocument
                        key={sourceIdentity}
                        seed={seed}
                        generation={sourceGeneration}
                        target={currentTarget}
                        selection={
                          inventory.data &&
                          inventory.data.artifact_generation === sourceGeneration &&
                          !inventoryRetired &&
                          !inventory.isFetching &&
                          inventory.error === null
                            ? {
                                inventory: inventory.data,
                                selected:
                                  draft.sourceSections === "all" ? null : selectedParts,
                              }
                            : null
                        }
                        active={showingSource && (wide || sourceView === "document")}
                        onReloadSections={reloadSections}
                      />
                    )}
                  {showingSource &&
                    !wide &&
                    sourceView === "document" &&
                    inventoryRetired && (
                      <Alert
                        type="error"
                        title="Reference collection changed"
                        description="Reload the sections to read the current source."
                        action={
                          <Button onClick={reloadSections}>Reload sections</Button>
                        }
                      />
                    )}
                  {showingSource && inventory.isPending && (
                    <LoadingStatus label="Loading document…" />
                  )}
                </div>
              )}
            </div>
          </>
        )}
      </Modal>
    </>
  );
}
