import { progressionScrollOwner } from "../../shared/records/progressionScroller";
import { ProgressionRelationshipIdentity } from "../../shared/records/ProgressionRelationship";
import { AtlasTooltip } from "../../shared/ui/AtlasTooltip";
import { useInfiniteQuery, type InfiniteData } from "@tanstack/react-query";
import { Button, Input, type InputRef } from "antd";
import { BookOpen, Search } from "lucide-react";
import {
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type MouseEvent,
  type ReactNode,
} from "react";
import { AtlasButtonLink, AtlasLink } from "../../app/AtlasLink";
import {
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

const categories: { id: ProgressionBrowseCategory; label: string }[] = [
  { id: "skills", label: "Skills" },
  { id: "classes", label: "Classes" },
  { id: "archetypes", label: "Archetypes" },
  { id: "ancestries", label: "Ancestries" },
  { id: "companions", label: "Companions" },
];

export type FinderBookmark = {
  scroll: number;
  subject?: string;
  rules?: boolean;
  pages?: number;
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
  const categoriesLabel = useId();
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
  const input: ProgressionFinderInput = text
    ? { kind: "search", text: settledText }
    : { kind: "browse", category: draft.category };
  const pendingText = !!text && text !== settledText;
  const label =
    input.kind === "search"
      ? input.text
      : categories.find((category) => category.id === input.category)?.label;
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
        { artifact_generation: generation!, input, offset: pageParam },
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
  const groups = query.data?.pages[0]?.directory ?? [];
  const hasMatches = matches.length > 0 || groups.length > 0;
  const previous = query.data?.pages[0]?.finderInput;
  const retaining = hasMatches && (pendingText || query.isPlaceholderData);
  const shown = retaining ? previous : input;
  const grid = shown?.kind === "browse" && shown.category === "skills";
  const compactCompanions = shown?.kind === "browse" && shown.category === "companions";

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
    if (query.hasNextPage && pages < (bookmark.pages ?? 0)) {
      if (!query.error && !query.isFetching) void query.fetchNextPage();
      return;
    }
    initialBookmark.current = null;
    setBookmark(bookmark, criteria);
    const list = results.current;
    if (list) progressionScrollOwner(list).scrollTop = bookmark.scroll;
    const target = [...(list?.querySelectorAll<HTMLAnchorElement>("a") ?? [])].find(
      (link) =>
        link.dataset.progressionSubject === bookmark.subject &&
        link.hasAttribute("data-directory-rules") === Boolean(bookmark.rules),
    );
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
      <div className="progression-finder__controls">
        <Input
          ref={field}
          value={draft.text}
          aria-label="Find a progression subject"
          allowClear
          autoComplete="off"
          autoCorrect="off"
          spellCheck={false}
          placeholder="Find a progression subject"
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
        <div className="progression-finder__category-caption">
          <span id={categoriesLabel}>Browse by category</span>
          <span aria-hidden={!text || undefined}>
            Choosing a category clears the search.
          </span>
        </div>
        <div
          className="progression-finder__categories"
          role="group"
          aria-labelledby={categoriesLabel}
        >
          {categories.map(({ id, label }) => (
            <Button
              key={id}
              type={!text && draft.category === id ? "primary" : "default"}
              aria-pressed={!text && draft.category === id}
              onClick={() => update({ text: "", category: id })}
            >
              {label}
            </Button>
          ))}
        </div>
        <ProgressionPreparationStatus
          message={retaining ? `Updating results for ${text || label}…` : undefined}
        />
      </div>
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
            groups={groups}
            subjectLink={(node) => subjectLink(node, node.label, true)}
            readResult={readResult}
          />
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

function jumpToHeading(id: string) {
  const target = document.getElementById(id);
  target?.scrollIntoView({ block: "start" });
  target?.focus({ preventScroll: true });
}

function DirectoryJumps({
  label,
  targets,
}: {
  label: string;
  targets: { id: string; label: string }[];
}) {
  if (targets.length < 2) return null;
  return (
    <nav className="progression-directory__jumps" aria-label={label}>
      {targets.map((target) => (
        <Button
          key={target.id}
          type="link"
          size="small"
          onClick={() => jumpToHeading(target.id)}
        >
          {target.label}
        </Button>
      ))}
    </nav>
  );
}

function ProgressionDirectory({
  category,
  groups,
  ...actions
}: DirectoryItemActions & {
  category: ProgressionBrowseCategory;
  groups: ProgressionDirectoryGroupView[];
}) {
  const prefix = useId();
  const sectionId = (key: string) => `${prefix}-${category}-${key}`;
  return (
    <div className="progression-directory">
      <DirectoryJumps
        label="Jump to directory section"
        targets={groups.map(({ key, label }) => ({ id: sectionId(key), label }))}
      />
      {groups.map((group) => (
        <section className="progression-directory__group" key={group.key}>
          {category !== "classes" && (
            <h3 id={sectionId(group.key)} tabIndex={-1}>
              {group.label}
            </h3>
          )}
          {category === "archetypes" && group.key === "other" ? (
            <AlphabeticalDirectory
              id={sectionId(group.key)}
              group={group}
              {...actions}
            />
          ) : (
            <DirectoryEntries
              category={category}
              entries={group.entries}
              label={category === "classes" ? "Progression subjects" : group.label}
              {...actions}
            />
          )}
        </section>
      ))}
    </div>
  );
}

function AlphabeticalDirectory({
  id,
  group,
  ...actions
}: DirectoryItemActions & {
  id: string;
  group: ProgressionDirectoryGroupView;
}) {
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
  const visible = buckets.filter(({ entries }) => entries.length);
  return (
    <>
      <DirectoryJumps
        label="Jump to other archetypes by name"
        targets={visible.map(({ key, label }) => ({ id: `${id}-${key}`, label }))}
      />
      {visible.map(({ key, label, entries }) => (
        <div className="progression-directory__range" key={key}>
          <h4 id={`${id}-${key}`} tabIndex={-1}>
            {label}
          </h4>
          <DirectoryEntries
            category="archetypes"
            entries={entries}
            label={`${group.label} ${label}`}
            {...actions}
          />
        </div>
      ))}
    </>
  );
}

function DirectoryEntries({
  category,
  entries,
  label,
  subjectLink,
  readResult,
}: DirectoryItemActions & {
  category: ProgressionBrowseCategory;
  entries: ProgressionDirectoryEntryView[];
  label: string;
}) {
  const rulesLabel = category === "classes" ? "Class rules" : "Archetype rules";
  return (
    <ul
      className="progression-finder__matches progression-directory__entries"
      aria-label={label}
    >
      {entries.map(({ node, explorable, source, detail, journal, heritage_count }) => {
        const facts = [
          source,
          category === "archetypes" && detail === `${node.label} Dedication`
            ? undefined
            : detail,
          heritage_count > 0 &&
            `${heritage_count} ${heritage_count === 1 ? "heritage" : "heritages"}`,
        ].filter((fact): fact is string => Boolean(fact));
        const record = explorable ? undefined : node.navigation;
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
            <ProgressionRelationshipIdentity
              title={explorable ? subjectLink(node) : node.label}
              level={node.level}
              facts={facts}
              actions={actions}
            />
          </li>
        );
      })}
    </ul>
  );
}
