import { Button, Dropdown, Input, Popover } from "antd";
import { ChevronDown, ChevronRight, Ellipsis, Plus } from "lucide-react";
import {
  createContext,
  useContext,
  useEffect,
  useEffectEvent,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { graphItemId, type GraphDirection } from "./progressionGraphModel";
import { optionSummary } from "./ProgressionRelationship";
import { LoadingStatus } from "../ui/LoadingStatus";
import { literalInputProps } from "../ui/forms/literalInputProps";
import type { useProgressionGraph } from "./progressionGraphSession";
import type { useGraphCanvasCommands } from "./useGraphCanvasCommands";
import {
  levelSections,
  type InspectorSection,
  inspectorRowPresentation,
  type InspectedChoice,
} from "./progressionGraphInspection";
import { addedInputs } from "./progressionGraphProposal";
import type { DrawnGroup } from "./progressionGraphDisplay";

type Edits = {
  graph: ReturnType<typeof useProgressionGraph>;
  operate: ReturnType<typeof useGraphCanvasCommands>["operate"];
  inspect: (id: string) => void;
};
export const GraphEdits = createContext<Edits | null>(null);
function useEdits() {
  return useContext(GraphEdits)!;
}
function host(trigger: HTMLElement) {
  return trigger.closest<HTMLElement>(".progression-graph__body") ?? document.body;
}

export function CardMenu({ id, children }: { id: string; children?: ReactNode }) {
  const { graph, operate } = useEdits();
  const { frame } = graph;
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLDivElement>(null);
  const item = frame?.canvas.items.get(id);
  if (!frame || !item || item.kind !== "record") return children;
  const home = frame.homes?.get(id);
  const together = home && !frame.layout.nodes.some((n) => n.id === id);
  const allowRemove =
    id !== (frame.graph.support ?? frame.origin ?? frame.graph.anchor);
  const entries = [
    ...(home
      ? [
          {
            key: together ? "separate" : "return",
            label: together ? "Show separately" : "Return to group",
          },
        ]
      : []),
    ...(allowRemove ? [{ key: "remove", label: "Remove from graph" }] : []),
  ];
  if (!entries.length) return children;
  const run = (key: string, element: HTMLElement) => {
    if (key === "remove" || key === "return" || key === "separate") {
      setOpen(false);
      operate(id, key, element);
    }
  };
  return (
    <Dropdown
      open={open}
      onOpenChange={setOpen}
      trigger={children ? ["contextMenu"] : ["click"]}
      getPopupContainer={host}
      menu={{
        items: entries,
        onClick: ({ key }) => run(key, trigger.current!.querySelector("button")!),
      }}
    >
      <div
        ref={trigger}
        className={
          children ? "progression-graph__card-menu" : "progression-graph__more"
        }
        onKeyDownCapture={(event) => {
          const target = event.target;
          if (
            !children ||
            !(target instanceof HTMLButtonElement) ||
            target.dataset.graphNode !== id ||
            event.nativeEvent.isComposing ||
            event.repeat ||
            event.ctrlKey ||
            event.altKey ||
            event.metaKey
          )
            return;
          if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) {
            event.preventDefault();
            setOpen(true);
          }
          if (
            !open &&
            allowRemove &&
            !event.shiftKey &&
            ["Delete", "Backspace"].includes(event.key)
          ) {
            event.preventDefault();
            event.stopPropagation();
            run("remove", target);
          }
        }}
      >
        {children ?? (
          <Button
            type="text"
            size="small"
            aria-label={"Actions for " + item.label}
            icon={<Ellipsis size={16} />}
          />
        )}
      </div>
    </Dropdown>
  );
}

export function SeparateBranches({
  group,
  close,
}: {
  group: DrawnGroup;
  close: () => void;
}) {
  const { graph, inspect } = useEdits();
  const frame = graph.frame;
  if (!frame?.homes) return null;
  const grouped = new Set(group.members.map((m) => m.relation.target));
  const bucket = frame.homes.get(group.members[0].relation.target)?.bucket;
  const branches = [...frame.homes].filter(
    ([id, home]) => home.bucket === bucket && !grouped.has(id),
  );
  if (!branches.length) return null;
  return (
    <div className="progression-graph__separate">
      <strong>Separate branches</strong>
      {branches.map(([id]) => (
        <Button
          key={id}
          type="link"
          size="small"
          onClick={() => {
            close();
            inspect(id);
          }}
        >
          {frame.canvas.items.get(id)?.label}
        </Button>
      ))}
    </div>
  );
}

export function AdditionalInputs({
  row,
  direction,
}: {
  row: InspectedChoice;
  direction: GraphDirection;
}) {
  const context = useContext(GraphEdits);
  const frame = context?.graph.frame;
  if (!context || !frame) return null;
  const subtitle = addedInputs(frame, context.graph.selected, row, direction);
  return subtitle ? (
    <div className="progression-graph__meta progression-graph__also">{subtitle}</div>
  ) : null;
}

type QuickEntry = {
  key: string;
  sources: string[];
  owner: string;
  row: InspectedChoice;
  direction: GraphDirection;
  section: string;
  sectionKey: string;
  title: string;
  details: string;
};

function quickSections(section: InspectorSection) {
  const title =
    section.kind === "prerequisites"
      ? "Requires"
      : section.kind === "providers"
        ? "Offered by"
        : section.kind === "direct_options"
          ? "Offers"
          : section.title;
  const levels = levelSections(section);
  return levels.length
    ? levels.map((level) => ({ ...level, title: title + " · " + level.title }))
    : [{ ...section, title }];
}

export function QuickAdd({
  id,
  label,
  group,
}: {
  id: string;
  label: string;
  group?: DrawnGroup;
}) {
  const { graph } = useEdits();
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const version = graph.frame?.version;
  const states = graph.branches.get(id);
  if (
    !group &&
    !open &&
    states?.size &&
    [...states.values()].every((s) => s.status === "exhausted")
  )
    return null;
  return (
    <Popover
      trigger="click"
      placement="bottom"
      open={open}
      onOpenChange={setOpen}
      // Release the old frame's request on close, even when this menu
      // reopens before the exit animation has finished.
      fresh
      destroyOnHidden
      arrow={false}
      getPopupContainer={host}
      content={
        <>
          {open && (
            <QuickChoices
              key={id}
              id={id}
              label={label}
              group={group}
              version={version}
              close={() => {
                setOpen(false);
                button.current?.focus({ preventScroll: true });
              }}
            />
          )}
        </>
      }
    >
      <button
        className="progression-graph__quick"
        type="button"
        ref={button}
        aria-expanded={open}
        aria-haspopup="dialog"
        aria-label={"Add connections for " + label}
      >
        <Plus aria-hidden size={16} />
      </button>
    </Popover>
  );
}

function QuickChoices({
  id,
  label,
  group,
  close,
  version,
}: {
  id: string;
  label: string;
  group?: DrawnGroup;
  close: () => void;
  version?: symbol;
}) {
  const { graph, operate, inspect } = useEdits();
  const previous = graph.bookmark?.quick;
  const saved = previous?.id === id ? previous : undefined;
  const [count, setCount] = useState(saved?.count ?? 6);
  const [pages, setPages] = useState(saved?.pages ?? 0);
  const [filter, setFilter] = useState(saved?.filter ?? "");
  const [expanded, setExpanded] = useState(() => new Set(saved?.expanded));
  const list = useRef<HTMLDivElement>(null);
  const scroll = useRef(saved?.top ?? 0);
  const remember = useEffectEvent(() => {
    graph.rememberBookmark({
      quick: { id, count, pages, filter, top: scroll.current, expanded: [...expanded] },
    });
  });
  useLayoutEffect(() => () => remember(), []);
  useLayoutEffect(() => {
    const menu = list.current;
    if (menu && scroll.current && menu.scrollHeight > menu.clientHeight)
      menu.scrollTop = scroll.current;
  }, [graph.quick]);
  const input = useRef<HTMLInputElement>(null);
  const { frame, setDemand } = graph;
  const initial = useRef(version);
  const dismiss = useEffectEvent(close);
  useLayoutEffect(() => {
    if (initial.current !== version) {
      dismiss();
      return;
    }
    setDemand({
      ids: group ? group.members.slice(0, count).map((m) => m.relation.target) : [id],
      pages,
    });
    return () => setDemand(undefined);
  }, [id, group, count, pages, setDemand, version]);
  useEffect(() => {
    input.current?.focus({ preventScroll: true });
  }, []);
  if (!frame) return null;
  const entries = new Map<string, QuickEntry>();
  const retry: string[] = [],
    ambiguous: string[] = [];
  let loading = graph.quick.size === 0,
    more = false;
  for (const [owner, source] of graph.quick) {
    const subject = frame.canvas.items.get(owner);
    if (!subject) continue;
    if (source.ambiguous) {
      ambiguous.push(owner);
      continue;
    }
    if (source.error) retry.push(owner);
    loading ||= source.pending && !source.more && !source.error;
    more ||= source.more;
    for (const [direction, sections] of source.sections)
      for (const { key: sectionKey, title: section, rows } of sections.flatMap(
        quickSections,
      ))
        for (const row of rows) {
          if (!("choice" in row)) continue;
          const c = row.choice;
          const {
            label: title,
            facts,
            level,
            optionCount,
          } = inspectorRowPresentation(row, subject, direction);
          const key = JSON.stringify([
            direction,
            sectionKey,
            c.kind === "dependent" &&
            !c.reference &&
            !c.qualified &&
            !c.variants &&
            !row.occurrences
              ? [graphItemId(c.item), c.clause, c.group]
              : (row.occurrences ?? c.variants ?? [c]).map((v) => v.id),
            c.distinction,
          ]);
          const prior = entries.get(key);
          if (prior) {
            if (!prior.sources.includes(subject.label))
              prior.sources.push(subject.label);
            continue;
          }
          const details = [
            level != null ? "Level " + level : undefined,
            optionSummary(optionCount),
            ...facts,
            c.distinction,
          ]
            .filter(Boolean)
            .join(" · ");
          entries.set(key, {
            key,
            sectionKey,
            sources: [subject.label],
            owner,
            row,
            direction,
            section,
            title,
            details,
          });
        }
  }
  const groups = new Map<string, { heading: string; rows: QuickEntry[] }>();
  const query = filter.trim().toLocaleLowerCase();
  for (const entry of entries.values()) {
    const { direction, sectionKey, section, title, details, sources } = entry;
    if (
      query &&
      ![title, section, details, ...sources]
        .join(" ")
        .toLocaleLowerCase()
        .includes(query)
    )
      continue;
    const key = JSON.stringify([direction, sectionKey, group && sources]);
    const heading = group ? sources.join(" / ") + " · " + section : section;
    const category = groups.get(key) ?? { heading, rows: [] };
    category.rows.push(entry);
    groups.set(key, category);
  }
  const collapsible = !group && !query && groups.size > 1 && entries.size > 12;
  const renderRow = ({ key, owner, row, direction, title, details }: QuickEntry) => {
    const c = row.choice;
    const source = graph.quick.get(owner)!;
    const also = addedInputs(frame, owner, row, direction);
    const pending = graph.quickOperation(owner, c)?.status === "pending";
    return (
      <button
        type="button"
        className="progression-graph__next"
        key={key}
        disabled={pending}
        onClick={(event) =>
          operate(owner, direction, event.currentTarget, c, {
            key: c.id,
            choices: row.occurrences ?? [c],
            owner: source.owner,
            version: frame.version,
          })
        }
      >
        <span>
          <strong>{title}</strong>
          {details && <small>{details}</small>}
          {also && <small>{also}</small>}
        </span>
        <Plus size={15} aria-hidden />
      </button>
    );
  };
  const remaining = group && group.members.length > count;
  return (
    <div
      className="progression-graph__quick-panel"
      role="dialog"
      aria-label={"Add connections for " + label}
      onKeyDownCapture={(event) => {
        if (event.key === "Escape") {
          event.stopPropagation();
          event.preventDefault();
          close();
        }
      }}
    >
      <strong>{label}</strong>
      <Input
        {...literalInputProps}
        size="small"
        aria-label="Filter connections"
        placeholder="Filter connections"
        value={filter}
        ref={(el) => {
          input.current = el?.input ?? null;
        }}
        allowClear
        onChange={(event) => {
          scroll.current = 0;
          list.current?.scrollTo(0, 0);
          setFilter(event.target.value);
        }}
      />
      <div
        className="progression-graph__next-list"
        ref={list}
        onScroll={(event) => {
          scroll.current = event.currentTarget.scrollTop;
        }}
      >
        {[...groups].map(([key, { heading, rows }]) => {
          const show = !collapsible || expanded.has(key);
          return (
            <section key={key}>
              {collapsible ? (
                <Button
                  type="text"
                  block
                  className="progression-graph__quick-section"
                  aria-expanded={show}
                  onClick={() => {
                    const next = new Set(expanded);
                    if (show) next.delete(key);
                    else next.add(key);
                    setExpanded(next);
                  }}
                >
                  {show ? (
                    <ChevronDown size={14} aria-hidden />
                  ) : (
                    <ChevronRight size={14} aria-hidden />
                  )}
                  <span>{heading}</span>
                  <span className="progression-graph__quick-count">{rows.length}</span>
                </Button>
              ) : (
                <h5>{heading}</h5>
              )}
              {show && rows.map(renderRow)}
            </section>
          );
        })}
        {ambiguous.map((owner) => (
          <Button
            type="link"
            key={owner}
            onClick={() => {
              close();
              inspect(owner);
            }}
          >
            Choose path for {frame.canvas.items.get(owner)?.label}
          </Button>
        ))}
        {retry.map((owner) => (
          <Button type="link" key={owner} onClick={() => graph.retryQuick(owner)}>
            Retry {frame.canvas.items.get(owner)?.label}
          </Button>
        ))}
        {loading ? (
          <LoadingStatus label="Checking connections…" />
        ) : (
          !groups.size &&
          !retry.length &&
          !ambiguous.length && (
            <div role="status">
              {filter || remaining || more
                ? "No matches in loaded connections"
                : "All connections shown"}
            </div>
          )
        )}
        {more && (
          <Button type="link" onClick={() => setPages((p) => p + 1)}>
            Load more connections
          </Button>
        )}
        {remaining && (
          <Button type="link" onClick={() => setCount((n) => n + 6)}>
            Check more members ({count} of {group.members.length})
          </Button>
        )}
      </div>
    </div>
  );
}
