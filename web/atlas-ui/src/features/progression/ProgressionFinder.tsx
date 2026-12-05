import { useInfiniteQuery } from "@tanstack/react-query";
import { Button, Input, type InputRef } from "antd";
import { Search } from "lucide-react";
import {
  useEffect,
  useRef,
  useState,
  type MutableRefObject,
  type RefObject,
} from "react";
import { findProgressionSubjects } from "../../api/atlasApi";
import { AtlasLink } from "../../app/AtlasLink";
import { progressionDestination } from "../../app/destinations";
import { isPrimaryActivation } from "../../app/navigation";
import type {
  ProgressionBrowseCategory,
  ProgressionFinderInput,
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
export type FinderBookmark = { scroll: number; subject?: string };

export function ProgressionFinder({
  generation,
  draft,
  bookmarkRef,
  pageScrollRef,
  onDraft,
  onChoose,
  onReload,
  focusSearch,
  active,
}: {
  generation?: string;
  draft: FinderDraft;
  bookmarkRef: MutableRefObject<FinderBookmark>;
  pageScrollRef?: RefObject<HTMLDivElement | null>;
  onDraft: (draft: FinderDraft) => void;
  onChoose: () => void;
  onReload: () => void;
  focusSearch: boolean;
  active: boolean;
}) {
  const field = useRef<InputRef>(null);
  const results = useRef<HTMLDivElement>(null);
  const scrollRef = pageScrollRef ?? results;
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
  const query = useInfiniteQuery({
    queryKey: ["progression-finder", generation, input],
    enabled: active && Boolean(generation && input && !pendingText),
    meta: referenceQueryMeta,
    initialPageParam: 0,
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ pageParam, signal }) => {
      const result = await findProgressionSubjects(
        { artifact_generation: generation!, input: input!, offset: pageParam },
        signal,
      );
      if (
        result.artifact_generation !== generation ||
        (result.next_offset != null && result.next_offset <= pageParam)
      )
        throw invalidProgressionResponse();
      return result;
    },
    getNextPageParam: (page) => page.next_offset ?? undefined,
  });
  const matches = pendingText
    ? []
    : (query.data?.pages.flatMap((page) => page.matches) ?? []);
  const hasMatches = matches.length > 0;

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
    if (scrollRef.current) scrollRef.current.scrollTop = bookmarkRef.current.scroll;
    if (focusSearch && bookmarkRef.current.subject) {
      const target = Array.from(list.querySelectorAll<HTMLAnchorElement>("a")).find(
        (link) => link.dataset.progressionSubject === bookmarkRef.current.subject,
      );
      target?.focus({ preventScroll: true });
    }
  }, [active, bookmarkRef, focusSearch, hasMatches, scrollRef]);

  function update(next: FinderDraft) {
    bookmarkRef.current = { scroll: 0 };
    if (scrollRef.current) scrollRef.current.scrollTop = 0;
    onDraft(next);
  }

  function subjectLink(node: ProgressionGraphNodeView, label = node.label) {
    const subject = JSON.stringify(node.subject);
    return (
      <AtlasLink
        {...progressionDestination(node.subject)}
        aria-label={label !== node.label ? node.label : undefined}
        data-progression-subject={subject}
        onClick={(event) => {
          if (!isPrimaryActivation(event)) return;
          bookmarkRef.current = { scroll: scrollRef.current?.scrollTop ?? 0, subject };
          onChoose();
        }}
      >
        {label}
      </AtlasLink>
    );
  }

  return (
    <div
      className={
        pageScrollRef
          ? "progression-finder"
          : "progression-finder progression-finder--dialog"
      }
    >
      <Input
        ref={field}
        value={draft.text}
        aria-label="Find a progression subject"
        allowClear
        maxLength={180}
        autoComplete="off"
        autoCorrect="off"
        spellCheck={false}
        placeholder="Find a feat, skill rank, spell, or other requirement"
        prefix={<Search size={16} aria-hidden="true" />}
        onChange={(event) => update({ ...draft, text: event.target.value })}
        onPressEnter={() =>
          results.current?.querySelector<HTMLAnchorElement>("a")?.focus()
        }
      />
      {!text && (
        <div
          className="progression-finder__categories"
          role="group"
          aria-label="Browse progression subjects"
        >
          {categories.map(({ id, label }) => (
            <Button
              key={id}
              type={draft.category === id ? "primary" : "default"}
              aria-pressed={draft.category === id}
              onClick={() => update({ text: "", category: id })}
            >
              {label}
            </Button>
          ))}
        </div>
      )}
      {input && (
        <div
          className="progression-finder__results"
          ref={results}
          onScroll={
            pageScrollRef
              ? undefined
              : (event) => {
                  bookmarkRef.current.scroll = event.currentTarget.scrollTop;
                }
          }
        >
          {(pendingText || query.isPending) && (
            <LoadingStatus label="Finding progression subjects…" />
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
          {hasMatches && (
            <ul
              className="progression-finder__matches"
              aria-label="Progression subjects"
            >
              {matches.map((match) =>
                match.kind === "skill" ? (
                  <li
                    key={`skill:${match.label}`}
                    className="progression-finder__match"
                  >
                    <strong>{match.label}</strong>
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
                    <strong>{subjectLink(match.node)}</strong>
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
          {query.hasNextPage && !pendingText && (
            <Button
              loading={query.isFetchingNextPage}
              onClick={() => void query.fetchNextPage()}
            >
              More results
            </Button>
          )}
        </div>
      )}
    </div>
  );
}
