import { Button, Collapse, Tabs, Typography } from "antd";
import { useQuery } from "@tanstack/react-query";
import {
  useCallback,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { getCharacterImportDetails, getCharacterSheet } from "../../api/atlasApi";
import type {
  CharacterSheetResponse,
  CharacterSheetView,
  ImportDetailsView,
  ImportFieldView,
  PcAbilitySectionView,
  PcReferenceView,
  SheetGroupView,
  SheetRowView,
  SheetSectionKind,
} from "../../generated/atlas";
import { ErrorNotice } from "../feedback/ErrorNotice";
import { referenceQueryMeta } from "../queries/referenceQueries";
import { ReferenceHelpLink } from "../records/ReferenceHelp";
import { FactRow } from "../records/presentationFacts";
import { ValueExplanation } from "../ui/ValueExplanation";
import { LoadingStatus } from "../ui/LoadingStatus";
import { AtlasModal } from "../ui/overlays/AtlasModal";
import { restoreOverlayFocus } from "../ui/overlays/restoreOverlayFocus";

import { CharacterSheetNavigation } from "./CharacterSheetNavigation";
import { landCharacterTarget } from "./landCharacterTarget";
import { CharacterSpellRanks, type SpellList } from "./CharacterSpellRanks";
import { CharacterCompanions } from "./CharacterCompanions";
import { CharacterInventory } from "./CharacterInventory";
import { CharacterProficiencies } from "./CharacterProficiencies";
import { CharacterProgression } from "./CharacterProgression";
import {
  characterSectionLabels,
  findHit,
  SheetFacts,
  SheetLabel,
  type SheetPresentation,
} from "./CharacterSheetParts";
import {
  CharacterStatus,
  visibleCharacterStatus,
  type EncounterSheetHp,
} from "./CharacterStatus";
import { CharacterFind, sheetGroupKey, type CharacterFindMatch } from "./CharacterFind";

type SheetTab = SheetSectionKind | "details" | "review";
type SheetSnapshot = CharacterSheetResponse | CharacterSheetView;

function casterEvidence(snapshot: SheetSnapshot | undefined) {
  const sheet = snapshot && ("character_key" in snapshot ? snapshot.sheet : snapshot);
  const groups =
    sheet?.sections.find((section) => section.kind === "magic")?.groups ?? [];
  return groups.flatMap((group, index) => {
    if (!group.spell_ranks?.some((rank) => rank.prepared.length)) return [];
    return [
      {
        key: sheetGroupKey(group.label, index),
        signature: JSON.stringify({
          ...group,
          rows: group.rows.map((row) => ({ ...row, occurrence_id: undefined })),
        }),
      },
    ];
  });
}

function retainSpellViews(
  views: [string, SpellList][],
  previous: SheetSnapshot,
  next: SheetSnapshot,
): [string, SpellList][] {
  if (
    !("character_key" in previous && "character_key" in next) ||
    previous.character_key !== next.character_key
  )
    return [];
  const before = casterEvidence(previous);
  const after = casterEvidence(next);
  return views.filter(([key]) => {
    const signature = before.find((group) => group.key === key)?.signature;
    return (
      signature !== undefined &&
      after.some((group) => group.key === key && group.signature === signature) &&
      before.filter((group) => group.signature === signature).length === 1 &&
      after.filter((group) => group.signature === signature).length === 1
    );
  });
}

export function CharacterSheet({
  emptySheetAction,
  encounterHp,
  abilitySections,
  sheet: draftSheet,
  documentFlow = false,
  draftDetails,
  priorDetailsChanged = false,
  saved,
  active = true,
  reviewSummary,
  generation,
  refreshCharacter,
  onRuleTarget,
  renderHeader,
  fallbackFocus,
}: {
  sheet?: CharacterSheetView;
  documentFlow?: boolean;
  draftDetails?: (signal: AbortSignal) => Promise<ImportDetailsView>;
  priorDetailsChanged?: boolean;
  emptySheetAction?: ReactNode;
  encounterHp?: EncounterSheetHp;
  active?: boolean;
  onRuleTarget?: SheetPresentation["onRuleTarget"];
  renderHeader?: (openDetails?: (opener: HTMLElement) => void) => ReactNode;
  fallbackFocus?: RefObject<HTMLElement | null>;
  reviewSummary?: ReactNode;
  generation?: string;
} & (
  | {
      saved: PcReferenceView;
      refreshCharacter: () => Promise<number | undefined>;
      abilitySections?: never;
    }
  | {
      saved?: never;
      refreshCharacter?: never;
      abilitySections?: PcAbilitySectionView[];
    }
)) {
  const [selected, setSelected] = useState<SheetTab>("stats");
  const [savedDetailsOpen, setSavedDetailsOpen] = useState(false);
  const [detailsOpener, setDetailsOpener] = useState<HTMLElement | null>(null);
  const detailsDialogContent = useRef<HTMLDivElement>(null);
  const [spellViews, setSpellViews] = useState<{
    snapshot: SheetSnapshot;
    generation?: string;
    views: [string, SpellList][];
  }>();
  const anchorPrefix = useId();
  const findInputId = useId();
  const [landing, setLanding] = useState<{
    match: CharacterFindMatch;
    snapshot: SheetSnapshot;
    generation?: string;
  }>();
  const findFocus = useRef<{
    target: HTMLElement;
    match: CharacterFindMatch;
    snapshot: SheetSnapshot;
    generation?: string;
  }>(null);
  const sheetRoot = useRef<HTMLDivElement>(null);
  const draftId = useId();
  const characterKey = saved?.character_key;
  const revision = saved?.character_revision;
  const sheetQuery = useQuery({
    queryKey: ["character-sheet", characterKey, revision],
    queryFn: async ({ signal }) => {
      const response = await getCharacterSheet(characterKey!, signal);
      if (
        response.character_key !== characterKey ||
        response.character_revision !== revision
      ) {
        throw new Error(
          "The character changed. Review the latest character to continue.",
        );
      }
      return response;
    },
    enabled: active && characterKey !== undefined,
    placeholderData: (previous) =>
      previous?.character_key === characterKey ? previous : undefined,
    retry: false,
    meta: referenceQueryMeta,
  });
  const sheet = draftSheet ?? sheetQuery.data?.sheet;
  const snapshot = draftSheet ?? sheetQuery.data;
  const sameSpellViewScope =
    spellViews?.snapshot === snapshot && spellViews?.generation === generation;
  const selectedSpellViews = sameSpellViewScope ? spellViews?.views : undefined;
  if (spellViews && !sameSpellViewScope) {
    const views =
      snapshot && spellViews.generation === generation
        ? retainSpellViews(spellViews.views, spellViews.snapshot, snapshot)
        : [];
    setSpellViews(
      snapshot && views.length ? { snapshot, generation, views } : undefined,
    );
  }

  function selectSpellView(key: string, list: SpellList) {
    if (!snapshot) return;
    const views = new Map(selectedSpellViews);
    if (views.get(key) === list) return;
    views.set(key, list);
    setSpellViews({ snapshot, generation, views: [...views] });
  }

  const status = visibleCharacterStatus(sheet, encounterHp);
  const statusIds = status.entries.map(({ id }) => id).join(" ");
  const findMatch =
    landing?.snapshot === snapshot &&
    landing?.generation === generation &&
    (landing?.match.section !== "status" ||
      status.entries.some(({ id }) => id === landing.match.rowId))
      ? landing?.match
      : undefined;
  if (landing && !findMatch) setLanding(undefined);
  const highlightedRowId = findMatch?.rowId;
  const hasSheetFacts = Boolean(
    sheet?.sections.some((section) => section.groups.length),
  );
  const showSavedDetails = Boolean(
    renderHeader && saved && sheet?.has_additional_details,
  );
  const showDetails =
    !renderHeader && Boolean(sheet?.has_additional_details || priorDetailsChanged);
  const savedSnapshot = sheetQuery.data;
  const detailsRevision = savedSnapshot?.character_revision;
  const showDetailsDialog = active && savedDetailsOpen && showSavedDetails;
  if (savedDetailsOpen && !showSavedDetails) setSavedDetailsOpen(false);
  const sections: SheetSectionKind[] = [
    "actions",
    "inventory",
    "magic",
    "progression",
    "companions",
    "proficiencies",
    "profile",
  ];
  const visibleSections = sections.filter((kind) =>
    sheet?.sections.some(
      (section) => section.kind === kind && section.groups.length > 0,
    ),
  );
  const visible = new Set<SheetTab>(["stats", ...visibleSections]);
  if (showDetails) visible.add("details");
  if (reviewSummary) visible.add("review");
  const selectedTab = visible.has(selected) ? selected : "stats";
  const detailsQuery = useQuery({
    queryKey: characterKey
      ? ["character-import-details", characterKey, detailsRevision]
      : ["draft-import-details", draftId, generation],
    queryFn: ({ signal }) =>
      draftDetails
        ? draftDetails(signal)
        : getCharacterImportDetails(characterKey!, detailsRevision!, signal),
    enabled:
      active &&
      (showDetailsDialog || (showDetails && selectedTab === "details")) &&
      (!characterKey || detailsRevision === revision),
    retry: false,
    gcTime: draftDetails ? 0 : undefined,
  });
  const linkSections = saved?.sections ?? abilitySections;
  const links = useMemo(
    () =>
      new Map(
        linkSections?.flatMap((section) =>
          section.abilities.map((ability) => [ability.ability_key, ability.record_key]),
        ),
      ),
    [linkSections],
  );

  useLayoutEffect(() => {
    const root = sheetRoot.current;
    if (!root) return;
    const owner = root.ownerDocument;
    const previous = findFocus.current;
    if (
      previous &&
      (previous.snapshot !== snapshot ||
        previous.generation !== generation ||
        (previous.match.section === "status" &&
          !statusIds.split(" ").includes(previous.match.rowId)))
    ) {
      findFocus.current = null;
      const focused = owner.activeElement;
      if (
        active &&
        (focused === previous.target ||
          (!previous.target.isConnected && focused === owner.body))
      ) {
        const input = owner.getElementById(findInputId);
        const tab = root.querySelector<HTMLElement>(
          '[role="tab"][aria-selected="true"]',
        );
        (
          input ??
          (tab?.getClientRects().length ? tab : null) ??
          fallbackFocus?.current
        )?.focus({ preventScroll: true });
      }
    }
  }, [active, fallbackFocus, findInputId, generation, snapshot, statusIds]);

  useLayoutEffect(() => {
    const root = sheetRoot.current;
    if (!root || !active || !findMatch || !snapshot) return;
    const owner = root.ownerDocument;
    const frame = requestAnimationFrame(() => {
      const target = owner.getElementById(`${anchorPrefix}-${findMatch.rowId}`);
      if (!target || !root.contains(target)) return;
      target.focus({ preventScroll: true });
      if (owner.activeElement === target)
        findFocus.current = { target, match: findMatch, snapshot, generation };
      landCharacterTarget(target);
    });
    const recordFocus = (event: FocusEvent) => {
      if (event.target !== findFocus.current?.target) findFocus.current = null;
    };
    const recordBlur = (event: FocusEvent) => {
      const focused = findFocus.current;
      if (!focused || event.target !== focused.target) return;
      // Chromium can dispatch focusout before React detaches a removed row.
      queueMicrotask(() => {
        if (
          findFocus.current === focused &&
          focused.target.isConnected &&
          owner.activeElement !== focused.target
        ) {
          findFocus.current = null;
        }
      });
    };
    owner.addEventListener("focusin", recordFocus);
    owner.addEventListener("focusout", recordBlur);
    return () => {
      cancelAnimationFrame(frame);
      owner.removeEventListener("focusin", recordFocus);
      owner.removeEventListener("focusout", recordBlur);
    };
  }, [active, anchorPrefix, findMatch, generation, snapshot]);

  async function retryRead(refetch: () => Promise<unknown>, expected = revision) {
    if (!refreshCharacter || (await refreshCharacter()) === expected) await refetch();
  }

  const restoreDetailsFocus = useCallback(() => {
    restoreOverlayFocus(() => {
      const opener = detailsOpener;
      return opener?.isConnected
        ? opener
        : (fallbackFocus?.current ??
            sheetRoot.current?.querySelector<HTMLElement>(
              'input, [role="tab"][aria-selected="true"]',
            ) ??
            null);
    }, detailsDialogContent.current?.closest<HTMLElement>('[role="dialog"]'));
  }, [detailsOpener, fallbackFocus]);

  useLayoutEffect(() => {
    if (showDetailsDialog) return restoreDetailsFocus;
  }, [showDetailsDialog, restoreDetailsFocus]);

  function closeDetails() {
    restoreDetailsFocus();
    setSavedDetailsOpen(false);
  }

  function renderGroups(kind: SheetSectionKind, groups: SheetGroupView[]) {
    const presentation = {
      groups,
      links,
      generation,
      anchorPrefix,
      onRuleTarget,
      highlightedRowId,
    };
    if (kind === "inventory") return <CharacterInventory {...presentation} />;
    if (kind === "progression") return <CharacterProgression {...presentation} />;
    if (kind === "proficiencies") return <CharacterProficiencies {...presentation} />;
    if (kind === "companions") return <CharacterCompanions {...presentation} />;
    const indexed = groups.map((group, index) => ({
      group,
      key: sheetGroupKey(group.label, index),
    }));
    const casters =
      kind === "magic" ? indexed.filter(({ group }) => group.spell_ranks?.length) : [];
    const castViews = new Map(selectedSpellViews);

    function renderGroup({ group, key }: (typeof indexed)[number]) {
      const rows =
        kind === "stats" && status.displacedRows.size > 0
          ? group.rows.filter((row) => !status.displacedRows.has(row))
          : group.rows;
      if (!rows.length && !group.spell_ranks?.length) return null;
      return (
        <SheetGroup
          key={key}
          group={rows.length === group.rows.length ? group : { ...group, rows }}
          links={links}
          generation={generation}
          anchorPrefix={anchorPrefix}
          onRuleTarget={onRuleTarget}
          highlightedRowId={highlightedRowId}
          actionGroup={kind === "actions"}
          checksGroup={kind === "stats"}
          headingId={casters.length > 1 ? `${anchorPrefix}-caster-${key}` : undefined}
        >
          {group.spell_ranks?.length ? (
            <CharacterSpellRanks
              groupKey={key}
              anchorPrefix={anchorPrefix}
              highlightedRowId={highlightedRowId}
              ranks={group.spell_ranks}
              links={links}
              generation={generation}
              list={castViews.get(key)}
              onListChange={(list) => selectSpellView(key, list)}
            />
          ) : null}
        </SheetGroup>
      );
    }

    if (kind === "actions") {
      const combat = ["Strikes", "Reactions"].flatMap((label) =>
        indexed.filter(({ group }) => group.label === label && group.rows.length),
      );
      const others = indexed.filter(
        (entry) => !combat.includes(entry) && entry.group.rows.length,
      );
      return (
        <div className="character-sheet__groups character-sheet__groups--actions">
          {combat.length > 0 && (
            <div className="character-sheet__group-stack">
              {combat.map(renderGroup)}
            </div>
          )}
          {others.length > 0 && (
            <div className="character-sheet__group-stack">
              {others.map(renderGroup)}
            </div>
          )}
        </div>
      );
    }

    return (
      <div className={`character-sheet__groups character-sheet__groups--${kind}`}>
        {casters.length > 1 && (
          <nav aria-label="Casting sections" className="character-magic__jumps">
            {casters.slice(1).map(({ group, key }, index) => (
              <Button
                key={key}
                onClick={() => {
                  const heading = sheetRoot.current?.ownerDocument.getElementById(
                    `${anchorPrefix}-caster-${key}`,
                  );
                  if (!heading) return;
                  heading.focus({ preventScroll: true });
                  landCharacterTarget(heading);
                }}
              >
                {group.label}
                {casters.filter((caster) => caster.group.label === group.label).length >
                  1 &&
                  ` (${casters.slice(0, index + 2).filter((caster) => caster.group.label === group.label).length})`}
              </Button>
            ))}
          </nav>
        )}
        <div className="character-sheet__group-stack">{indexed.map(renderGroup)}</div>
      </div>
    );
  }

  function renderSection(kind: SheetSectionKind) {
    if (kind !== selectedTab && !sheet) return null;
    if (sheetQuery.error && !sheet)
      return (
        <ErrorNotice
          error={sheetQuery.error}
          title="Could not load character sheet"
          action={
            <Button onClick={() => void retryRead(sheetQuery.refetch)}>Retry</Button>
          }
        />
      );
    if (!sheet && saved && sheetQuery.isPending)
      return <LoadingStatus label="Loading character sheet…" />;
    if (!sheet && emptySheetAction)
      return (
        <>
          <p>
            {saved?.imported
              ? "This character has an abilities reference."
              : "No character sheet yet."}
          </p>
          {emptySheetAction}
        </>
      );
    if (!sheet)
      return (
        <p>
          {saved?.imported
            ? "This character has an abilities reference. Use New import from Pathbuilder on the character page to add the full sheet."
            : "Import a build from Pathbuilder to add a character sheet."}
        </p>
      );
    const groups = sheet.sections.find((section) => section.kind === kind)?.groups;
    const importedName = saved && saved.name !== sheet.name ? sheet.name : undefined;
    const showImportedLevel =
      saved?.imported && sheet.level !== undefined && sheet.level !== saved.level;
    return (
      <>
        {kind === "stats" && (importedName || showImportedLevel) && (
          <div className="character-sheet__snapshot">
            <Typography.Text type="secondary">
              {importedName ? (
                <>
                  Imported as <strong>{importedName}</strong>
                  {showImportedLevel && <> · Level {sheet.level}</>}
                </>
              ) : (
                <>Imported level {sheet.level}</>
              )}
            </Typography.Text>
          </div>
        )}
        {groups?.length ? (
          renderGroups(kind, groups)
        ) : (
          <>
            <p>No sheet details are available for this character.</p>
            {emptySheetAction}
          </>
        )}
      </>
    );
  }

  function selectSection(key: string) {
    const tab = key as SheetTab;
    if (tab === selectedTab) return;
    setLanding(undefined);
    findFocus.current = null;
    setSelected(tab);
    requestAnimationFrame(() => {
      const root = sheetRoot.current;
      const pane = root?.querySelector<HTMLElement>(
        ".ant-tabs-content-active .character-sheet__pane",
      );
      if (!root || !pane) return;
      const compact = root.querySelector(".character-sheet__navigation--compact");
      const nav = compact ?? root.querySelector(".ant-tabs-nav");
      if (!nav) return;
      const top = pane.getBoundingClientRect().top;
      const sticky = getComputedStyle(nav).position === "sticky";
      if (
        (sticky && top < nav.getBoundingClientRect().bottom) ||
        (compact && top > root.ownerDocument.documentElement.clientHeight * 0.45)
      )
        landCharacterTarget(pane);
    });
  }

  const replacingDetails = Boolean(
    saved && detailsRevision !== revision && !detailsQuery.data,
  );
  const replacingDetailsError = replacingDetails && sheetQuery.error;
  const details = (
    <>
      {(replacingDetailsError ||
        (detailsQuery.error && detailsRevision === revision)) && (
        <ErrorNotice
          error={replacingDetailsError || detailsQuery.error}
          title="Could not load import details"
          action={
            <Button
              onClick={() =>
                void (replacingDetailsError
                  ? retryRead(sheetQuery.refetch)
                  : retryRead(detailsQuery.refetch, detailsRevision))
              }
            >
              Retry
            </Button>
          }
        />
      )}
      {!detailsQuery.data &&
        !replacingDetailsError &&
        (detailsQuery.isFetching || replacingDetails) && (
          <LoadingStatus label="Loading import details…" />
        )}
      {detailsQuery.data && (
        <ImportDetails key={detailsRevision} details={detailsQuery.data} />
      )}
    </>
  );
  const stats = {
    key: "stats",
    label: characterSectionLabels.stats,
    children: <div className="character-sheet__pane">{renderSection("stats")}</div>,
  };
  const items = [
    stats,
    ...visibleSections.map((kind) => ({
      key: kind,
      label: characterSectionLabels[kind],
      children: <div className="character-sheet__pane">{renderSection(kind)}</div>,
    })),
    ...(reviewSummary
      ? [
          {
            key: "review",
            label: "Import summary",
            children: <div className="character-sheet__pane">{reviewSummary}</div>,
          },
        ]
      : []),
    ...(showDetails
      ? [
          {
            key: "details",
            label: "Additional import details",
            children: <div className="character-sheet__pane">{details}</div>,
          },
        ]
      : []),
  ];
  const find = (compact: boolean) =>
    sheet &&
    (hasSheetFacts || status.entries.length > 0) && (
      <div className="character-sheet__toolbar">
        <CharacterFind
          key={characterKey ?? generation ?? sheet.name}
          resetOnSheetChange={draftSheet !== undefined}
          inputId={findInputId}
          compact={compact}
          sheet={sheet}
          status={status}
          sectionLabels={characterSectionLabels}
          onMatch={(match) => {
            if (match.section !== "status") setSelected(match.section);
            if (match.spellView)
              selectSpellView(match.spellView.groupKey, match.spellView.list);
            if (snapshot) setLanding({ match, snapshot, generation });
          }}
        />
      </div>
    );
  return (
    <>
      {renderHeader?.(
        showSavedDetails
          ? (opener) => {
              setDetailsOpener(opener);
              setSavedDetailsOpen(true);
            }
          : undefined,
      )}
      <div
        ref={sheetRoot}
        className={`character-sheet character-sheet--shared${documentFlow ? " character-sheet--document" : ""}`}
      >
        {sheet?.status && (
          <CharacterStatus
            status={sheet.status}
            entries={status.entries}
            anchorPrefix={anchorPrefix}
            highlightedRowId={highlightedRowId}
          />
        )}
        {hasSheetFacts || visible.size > 1 ? (
          <Tabs
            className="character-sheet__tabs"
            size="small"
            activeKey={selectedTab}
            onChange={selectSection}
            renderTabBar={(props, TabBar) => (
              <CharacterSheetNavigation
                tabs={<TabBar {...props} />}
                find={find}
                sections={items}
                selected={selectedTab}
                onSelect={selectSection}
              />
            )}
            items={items}
          />
        ) : (
          <>
            {find(false)}
            {stats.children}
          </>
        )}
      </div>
      {renderHeader && (
        <AtlasModal
          open={showDetailsDialog}
          title="Additional import details"
          layout="document"
          footer={null}
          onCancel={closeDetails}
          afterClose={restoreDetailsFocus}
          focusable={{ focusTriggerAfterClose: false }}
        >
          <div ref={detailsDialogContent}>{showDetailsDialog && details}</div>
        </AtlasModal>
      )}
    </>
  );
}

function SheetGroup({
  group,
  links,
  generation,
  children,
  anchorPrefix,
  onRuleTarget,
  actionGroup,
  highlightedRowId,
  checksGroup,
  headingId,
}: SheetPresentation & {
  group: SheetGroupView;
  actionGroup: boolean;
  checksGroup: boolean;
  headingId?: string;
  children?: ReactNode;
}) {
  if (group.kind === "focus_pool") {
    const points = group.rows[0]?.summary_value;
    if (points === undefined) return null;
    return (
      <p
        className="character-magic__focus-pool"
        data-character-find-hit={findHit(
          highlightedRowId,
          group.rows[0]?.occurrence_id,
        )}
        id={
          group.rows[0]?.occurrence_id
            ? `${anchorPrefix}-${group.rows[0].occurrence_id}`
            : undefined
        }
        tabIndex={-1}
      >
        <strong>{group.label}</strong> {points} {points === "1" ? "point" : "points"}
      </p>
    );
  }
  const lore = checksGroup && group.label === "Lore";
  const skills = group.kind === "skills" || lore;
  const quickChecks =
    group.kind === "attributes" || group.label === "Perception & saves";
  const compact = !skills && group.rows.every((row) => row.summary_value !== undefined);
  const items = group.rows.map((row, index) => {
    const content = (
      <SheetRow
        row={row}
        links={links}
        generation={generation}
        anchorPrefix={anchorPrefix}
        onRuleTarget={onRuleTarget}
        skill={skills}
        action={actionGroup}
      />
    );
    const key = row.occurrence_id ?? index;
    const hit = findHit(highlightedRowId, row.occurrence_id);
    return compact ? (
      <div key={key} data-character-find-hit={hit}>
        {content}
      </div>
    ) : (
      <li key={key} data-character-find-hit={hit}>
        {content}
      </li>
    );
  });
  const strikes = actionGroup && group.rows.some((row) => row.strike);
  return (
    <section
      aria-label={quickChecks || skills ? group.label : undefined}
      className={
        lore
          ? "character-sheet__skills character-sheet__lore"
          : skills
            ? "character-sheet__skills"
            : quickChecks
              ? "character-sheet__quick-checks"
              : undefined
      }
    >
      {!quickChecks && (
        <h3
          className={skills ? "sr-only" : undefined}
          id={headingId}
          tabIndex={headingId ? -1 : undefined}
        >
          {group.label}
        </h3>
      )}
      {strikes && (
        <div className="character-sheet__strike-labels" aria-hidden="true">
          <span>Strike</span>
          <span>Attack</span>
          <span>Damage</span>
        </div>
      )}
      {items.length > 0 &&
        (compact ? (
          <div className="record-fact-list">{items}</div>
        ) : (
          <ul
            className={skills ? "character-sheet__rank-list" : "character-sheet__rows"}
          >
            {items}
          </ul>
        ))}
      {children}
    </section>
  );
}

function SheetRow({
  row,
  links,
  generation,
  anchorPrefix,
  onRuleTarget,
  skill,
  action,
}: SheetPresentation & {
  row: SheetRowView;
  skill: boolean;
  action: boolean;
}) {
  const label = (
    <SheetLabel
      row={row}
      links={links}
      generation={generation}
      anchorPrefix={anchorPrefix}
      onRuleTarget={onRuleTarget}
    />
  );
  if (skill) {
    const rank = row.facts.find((fact) => fact.label === "Rank")?.value;
    const recorded = row.facts.find((fact) => fact.label === "Recorded rank")?.value;
    const modifier = row.facts.find((fact) => fact.label === "Base modifier")?.value;
    const hasDetails = row.facts.some((fact) => fact.label !== "Rank");
    const modifierValue = modifier ? (
      <span className="character-sheet__skill-number">{modifier}</span>
    ) : (
      <span aria-label="Modifier unavailable">—</span>
    );
    return (
      <div className="character-sheet__skill">
        <strong>{label}</strong>
        <small>{rank ?? (recorded ? `${recorded} (recorded)` : "Unknown")}</small>
        {hasDetails ? (
          <ValueExplanation
            label={`Show details for ${row.label}`}
            title={row.label}
            content={<SheetFacts facts={row.facts} />}
          >
            {modifierValue}
          </ValueExplanation>
        ) : (
          modifierValue
        )}
      </div>
    );
  }
  if (row.summary_value !== undefined) {
    const hasDetails =
      row.facts.length > 1 ||
      (row.facts.length === 1 && row.facts[0].value !== row.summary_value);
    return (
      <FactRow label={label}>
        {(!hasDetails || row.summary_help) && (
          <ReferenceHelpLink help={row.summary_help} generation={generation}>
            {row.summary_value}
          </ReferenceHelpLink>
        )}
        {hasDetails && (
          <ValueExplanation
            label={`Show details for ${row.label}`}
            title={row.label}
            content={<SheetFacts facts={row.facts} />}
            iconOnly={Boolean(row.summary_help)}
          >
            {row.summary_value}
          </ValueExplanation>
        )}
      </FactRow>
    );
  }
  const origin = row.granted_by && row.granted_by.label !== row.label && (
    <span className="character-sheet__grant">
      Granted by{" "}
      <ReferenceHelpLink
        help={{
          definition_key: null,
          destination: { kind: "record", navigation: row.granted_by.navigation },
        }}
        generation={generation}
      >
        {row.granted_by.label}
      </ReferenceHelpLink>
    </span>
  );
  if (row.strike) {
    const { attack, damage } = row.strike;
    return (
      <div className="character-sheet__strike">
        <strong className="character-sheet__action-title">{label}</strong>
        {attack !== undefined && (
          <span
            className="character-sheet__strike-attack"
            aria-label={`Attack ${attack >= 0 ? "+" : ""}${attack}`}
          >
            <small>Attack</small>
            <strong>
              {attack >= 0 ? "+" : ""}
              {attack}
            </strong>
          </span>
        )}
        {damage.length > 0 && (
          <dl className="character-sheet__strike-damage">
            {damage.map((part, index) => (
              <div key={index}>
                <dt
                  className={
                    part.label === "Damage" || part.label === "Weapon damage"
                      ? "character-sheet__strike-ordinary-label"
                      : undefined
                  }
                >
                  {part.label}
                </dt>
                <dd>{part.display_value ?? part.value}</dd>
              </div>
            ))}
          </dl>
        )}
        <SheetFacts facts={row.facts} className="character-sheet__strike-context" />
      </div>
    );
  }
  if (action) {
    return (
      <div className="character-sheet__action">
        <div>
          <strong className="character-sheet__action-title">{label}</strong>
          {origin}
        </div>
        <SheetFacts facts={row.facts} className="character-sheet__action-facts" />
      </div>
    );
  }
  return (
    <>
      <strong className={row.action_cost ? "character-sheet__action-title" : undefined}>
        {label}
      </strong>
      {origin}
      <SheetFacts facts={row.facts} />
    </>
  );
}

function ImportDetails({ details }: { details: ImportDetailsView }) {
  const previous = details.previous_fields ?? [];
  if (!previous.length) {
    return <ImportFields fields={details.fields} showSingleCollection />;
  }
  if (!details.fields.length) {
    return (
      <>
        <p>These details appear in the previous import only.</p>
        <ImportFields fields={previous} showSingleCollection />
      </>
    );
  }
  return (
    <Collapse
      defaultActiveKey={["incoming"]}
      items={[
        {
          key: "incoming",
          label: "Incoming import",
          children: <ImportFields fields={details.fields} />,
        },
        {
          key: "previous",
          label: "Previous import",
          children: <ImportFields fields={previous} />,
        },
      ]}
    />
  );
}

function ImportFields({
  fields,
  showSingleCollection = false,
}: {
  fields: ImportFieldView[];
  showSingleCollection?: boolean;
}) {
  const [onlyField] = fields;
  if (showSingleCollection && fields.length === 1 && onlyField?.collection) {
    return (
      <section className="character-sheet__import-collection">
        <h3>{onlyField.display_label ?? onlyField.label}</h3>
        <ImportFields fields={onlyField.children} />
      </section>
    );
  }
  return (
    <ul className="character-sheet__details">
      {fields.map((field, index) => {
        const label = field.display_label ?? field.label;
        return (
          <li key={`${field.label}-${index}`}>
            {field.collection ? (
              <ImportCollection field={field} label={label} />
            ) : field.scalar_kind === "source_fragment" ? (
              <details>
                <summary>{label}</summary>
                <pre className="character-sheet__source-fragment">{field.value}</pre>
              </details>
            ) : (
              <FactRow label={label}>
                {field.scalar_kind === "text" &&
                field.value !== undefined &&
                /^(?:true|false|null|-?\d+(?:\.\d+)?(?:e[+-]?\d+)?)$/i.test(field.value)
                  ? JSON.stringify(field.value)
                  : field.value}
              </FactRow>
            )}
          </li>
        );
      })}
    </ul>
  );
}

function ImportCollection({ field, label }: { field: ImportFieldView; label: string }) {
  const [opened, setOpened] = useState(false);
  return (
    <details
      onToggle={(event) => {
        if (event.currentTarget.open) setOpened(true);
      }}
    >
      <summary>{label}</summary>
      {opened && <ImportFields fields={field.children} />}
    </details>
  );
}
