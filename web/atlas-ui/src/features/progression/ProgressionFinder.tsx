import {
  progressionScrollBounds,
  progressionScrollOwner,
} from "../../shared/records/progressionScroller";
import { ProgressionRelationshipIdentity } from "../../shared/records/ProgressionRelationship";
import { AtlasTooltip } from "../../shared/ui/AtlasTooltip";
import { useInfiniteQuery, type InfiniteData } from "@tanstack/react-query";
import { DirectoryHeader } from "../../shared/ui/pages/EntityIndexPage";
import { Button, Input, Select, type InputRef } from "antd";
import {
  BookOpen,
  Search,
  GraduationCap,
  Award,
  Shield,
  Swords,
  Dna,
  PawPrint,
} from "lucide-react";
import {
  useContext,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent,
  type ReactNode,
} from "react";
import { ProgressionActivation } from "../../shared/records/ProgressionSubjectLink";
import { AtlasButtonLink, AtlasLink } from "../../app/AtlasLink";
import {
  browseCategories,
  limitProgressionText,
  type ProgressionResults,
} from "../../app/progressionLocation";
import { recordDestination } from "../../app/destinations";
import { isPrimaryActivation } from "../../app/navigation";
import { findProgressionSubjects } from "../../api/atlasApi";
import {
  ProgressionPreparationStatus,
  ProgressionSubjectLink,
} from "../../shared/records/ProgressionSubjectLink";
import type {
  ProgressionBrowseCategory,
  ProgressionDirectoryEntryView,
  ProgressionDirectoryGroupView,
  ProgressionFinderInput,
  ProgressionFinderView,
  ProgressionSubjectView,
  RecordNavigationView,
} from "../../generated/atlas";
import { boundReferenceMeta } from "../../shared/queries/referenceQueries";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { useReferenceRecordNavigation } from "../../shared/records/ReferenceHelp";
import { LoadingStatus } from "../../shared/ui/LoadingStatus";
import {
  invalidProgressionResponse,
  progressionNeedsReload,
} from "../../shared/records/recordExploreQueries";

const categoryPresentation = {
  feats: { label: "Feats", icon: Award },
  skills: { label: "Skills", icon: GraduationCap },
  classes: { label: "Classes", icon: Shield },
  archetypes: { label: "Archetypes", icon: Swords },
  ancestries: { label: "Ancestries", icon: Dna },
  companions: { label: "Companions", icon: PawPrint },
} satisfies Record<ProgressionBrowseCategory, { label: string; icon: typeof Shield }>;
const categories = browseCategories.map((id) => ({ id, ...categoryPresentation[id] }));

export type FinderBookmark = {
  scroll: number;
  subject?: string;
  rules?: boolean;
  pages?: number;
  changedMode?: boolean;
};
type FinderPage = ProgressionFinderView & { finderInput: ProgressionFinderInput };

// Initial readiness binds the existing input. Retiring a known generation
// must still discard pending focus, pagination and bookmark restoration.
export function useFinderVisitKey(visit: string, generation?: string) {
  const [bound, setBound] = useState({ generation, revision: 0 });
  if (generation !== bound.generation) {
    setBound({
      generation,
      revision: bound.revision + (bound.generation === undefined ? 0 : 1),
    });
  }
  return JSON.stringify([visit, bound.revision]);
}

export function ProgressionFinder({
  generation,
  criteria,
  getBookmark,
  setBookmark,
  onCriteria,
  onActivateResult,
  onEdit,
  onReload,
  focusSearch,
  active,
}: {
  generation?: string;
  criteria: ProgressionResults;
  getBookmark: (criteria: ProgressionResults) => FinderBookmark;
  setBookmark: (bookmark: FinderBookmark, criteria: ProgressionResults) => void;
  onCriteria: (criteria: ProgressionResults) => void;
  onActivateResult: (bookmark: FinderBookmark, criteria: ProgressionResults) => void;
  onEdit: () => void;
  onReload: () => void;
  focusSearch: boolean;
  active: boolean;
}) {
  const openReference = useReferenceRecordNavigation();
  const directoryId = useId();
  const field = useRef<InputRef>(null);
  const results = useRef<HTMLDivElement>(null);
  const scrollOwner = () => results.current && progressionScrollOwner(results.current);
  const nextFocus = useRef<number>(null);
  const resetScroll = useRef(false);
  const initialBookmark = useRef<FinderBookmark | null>(getBookmark(criteria));
  const [draft, setDraft] = useState(criteria);
  const [settledText, setSettledText] = useState(draft.text.trim());
  const text = draft.text.trim();
  useEffect(() => {
    if (text === settledText) return;
    const timer = window.setTimeout(() => setSettledText(text), 200);
    return () => window.clearTimeout(timer);
  }, [settledText, text]);
  const graph = useContext(ProgressionActivation)?.mode === "graph";
  const input: ProgressionFinderInput = text
    ? {
        kind: "search",
        text: settledText,
        ...(!graph && { omit_spellcasting_indexes: true }),
      }
    : { kind: "browse", category: draft.category };
  const pendingText = !!text && text !== settledText;
  const label =
    input.kind === "search" ? input.text : categoryPresentation[input.category].label;
  const query = useInfiniteQuery<
    FinderPage,
    Error,
    InfiniteData<FinderPage, number>,
    readonly unknown[],
    number
  >({
    queryKey: ["progression-finder", generation, input],
    enabled: active && Boolean(generation && !pendingText),
    meta: boundReferenceMeta(generation),
    initialPageParam: 0,
    staleTime: Infinity,
    placeholderData: (previous) =>
      previous?.pages[0]?.artifact_generation === generation ? previous : undefined,
    retry: false,
    queryFn: async ({ pageParam, signal }): Promise<FinderPage> => {
      const result = await findProgressionSubjects(
        {
          artifact_generation: generation!,
          input,
          offset: pageParam,
        },
        signal,
      );
      if (
        result.artifact_generation !== generation ||
        (result.next_offset != null && result.next_offset <= pageParam)
      )
        throw invalidProgressionResponse();
      return { ...result, finderInput: input };
    },
    getNextPageParam: (page) => page.next_offset ?? undefined,
  });
  const matches = query.data?.pages.flatMap((page) => page.matches) ?? [];
  const directory = query.data?.pages[0]?.directory;
  const groups = directory ?? [];
  const hasMatches = matches.length > 0 || groups.length > 0;
  const previous = query.data?.pages[0]?.finderInput;
  const retaining = hasMatches && (pendingText || query.isPlaceholderData);
  const shown = retaining ? previous : input;
  const grid = shown?.kind === "browse" && shown.category === "skills";
  const compactCompanions = shown?.kind === "browse" && shown.category === "companions";

  const directoryCategory = shown?.kind === "browse" ? shown.category : undefined;
  const sections = useMemo(
    () =>
      (directory ?? []).map((group) => ({
        ...group,
        id: directoryId + "-" + directoryCategory + "-" + group.key,
        ranges:
          directoryCategory === "archetypes" && group.key === "other"
            ? alphabeticalGroups(group)
            : [],
      })),
    [directory, directoryCategory, directoryId],
  );
  const targets = useMemo(
    () =>
      directoryCategory === "classes"
        ? []
        : sections.flatMap(({ id, label, ranges }) => [
            { id, label, sub: false },
            ...ranges.map((range) => ({
              id: id + "-" + range.key,
              label: range.label,
              sub: true,
            })),
          ]),
    [sections, directoryCategory],
  );
  const [visible, setVisible] = useState<string>();
  // Short landscapes scroll the whole Finder. Capture the focused result
  // or the first visible row before the scroll container or row heights change.
  useLayoutEffect(() => {
    const list = results.current;
    if (!list) return;
    const frame = list.parentElement;
    let anchor: { node: HTMLElement; offset: number } | undefined;
    let pane = progressionScrollOwner(list);
    let width = pane.clientWidth;
    let height = pane.clientHeight;

    const capture = (event?: Event) => {
      // Ignore scroll resets from the previous layout until resize has
      // transferred its anchor. The category index also scrolls independently.
      if (
        event?.type === "scroll" &&
        (event.target !== pane ||
          pane !== progressionScrollOwner(list) ||
          width !== pane.clientWidth ||
          height !== pane.clientHeight)
      )
        return;
      const { top, bottom } = progressionScrollBounds(pane);
      const focused = list.ownerDocument.activeElement;
      const entry =
        focused instanceof HTMLElement &&
        list.contains(focused) &&
        focused.closest("li")
          ? focused
          : undefined;
      const rect = entry?.getBoundingClientRect();
      if (entry && rect && rect.bottom > top && rect.top < bottom) {
        anchor = { node: entry, offset: rect.top - top };
      } else {
        const row = firstVisibleRow(list, top);
        anchor =
          pane.scrollTop > 0 && row
            ? { node: row, offset: row.getBoundingClientRect().top - top }
            : undefined;
      }
      const current = [...targets]
        .reverse()
        .find(
          ({ id }) =>
            (directoryStart(id)?.getBoundingClientRect().top ?? Infinity) <= top + 12,
        );
      setVisible(current?.id ?? targets[0]?.id);
    };
    const reflow = () => {
      pane = progressionScrollOwner(list);
      width = pane.clientWidth;
      height = pane.clientHeight;
      if (anchor?.node.isConnected) {
        const { node, offset } = anchor;
        const rect = node.getBoundingClientRect();
        const header =
          node
            .closest(".progression-directory__table")
            ?.querySelector<HTMLElement>(".progression-directory__header") ??
          list.querySelector<HTMLElement>(".progression-directory__skills");
        const inset =
          header && getComputedStyle(header).position === "sticky"
            ? header.offsetHeight
            : 0;
        const desired =
          node === list.ownerDocument.activeElement
            ? Math.max(inset, Math.min(offset, height - rect.height - 4))
            : offset;
        pane.scrollTop += rect.top - progressionScrollBounds(pane).top - desired;
      }
      capture();
    };
    frame?.addEventListener("scroll", capture, true);
    list.addEventListener("focusin", capture);
    const observer =
      typeof ResizeObserver === "undefined" ? undefined : new ResizeObserver(reflow);
    observer?.observe(list);
    if (frame) observer?.observe(frame);
    capture();
    return () => {
      frame?.removeEventListener("scroll", capture, true);
      list.removeEventListener("focusin", capture);
      observer?.disconnect();
    };
  }, [targets]);
  const settledQuery = text ? settledText : "";
  const category = draft.category;
  const shownCriteria: ProgressionResults =
    shown?.kind === "browse"
      ? { text: "", category: shown.category }
      : { text: shown?.text ?? "", category: draft.category };
  useEffect(() => {
    if (!active || pendingText || query.isPlaceholderData || query.isPending) return;
    if (settledQuery !== criteria.text || category !== criteria.category)
      onCriteria({ text: settledQuery, category });
  }, [
    active,
    category,
    criteria.category,
    criteria.text,
    onCriteria,
    pendingText,
    query.isPending,
    query.isPlaceholderData,
    settledQuery,
  ]);
  const waitingForResults = pendingText || query.isPending || query.isPlaceholderData;
  useLayoutEffect(() => {
    if (!active || waitingForResults) return;
    if (!resetScroll.current) return;
    resetScroll.current = false;
    const pane = scrollOwner();
    if (pane) pane.scrollTop = 0;
    setBookmark({ scroll: 0 }, shownCriteria);
  });

  useLayoutEffect(() => {
    if (!active || waitingForResults) return;
    const bookmark = initialBookmark.current;
    const pages = query.data?.pages.length ?? 0;
    if (!bookmark) {
      if (query.isSuccess && pages > 1) {
        const saved = getBookmark(shownCriteria);
        if (saved.pages !== pages) setBookmark({ ...saved, pages }, shownCriteria);
      }
      return;
    }
    if (query.error && !query.data) return;
    const list = results.current;
    const target = [...(list?.querySelectorAll<HTMLAnchorElement>("a") ?? [])].find(
      (link) =>
        link.dataset.progressionSubject === bookmark.subject &&
        link.hasAttribute("data-directory-rules") === Boolean(bookmark.rules),
    );
    // A different destination mode can shift the result across a page
    // boundary. Restore the subject by identity, never by its old offset.
    const { changedMode, ...saved } = bookmark;
    if (
      query.hasNextPage &&
      (pages < (saved.pages ?? 0) ||
        (changedMode && graph && saved.subject && !target && pages === saved.pages))
    ) {
      if (!query.error && !query.isFetching) void query.fetchNextPage();
      if (!query.error) return;
    }
    initialBookmark.current = null;
    setBookmark(
      { ...saved, pages, subject: target ? saved.subject : undefined },
      criteria,
    );
    if (list) progressionScrollOwner(list).scrollTop = saved.scroll;
    if (target) {
      target.scrollIntoView({ block: "nearest" });
      target.focus({ preventScroll: true });
    } else if (focusSearch && document.activeElement === document.body) {
      field.current?.focus({ preventScroll: true });
    }
  });

  useEffect(() => {
    if (nextFocus.current == null || query.isFetchingNextPage) return;
    const row = results.current?.querySelectorAll("li")[nextFocus.current];
    nextFocus.current = null;
    row?.querySelector<HTMLElement>("[data-finder-result]")?.focus();
  }, [matches.length, query.isFetchingNextPage]);

  function update(next: ProgressionResults) {
    if (next.text.trim() !== text || (!text && next.category !== draft.category)) {
      resetScroll.current = true;
    }
    initialBookmark.current = null;
    onEdit();
    setDraft(next);
  }

  function rememberResult(node: ProgressionSubjectView) {
    if (retaining) {
      setDraft(shownCriteria);
      setSettledText(shownCriteria.text);
      resetScroll.current = false;
    }
    onActivateResult(
      {
        scroll: scrollOwner()?.scrollTop ?? 0,
        subject: JSON.stringify(node.subject),
        pages: query.data?.pages.length,
      },
      shownCriteria,
    );
  }

  function readResult(
    event: MouseEvent<HTMLElement>,
    node: ProgressionSubjectView,
    navigation: RecordNavigationView,
    rules: boolean,
  ) {
    if (!isPrimaryActivation(event)) return;
    setBookmark(
      {
        scroll: scrollOwner()?.scrollTop ?? 0,
        subject: JSON.stringify(node.subject),
        pages: query.data?.pages.length,
        rules,
      },
      shownCriteria,
    );
    if (!openReference) return;
    event.preventDefault();
    openReference(navigation.record_key, event.currentTarget, navigation);
  }

  function subjectLink(
    node: ProgressionSubjectView,
    label = node.label,
    finderResult = false,
  ) {
    return (
      <ProgressionSubjectLink
        subject={node.subject}

        visitScope={node.visit_scope}
        finderResult={finderResult}
        fromResults
        label={node.label}
        accessibleLabel={label !== node.label ? node.label : undefined}
        onActivate={() => rememberResult(node)}
      >
        {label}
      </ProgressionSubjectLink>
    );
  }

  return (
    <div
      className="progression-finder"
      onScrollCapture={(event) => {
        const pane = scrollOwner();
        if (!pane || pane !== event.target) return;
        const bookmark = getBookmark(shownCriteria);
        setBookmark(
          {
            ...bookmark,
            scroll: pane.scrollTop,
            pages: Math.max(bookmark.pages ?? 0, query.data?.pages.length ?? 0),
          },
          shownCriteria,
        );
      }}
    >
      <DirectoryHeader title="Progression" />
      <div className="progression-finder__controls">
        <Input
          ref={field}
          value={draft.text}
          aria-label="Find a progression subject"
          allowClear
          autoComplete="off"
          autoCorrect="off"
          spellCheck={false}
          placeholder="Search all progression subjects"
          prefix={<Search size={16} aria-hidden="true" />}
          onChange={(event) =>
            update({ ...draft, text: limitProgressionText(event.target.value) })
          }
          onKeyDown={(event) => {
            if (event.key !== "ArrowDown" || retaining) return;
            const target =
              results.current?.querySelector<HTMLElement>("[data-finder-result]");
            if (!target) return;
            event.preventDefault();
            target.focus();
          }}
        />
        <ProgressionPreparationStatus
          message={retaining ? `Updating results for ${text || label}…` : undefined}
        />
      </div>
      <BrowseIndex
        selected={text ? undefined : category}
        select={(category) => update({ text: "", category })}
        targets={text || retaining ? [] : targets}
        current={visible}
      />
      <div className="progression-finder__results" ref={results}>
        {!retaining && (pendingText || query.isPending) && (
          <LoadingStatus label="Finding progression subjects…" />
        )}
        {!retaining && !pendingText && query.isSuccess && hasMatches && (
          <span className="sr-only" role="status">
            {matches.length +
              groups.reduce((total, group) => total + group.entries.length, 0)}{" "}
            subjects shown.
          </span>
        )}
        {!pendingText && query.error && (
          <ErrorNotice
            title="Progression subjects could not load"
            error={query.error}
            action={
              <Button
                onClick={() =>
                  progressionNeedsReload(query.error)
                    ? onReload()
                    : void (query.isFetchNextPageError
                        ? query.fetchNextPage()
                        : query.refetch())
                }
              >
                {progressionNeedsReload(query.error)
                  ? "Refresh reference data"
                  : "Retry"}
              </Button>
            }
          />
        )}
        {!pendingText && query.isSuccess && !hasMatches && (
          <p role="status">No matching progression subjects.</p>
        )}
        {shown?.kind === "browse" && groups.length > 0 && (
          <ProgressionDirectory
            category={shown.category}
            groups={sections}
            subjectLink={(node) => subjectLink(node, node.label, true)}
            readResult={readResult}
          />
        )}
        {matches.length > 0 && shown?.kind === "search" && <h2>Search results</h2>}
        {grid && matches.length > 0 && (
          <div className="progression-directory__columns progression-directory__skills">
            <span>Skill</span>
            <span>Proficiency rank</span>
          </div>
        )}
        {matches.length > 0 && (
          <ul
            className={
              grid
                ? "progression-finder__matches progression-finder__matches--skills"
                : compactCompanions
                  ? "progression-finder__matches progression-finder__matches--companions"
                  : "progression-finder__matches"
            }
            aria-label={compactCompanions ? "Companion types" : "Progression subjects"}
          >
            {matches.map((match) =>
              match.kind === "skill" ? (
                <li key={`skill:${match.label}`} className="progression-finder__match">
                  <strong tabIndex={-1} data-finder-result>
                    {match.label}
                  </strong>
                  <div className="progression-finder__ranks">
                    {match.ranks.map((node) => (
                      <span key={JSON.stringify(node.subject)}>
                        {subjectLink(
                          node,
                          node.fact?.kind === "proficiency"
                            ? node.fact.rank_label
                            : node.label,
                        )}
                      </span>
                    ))}
                  </div>
                </li>
              ) : (
                <li
                  key={JSON.stringify(match.node.subject)}
                  className="progression-finder__match"
                >
                  <ProgressionRelationshipIdentity
                    title={
                      <strong>{subjectLink(match.node, match.node.label, true)}</strong>
                    }
                    level={match.node.level}
                    metadata={match.description}
                  />
                </li>
              ),
            )}
          </ul>
        )}
        {query.hasNextPage && !retaining && !pendingText && (
          <Button
            loading={query.isFetchingNextPage}
            onClick={() => {
              nextFocus.current = matches.length;
              void query.fetchNextPage();
            }}
          >
            More results
          </Button>
        )}
      </div>
    </div>
  );
}

type DirectoryItemActions = {
  subjectLink: (node: ProgressionSubjectView) => ReactNode;
  readResult: (
    event: MouseEvent<HTMLElement>,
    node: ProgressionSubjectView,
    navigation: RecordNavigationView,
    rules: boolean,
  ) => void;
};

const otherArchetypeRanges = [
  { key: "a-f", label: "A–F", initial: /^[a-f]/i },
  { key: "g-l", label: "G–L", initial: /^[g-l]/i },
  { key: "m-r", label: "M–R", initial: /^[m-r]/i },
  { key: "s-z", label: "S–Z", initial: /^[s-z]/i },
];

function firstVisibleRow(list: HTMLElement, top: number) {
  const rows = list.getElementsByTagName("li");
  let low = 0;
  let high = rows.length;
  while (low < high) {
    const middle = (low + high) >>> 1;
    if (rows[middle].getBoundingClientRect().bottom > top) high = middle;
    else low = middle + 1;
  }
  return rows[low];
}

// A sticky heading can already be at the top even when its first row is
// far above the viewport. Navigate and track the group's natural position.
function directoryStart(id: string) {
  const heading = document.getElementById(id);
  return heading?.closest(".progression-directory__table") ?? heading;
}

function jumpToHeading(id: string) {
  directoryStart(id)?.scrollIntoView({ block: "start" });
  document.getElementById(id)?.focus({ preventScroll: true });
}

type Jump = { id: string; label: string; sub: boolean };
function BrowseIndex({
  selected,
  select,
  targets,
  current,
}: {
  selected?: ProgressionBrowseCategory;
  select: (category: ProgressionBrowseCategory) => void;
  targets: Jump[];
  current?: string;
}) {
  const jumps = (nested: boolean) =>
    targets
      .filter((t) => t.sub === nested)
      .map(({ id, label }) => (
        <Button
          key={id}
          type="link"
          aria-current={current === id ? "location" : undefined}
          onClick={() => jumpToHeading(id)}
        >
          {label}
        </Button>
      ));
  return (
    <aside className="progression-finder__index">
      {!selected && <p>Choosing a category clears the search.</p>}
      <div
        className="progression-finder__categories"
        role="group"
        aria-label="Browse by category"
      >
        {categories.map(({ id, label, icon: Icon }) => {
          return (
            <Button
              key={id}
              type="text"
              icon={<Icon size={18} aria-hidden="true" />}
              aria-pressed={selected === id}
              onClick={() => select(id)}
            >
              {label}
            </Button>
          );
        })}
      </div>
      {!!targets.length && (
        <nav
          className="progression-directory__jumps"
          aria-label="Jump to directory section"
        >
          {jumps(false)}
          {targets.some((t) => t.sub) && (
            <nav aria-label="Jump to other archetypes by name">{jumps(true)}</nav>
          )}
        </nav>
      )}
      <div className="progression-finder__menus">
        <Select
          aria-label="Browse by category"
          value={selected}
          placeholder="Browse instead"
          showSearch={false}
          options={categories.map(({ id, label }) => ({ label, value: id }))}
          onChange={select}
        />
        {!!targets.length && (
          <Select
            aria-label="Jump to directory section"
            value={current}
            placeholder="Jump to…"
            showSearch={false}
            options={targets.map(({ id, label }) => ({ label, value: id }))}
            popupMatchSelectWidth={false}
            onSelect={(id) => requestAnimationFrame(() => jumpToHeading(id))}
          />
        )}
      </div>
    </aside>
  );
}

function alphabeticalGroups(group: ProgressionDirectoryGroupView) {
  const classified = group.entries.map((entry) => ({
    entry,
    initial: entry.node.label
      .normalize("NFD")
      .replace(/^\p{M}+/u, "")
      .trimStart(),
  }));
  const buckets = otherArchetypeRanges.map((range) => ({
    key: range.key,
    label: range.label,
    entries: classified
      .filter(({ initial }) => range.initial.test(initial))
      .map(({ entry }) => entry),
  }));
  const unclassified = classified
    .filter(
      ({ initial }) =>
        !otherArchetypeRanges.some((range) => range.initial.test(initial)),
    )
    .map(({ entry }) => entry);
  if (unclassified.length)
    buckets.push({
      key: "other-letters",
      label: "Other titles",
      entries: unclassified,
    });
  return buckets.filter(({ entries }) => entries.length);
}

function ProgressionDirectory({
  category,
  groups,
  ...actions
}: DirectoryItemActions & {
  category: ProgressionBrowseCategory;
  groups: (ProgressionDirectoryGroupView & {
    id: string;
    ranges: ReturnType<typeof alphabeticalGroups>;
  })[];
}) {
  return (
    <div className="progression-directory">
      {groups.map(({ key, label, id, entries, ranges }) => (
        <section className="progression-directory__group" key={key}>
          {ranges.length ? (
            <>
              <h2 tabIndex={-1} id={id}>
                {label}
              </h2>
              {ranges.map((range) => (
                <DirectoryEntries
                  key={range.key}
                  id={id + "-" + range.key}
                  category={category}
                  group={key}
                  label={label + " " + range.label}
                  heading={range.label}
                  entries={range.entries}
                  nested
                  {...actions}
                />
              ))}
            </>
          ) : (
            <DirectoryEntries
              id={id}
              category={category}
              group={key}
              entries={entries}
              heading={category === "classes" ? undefined : label}
              label={category === "classes" ? "Progression subjects" : label}
              {...actions}
            />
          )}
        </section>
      ))}
    </div>
  );
}

function DirectoryEntries({
  category,
  id,
  group,
  heading,
  nested,
  entries,
  label,
  subjectLink,
  readResult,
}: DirectoryItemActions & {
  category: ProgressionBrowseCategory;
  id: string;
  group: string;
  heading?: string;
  nested?: boolean;
  entries: ProgressionDirectoryEntryView[];
  label: string;
}) {
  const rulesLabel = category === "classes" ? "Class rules" : "Archetype rules";
  const ancestry = category === "ancestries";
  const heritage = ancestry && (group === "versatile" || group === "unlinked");
  const archetype = category === "archetypes";
  const sourceTitle =
    ancestry &&
    entries[0]?.source &&
    entries.every((e) => e.source === entries[0].source)
      ? entries[0].source
      : undefined;
  const commonLevel =
    archetype &&
    entries[0]?.node.level != null &&
    entries.every((e) => e.node.level === entries[0].node.level)
      ? entries[0].node.level
      : undefined;
  const column = heritage
    ? "Heritage"
    : ancestry
      ? "Ancestry"
      : archetype
        ? "Archetype"
        : "Class";
  const detailTitle = ancestry ? "Heritages" : archetype ? "Level" : "Key attribute";
  if (category === "feats") {
    return (
      <div className="progression-directory__table" data-category={category}>
        <div className="progression-directory__title">
          <h2 id={id} tabIndex={-1}>
            {label}
          </h2>
        </div>
        <ul className="progression-finder__matches" aria-labelledby={id}>
          {entries.map(({ node }) => (
            <li
              key={JSON.stringify(node.subject)}
              className="progression-finder__match"
            >
              <strong>{subjectLink(node)}</strong>
            </li>
          ))}
        </ul>
      </div>
    );
  }
  const Heading = nested ? "h3" : "h2";
  return (
    <div
      className="progression-directory__table"
      data-category={category}
      data-heritage={heritage || undefined}
      data-uniform={commonLevel != null || undefined}
    >
      <div className="progression-directory__header">
        {heading && (
          <div className="progression-directory__title">
            <Heading id={id} tabIndex={-1}>
              {heading}
            </Heading>
            {commonLevel != null && <span>Level {commonLevel}</span>}
            {sourceTitle && <span>{sourceTitle}</span>}
          </div>
        )}
        <div className="progression-directory__columns">
          <span>{column}</span>
          {!heritage && commonLevel == null && <span>{detailTitle}</span>}
          {!sourceTitle && <span>Source</span>}
        </div>
      </div>
      <ul
        className="progression-finder__matches progression-directory__entries"
        aria-label={label}
      >
        {entries.map(
          ({ node, explorable, source, detail, journal, heritage_count }) => {
            const available = explorable;
            const record = available ? undefined : node.navigation;
            const actions = (record || journal) && (
              <>
                {record && (
                  <AtlasLink
                    {...recordDestination({
                      recordKey: record.record_key,
                      selection: record,
                    })}
                    data-finder-result
                    data-progression-subject={JSON.stringify(node.subject)}
                    aria-label={`Read ${node.label}`}
                    onClick={(event) => readResult(event, node, record, false)}
                  >
                    Read record
                  </AtlasLink>
                )}
                {journal && (
                  <AtlasTooltip title={rulesLabel}>
                    <AtlasButtonLink
                      {...recordDestination({
                        recordKey: journal.record_key,
                        selection: journal,
                      })}
                      className="inline-icon-action progression-directory__rules"
                      type="text"
                      icon={<BookOpen size={14} aria-hidden="true" />}
                      aria-label={`Read ${node.label} ${rulesLabel.toLowerCase()}`}
                      data-directory-rules
                      data-progression-subject={JSON.stringify(node.subject)}
                      onClick={(event) => readResult(event, node, journal, true)}
                    />
                  </AtlasTooltip>
                )}
              </>
            );
            return (
              <li
                key={JSON.stringify(node.subject)}
                className="progression-directory__entry"
              >
                <div>
                  <ProgressionRelationshipIdentity
                    title={available ? subjectLink(node) : node.label}
                    optionCount={available && heritage ? node.option_count : undefined}
                    actions={actions}
                  />
                  {archetype && detail && (
                    <div className="progression-directory__dedication">{detail}</div>
                  )}
                </div>
                {!heritage && commonLevel == null && (
                  <div className="progression-directory__fact">
                    {ancestry
                      ? heritage_count > 0 && (
                          <>
                            {heritage_count}
                            <span>
                              {" "}
                              {heritage_count === 1 ? "heritage" : "heritages"}
                            </span>
                          </>
                        )
                      : archetype
                        ? node.level != null && (
                            <>
                              <span>Level </span>
                              {node.level}
                            </>
                          )
                        : detail && (
                            <>
                              <span>Key attribute · </span>
                              {detail}
                            </>
                          )}
                  </div>
                )}
                {!sourceTitle && (
                  <div className="progression-directory__source">{source}</div>
                )}
              </li>
            );
          },
        )}
      </ul>
    </div>
  );
}
