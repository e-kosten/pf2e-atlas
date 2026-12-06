import { useInfiniteQuery, type InfiniteData } from "@tanstack/react-query";
import { Button, Input, Tooltip, type InputRef } from "antd";
import { BookOpen, Search } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { AtlasButtonLink, AtlasLink } from "../../app/AtlasLink";
import { recordDestination } from "../../app/destinations";
import { isPrimaryActivation } from "../../app/navigation";
import { findProgressionSubjects } from "../../api/atlasApi";
import { ProgressionSubjectLink } from "../../shared/records/ProgressionSubjectLink";
import type {
  ProgressionBrowseCategory,
  ProgressionDirectoryGroupView,
  ProgressionFinderInput,
  ProgressionFinderView,
  ProgressionGraphNodeView,
} from "../../generated/atlas";
import { referenceQueryMeta } from "../../shared/queries/referenceQueries";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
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

export type FinderDraft = { text: string; category?: ProgressionBrowseCategory };
export type FinderBookmark = { scroll: number; subject?: string; rules?: boolean };
type FinderPage = ProgressionFinderView & { finderInput: ProgressionFinderInput };

export function ProgressionFinder({
  generation,
  draft,
  getBookmark,
  setBookmark,
  onDraft,
  onReload,
  focusSearch,
  active,
}: {
  generation?: string;
  draft: FinderDraft;
  getBookmark: () => FinderBookmark;
  setBookmark: (bookmark: FinderBookmark) => void;
  onDraft: (draft: FinderDraft) => void;
  onReload: () => void;
  focusSearch: boolean;
  active: boolean;
}) {
  const field = useRef<InputRef>(null);
  const results = useRef<HTMLDivElement>(null);
  const nextFocus = useRef<number>(null);
  const initialBookmark = useRef<FinderBookmark | null>(getBookmark());
  const [settledText, setSettledText] = useState(draft.text.trim());
  const text = draft.text.trim();
  useEffect(() => {
    if (text === settledText) return;
    const timer = window.setTimeout(() => setSettledText(text), 200);
    return () => window.clearTimeout(timer);
  }, [settledText, text]);
  const input: ProgressionFinderInput | null = text
    ? { kind: "search", text: settledText }
    : draft.category
      ? { kind: "browse", category: draft.category }
      : null;
  const pendingText = !!text && text !== settledText;
  const label =
    input?.kind === "search"
      ? input.text
      : categories.find((category) => category.id === input?.category)?.label;
  const query = useInfiniteQuery<
    FinderPage,
    Error,
    InfiniteData<FinderPage, number>,
    readonly unknown[],
    number
  >({
    queryKey: ["progression-finder", generation, input],
    enabled: active && Boolean(generation && input && !pendingText),
    meta: referenceQueryMeta,
    initialPageParam: 0,
    staleTime: Infinity,
    placeholderData: (previous) =>
      previous?.pages[0]?.artifact_generation === generation ? previous : undefined,
    retry: false,
    queryFn: async ({ pageParam, signal }): Promise<FinderPage> => {
      const result = await findProgressionSubjects(
        { artifact_generation: generation!, input: input!, offset: pageParam },
        signal,
      );
      if (
        result.artifact_generation !== generation ||
        (result.next_offset != null && result.next_offset <= pageParam)
      )
        throw invalidProgressionResponse();
      return { ...result, finderInput: input! };
    },
    getNextPageParam: (page) => page.next_offset ?? undefined,
  });
  const matches = query.data?.pages.flatMap((page) => page.matches) ?? [];
  const groups = query.data?.pages[0]?.directory ?? [];
  const hasMatches = matches.length > 0 || groups.length > 0;
  const previous = query.data?.pages[0]?.finderInput;
  const previousLabel =
    previous?.kind === "search"
      ? previous.text
      : categories.find((category) => category.id === previous?.category)?.label;
  const retaining = hasMatches && (pendingText || query.isPlaceholderData);
  const shown = retaining ? previous : input;
  const grid = shown?.kind === "browse" && shown.category === "skills";

  useEffect(() => {
    if (!active || !focusSearch) return;
    const frame = requestAnimationFrame(() =>
      field.current?.focus({ preventScroll: true }),
    );
    return () => cancelAnimationFrame(frame);
  }, [active, focusSearch]);

  useEffect(() => {
    const list = results.current;
    if (!active || !hasMatches || !list) return;
    const bookmark = initialBookmark.current;
    if (!bookmark) return;
    initialBookmark.current = null;
    list.scrollTop = bookmark.scroll;
    const target = [...list.querySelectorAll<HTMLAnchorElement>("a")].find(
      (link) =>
        link.dataset.progressionSubject === bookmark.subject &&
        link.hasAttribute("data-class-rules") === Boolean(bookmark.rules),
    );
    if (target) {
      target.scrollIntoView({ block: "nearest" });
      target.focus({ preventScroll: true });
    }
  }, [active, hasMatches]);

  useEffect(() => {
    if (nextFocus.current == null || query.isFetchingNextPage) return;
    const row = results.current?.querySelectorAll("li")[nextFocus.current];
    nextFocus.current = null;
    row?.querySelector<HTMLElement>("[data-finder-result]")?.focus();
  }, [matches.length, query.isFetchingNextPage]);

  function update(next: FinderDraft) {
    setBookmark({ scroll: 0 });
    if (results.current) results.current.scrollTop = 0;
    onDraft(next);
  }

  function rememberResult(node: ProgressionGraphNodeView, rules = false) {
    setBookmark({
      scroll: results.current?.scrollTop ?? 0,
      subject: JSON.stringify(node.subject),
      rules,
    });
  }

  function subjectLink(
    node: ProgressionGraphNodeView,
    label = node.label,
    finderResult = false,
  ) {
    return (
      <ProgressionSubjectLink
        subject={node.subject}
        finderResult={finderResult}
        label={node.label}
        accessibleLabel={label !== node.label ? node.label : undefined}
        onActivate={() => rememberResult(node)}
      >
        {label}
      </ProgressionSubjectLink>
    );
  }

  return (
    <div className="progression-finder">
      <div className="progression-finder__controls">
        <Input
          ref={field}
          value={draft.text}
          aria-label="Find a progression subject"
          allowClear
          maxLength={180}
          autoComplete="off"
          autoCorrect="off"
          spellCheck={false}
          placeholder="Find a progression subject"
          prefix={<Search size={16} aria-hidden="true" />}
          onChange={(event) => update({ ...draft, text: event.target.value })}
          onKeyDown={(event) => {
            if (event.key !== "ArrowDown" || retaining) return;
            const target =
              results.current?.querySelector<HTMLElement>("[data-finder-result]");
            if (!target) return;
            event.preventDefault();
            target.focus();
          }}
        />
        <div
          className="progression-finder__categories"
          role="group"
          aria-label="Browse progression subjects"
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
      </div>
      {input && (
        <div
          className="progression-finder__results"
          ref={results}
          onScroll={(event) => {
            setBookmark({ ...getBookmark(), scroll: event.currentTarget.scrollTop });
          }}
        >
          {retaining && (
            <p className="progression-finder__status" role="status">
              Showing results for {previousLabel}. Updating for {text || label}…
            </p>
          )}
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
                      : void query.refetch()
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
            <div className="progression-directory">
              {groups.map((group) => (
                <DirectoryGroup
                  key={`${shown.category}:${group.key}`}
                  category={shown.category}
                  initial={group}
                  generation={generation!}
                  subjectLink={(node) => subjectLink(node, node.label, true)}
                  onReadRules={(node) => rememberResult(node, true)}
                />
              ))}
            </div>
          )}
          {matches.length > 0 && (
            <ul
              className={
                grid
                  ? "progression-finder__matches progression-finder__matches--skills"
                  : "progression-finder__matches"
              }
              aria-label="Progression subjects"
            >
              {matches.map((match) =>
                match.kind === "skill" ? (
                  <li
                    key={`skill:${match.label}`}
                    className="progression-finder__match"
                  >
                    <strong tabIndex={-1} data-finder-result>
                      {match.label}
                    </strong>
                    <div className="progression-finder__ranks">
                      {match.ranks.map((node) => (
                        <span key={JSON.stringify(node.subject)}>
                          {subjectLink(node, node.label.split(" ", 1)[0])}
                        </span>
                      ))}
                    </div>
                  </li>
                ) : (
                  <li
                    key={JSON.stringify(match.node.subject)}
                    className="progression-finder__match"
                  >
                    <strong>{subjectLink(match.node, match.node.label, true)}</strong>
                    {(match.description || match.node.level != null) && (
                      <span className="progression-finder__meta">
                        {[
                          match.description,
                          match.node.level != null && `Level ${match.node.level}`,
                        ]
                          .filter(Boolean)
                          .join(" · ")}
                      </span>
                    )}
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
      )}
    </div>
  );
}

function DirectoryGroup({
  category,
  initial,
  generation,
  subjectLink,
  onReadRules,
}: {
  category: ProgressionBrowseCategory;
  initial: ProgressionDirectoryGroupView;
  generation: string;
  subjectLink: (node: ProgressionGraphNodeView) => ReactNode;
  onReadRules: (node: ProgressionGraphNodeView) => void;
}) {
  const list = useRef<HTMLUListElement>(null);
  const query = useInfiniteQuery({
    queryKey: ["progression-directory", generation, category, initial.key],
    meta: referenceQueryMeta,
    enabled: false,
    initialPageParam: 0,
    initialData: { pages: [initial], pageParams: [0] },
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ pageParam, signal }) => {
      const response = await findProgressionSubjects(
        {
          artifact_generation: generation,
          input: { kind: "browse", category, group: initial.key },
          offset: pageParam,
        },
        signal,
      );
      const page = response.directory?.[0];
      if (
        response.artifact_generation !== generation ||
        !page ||
        page.key !== initial.key ||
        (page.next_offset != null && page.next_offset <= pageParam)
      )
        throw invalidProgressionResponse();
      return page;
    },
    getNextPageParam: (page) => page.next_offset ?? undefined,
  });
  const rows = query.data.pages.flatMap((group) => group.entries);
  async function loadMore() {
    const loaded = await query.fetchNextPage();
    if (loaded.isError) return;
    const length = rows.length;
    requestAnimationFrame(() =>
      list.current?.children[length]
        ?.querySelector<HTMLElement>("[data-finder-result]")
        ?.focus(),
    );
  }
  return (
    <section className="progression-directory__group">
      {category !== "classes" && <h3>{initial.label}</h3>}
      <ul
        ref={list}
        className="progression-finder__matches progression-directory__entries"
        aria-label={category === "classes" ? "Progression subjects" : initial.label}
      >
        {rows.map(({ node, explorable, source, detail, journal, heritage_count }) => {
          const journalDestination =
            journal &&
            recordDestination({
              recordKey: journal.record_key,
              selection: journal,
            });
          const metadata = [
            detail,
            node.level != null && `Level ${node.level}`,
            source,
            heritage_count > 0 &&
              `${heritage_count} ${heritage_count === 1 ? "heritage" : "heritages"}`,
          ]
            .filter(Boolean)
            .join(" · ");
          return (
            <li
              key={JSON.stringify(node.subject)}
              className="progression-directory__entry"
            >
              <div className="progression-directory__name">
                {explorable
                  ? subjectLink(node)
                  : node.navigation && (
                      <AtlasLink
                        {...recordDestination({
                          recordKey: node.navigation.record_key,
                          selection: node.navigation,
                        })}
                        data-finder-result
                        data-progression-subject={JSON.stringify(node.subject)}
                        aria-label={`Read ${node.label}`}
                      >
                        {node.label}
                      </AtlasLink>
                    )}
                {category === "classes" && journalDestination && (
                  <Tooltip title="Class rules" trigger={["hover", "focus"]}>
                    <AtlasButtonLink
                      {...journalDestination}
                      className="inline-icon-action"
                      type="text"
                      icon={<BookOpen size={14} aria-hidden="true" />}
                      aria-label={`Read ${node.label} class rules`}
                      data-class-rules
                      data-progression-subject={JSON.stringify(node.subject)}
                      onClick={(event) => {
                        if (isPrimaryActivation(event)) onReadRules(node);
                      }}
                    />
                  </Tooltip>
                )}
              </div>
              {metadata && <span className="progression-finder__meta">{metadata}</span>}
              {category !== "classes" && journalDestination && (
                <AtlasLink
                  {...journalDestination}
                  className="progression-directory__source"
                  aria-label={`Read the journal for ${node.label}`}
                >
                  Journal
                </AtlasLink>
              )}
            </li>
          );
        })}
      </ul>
      {query.error && (
        <ErrorNotice title="More subjects could not load" error={query.error} />
      )}
      {query.hasNextPage && (
        <Button loading={query.isFetchingNextPage} onClick={() => void loadMore()}>
          More {initial.label.toLocaleLowerCase()}
        </Button>
      )}
    </section>
  );
}
