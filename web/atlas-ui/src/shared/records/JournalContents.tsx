import { useRouter } from "@tanstack/react-router";
import { literalInputProps } from "../ui/forms/literalInputProps";
import { Button, Input, Popover, Typography, type GetRef } from "antd";
import { useEffect, useRef, useState } from "react";
import { recordDestination } from "../../app/destinations";
import { destinationHref, isPrimaryActivation } from "../../app/navigation";
import type {
  JournalPresentationView,
  RecordNavigationView,
} from "../../generated/atlas";
import { ListTree } from "lucide-react";
import type { RecordReferenceHandler } from "./PreparedContent";
import "../../styles/ui/journal-reading.css";

export type JournalContentsEntry = NonNullable<
  JournalPresentationView["pages"]["value"]
>[number];
type PageFilter = { value: string; onChange: (value: string) => void };

type ContentsNode = {
  entry: JournalContentsEntry;
  children: ContentsNode[];
  visible: boolean;
};

function contentsTree(entries: JournalContentsEntry[], needle: string) {
  const roots: ContentsNode[] = [];
  const nodes: ContentsNode[] = [];
  for (const entry of entries) {
    const parent = entry.parent_index == null ? undefined : nodes[entry.parent_index];
    // A section title match includes its descendants.
    const visible =
      !!parent?.visible || entry.link.title.toLocaleLowerCase().includes(needle);
    const node: ContentsNode = { entry, children: [], visible };
    nodes.push(node);
    (parent?.children ?? roots).push(node);
  }
  // A matching child keeps its ancestors as context without revealing its siblings.
  for (let i = nodes.length - 1; i >= 0; i--) {
    const node = nodes[i];
    if (node.visible && node.entry.parent_index != null)
      nodes[node.entry.parent_index].visible = true;
  }
  const pages = nodes.filter((node) => !node.entry.is_heading_only);
  return {
    roots,
    total: pages.length,
    visible: pages.filter((node) => node.visible).length,
  };
}

function ContentsList({
  nodes,
  depth = 0,
  selected,
  onReference,
}: {
  nodes: ContentsNode[];
  depth?: number;
  selected?: string;
  onReference: RecordReferenceHandler;
}) {
  const atlasRouter = useRouter();
  const Heading = depth === 0 ? "h4" : depth === 1 ? "h5" : "h6";
  return (
    <ul className="journal-contents__pages">
      {nodes
        .filter((node) => node.visible)
        .map(({ entry, children }) => {
          const { title, navigation } = entry.link;
          const identity = JSON.stringify(navigation.embedded_path);
          const current = identity === selected;
          const label = entry.is_heading_only ? (
            title
          ) : (
            <Typography.Link
              aria-current={current ? "page" : undefined}
              href={destinationHref(
                recordDestination({
                  recordKey: navigation.record_key,
                  selection: navigation,
                }),
                atlasRouter,
              )}
              onClick={(event) => {
                if (!isPrimaryActivation(event)) return;
                event.preventDefault();
                if (!current)
                  onReference(navigation.record_key, event.currentTarget, navigation);
              }}
            >
              {title}
            </Typography.Link>
          );
          return (
            <li
              key={identity}
              className={children.length ? "journal-contents__group" : undefined}
            >
              {children.length ? (
                <>
                  <Heading>{label}</Heading>
                  <ContentsList
                    nodes={children}
                    depth={depth + 1}
                    selected={selected}
                    onReference={onReference}
                  />
                </>
              ) : (
                label
              )}
            </li>
          );
        })}
    </ul>
  );
}

export function JournalContents({
  pages,
  onReference,
  filter,
  selection,
  focusFilter = false,
}: {
  pages: JournalPresentationView["pages"];
  onReference: RecordReferenceHandler;
  filter?: PageFilter;
  selection?: RecordNavigationView;
  focusFilter?: boolean;
}) {
  const [localQuery, setLocalQuery] = useState("");
  const container = useRef<HTMLElement>(null);
  useEffect(() => {
    if (!focusFilter) return;
    const frame = requestAnimationFrame(() =>
      container.current
        ?.querySelector<HTMLElement>("input, a[href]")
        ?.focus({ preventScroll: true }),
    );
    return () => cancelAnimationFrame(frame);
  }, [focusFilter]);
  const query = filter?.value ?? localQuery;
  const setQuery = filter?.onChange ?? setLocalQuery;
  if (!pages.value?.length) return null;
  const needle = query.trim().toLocaleLowerCase();
  const tree = contentsTree(pages.value, needle);
  return (
    <section ref={container} className="journal-contents" aria-label="Journal contents">
      <h3>Contents</h3>
      {(pages.value.length > 20 || query) && (
        <Input
          {...literalInputProps}
          aria-label="Find a page"
          placeholder="Find a page…"
          value={query}
          allowClear
          onChange={(event) => setQuery(event.target.value)}
        />
      )}
      {needle && (
        <p className="muted" role="status">
          {tree.visible} of {tree.total} pages
        </p>
      )}
      {tree.visible ? (
        <ContentsList
          nodes={tree.roots}
          onReference={onReference}
          selected={selection && JSON.stringify(selection.embedded_path)}
        />
      ) : (
        <p>No matching pages.</p>
      )}
    </section>
  );
}

export function JournalContentsControl({
  pages,
  selection,
  onReference,
}: {
  pages: JournalPresentationView["pages"];
  selection: RecordNavigationView;
  onReference: RecordReferenceHandler;
}) {
  const [open, setOpen] = useState(false);
  const [filter, setFilter] = useState("");
  const button = useRef<GetRef<typeof Button>>(null);
  useEffect(() => {
    if (!open) return;
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      event.stopPropagation();
      setOpen(false);
      button.current?.focus({ preventScroll: true });
    };
    document.addEventListener("keydown", closeOnEscape, true);
    return () => document.removeEventListener("keydown", closeOnEscape, true);
  }, [open]);
  if (!pages.value?.length) return null;
  return (
    <div className="journal-contents-control">
      <Popover
        trigger="click"
        placement="bottomLeft"
        open={open}
        onOpenChange={setOpen}
        destroyOnHidden
        content={
          <div className="journal-contents-popover">
            <JournalContents
              pages={pages}
              selection={selection}
              filter={{ value: filter, onChange: setFilter }}
              focusFilter
              onReference={onReference}
            />
          </div>
        }
      >
        <Button
          ref={button}
          aria-expanded={open}
          icon={<ListTree size={16} aria-hidden="true" />}
        >
          Contents
        </Button>
      </Popover>
    </div>
  );
}
