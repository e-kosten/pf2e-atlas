import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { Button, Select } from "antd";
import { X } from "lucide-react";
import { useContext, useId, useRef, useState } from "react";
import { progressionDestination } from "../../app/destinations";
import type { ProgressionTarget } from "../../app/progressionLocation";
import type {
  ProgressionInputView,
  ProgressionPathContextView,
} from "../../generated/atlas";
import { isArtifactGenerationChanged } from "../queries/referenceQueries";
import { useCompleteList } from "./progressionListReads";
import { useDelayedLoading } from "../ui/LoadingStatus";
import { searchableSelectProps } from "../ui/pickers/searchableSelectProps";
import { ProgressionError } from "./ProgressionError";
import { ListLink, ListLinks, Qualifications } from "./ProgressionListLinks";
import {
  ProgressionHeadingLinks,
  ProgressionSections,
  ProgressionReadStatus,
  type ListPart,
} from "./ProgressionListLayout";
import { ProgressionActivation } from "./ProgressionSubjectLink";
import { optionSummary } from "./ProgressionRelationship";
import { section } from "./progressionSections";
import {
  inputOptionsQuery,
  membershipPagesQuery,
  progressionContextQuery,
  sameTarget,
  type PathEdit,
} from "./progressionContextQueries";

type Props = { target: ProgressionTarget; generation: string };

function PagedMemberships({
  first,
  generation,
}: {
  first: ProgressionPathContextView;
  generation: string;
}) {
  const activation = useContext(ProgressionActivation);
  const read = membershipPagesQuery(first, generation);
  const query = useInfiniteQuery(read);
  useCompleteList(read.queryKey, query);
  const links = isArtifactGenerationChanged(query.error)
    ? []
    : query.data.pages.flatMap((page) => page.memberships ?? []);
  return (
    <div
      data-progression-pages={JSON.stringify(read.queryKey)}
      className="record-progression__contribution"
    >
      <ListLinks
        links={links}
        section="memberships"
        partial={query.hasNextPage || query.isFetching || !!query.error}
      />
      <ProgressionReadStatus
        error={query.error}
        retry={() => void query.fetchNextPage()}
        onReload={activation?.reload}
        pending={query.hasNextPage}
      />
    </div>
  );
}

export function ProgressionPathSections({
  parts,
  context,
  visibleNotes,
  generation,
  optionsFirst,
}: {
  parts: readonly ListPart[];
  visibleNotes?: readonly string[];
  generation: string;
  optionsFirst?: boolean;
  context?: ProgressionPathContextView;
}) {
  const sections = [...parts];
  if (context?.memberships?.length)
    sections.push({
      ...section("memberships"),
      body:
        context.next_membership_offset != null ? (
          <PagedMemberships first={context} generation={generation} />
        ) : (
          <ListLinks links={context.memberships} section="memberships" />
        ),
    });
  const headings = new Map<
    string,
    {
      title: string;
      link: React.ReactNode;
      heading: React.ReactNode;
      notes: React.ReactNode;
    }[]
  >();
  const notesBySection = new Map<string, Set<string>>();
  const pools = context?.pools?.filter((link) => {
    if (
      sameTarget(
        { ...link.subject, visit_scope: link.visit_scope },
        { ...context.target, visit_scope: context.visit_scope },
      )
    )
      return false;
    const key = link.section === "heritages" ? "heritage_choice" : link.section;
    const part = key && parts.find((part) => part.key === key);
    if (!key || !part) return true;
    const values = headings.get(key) ?? [];
    // Several collections can explain the same condition as the enclosing
    // selector. Retain every distinct condition once next to that offer.
    const seen =
      notesBySection.get(key) ??
      new Set([...(visibleNotes ?? []), ...(part.notes ?? [])]);
    const notes = link.qualifications?.filter((note) => !seen.has(note));
    notes?.forEach((note) => seen.add(note));
    notesBySection.set(key, seen);
    values.push({
      title: part.title,
      link: <ListLink key={link.witness} link={link} />,
      heading: (
        <ListLink key={link.witness} link={link}>
          {part.title}
        </ListLink>
      ),
      notes: <Qualifications key={link.witness} notes={notes} />,
    });
    headings.set(key, values);
    return false;
  });
  if (pools?.length)
    sections.push({
      ...section("pools"),
      body: <ListLinks links={pools} section="pools" />,
    });
  return (
    <ProgressionHeadingLinks value={headings}>
      <ProgressionSections
        parts={sections}
        optionsFirst={optionsFirst || !!context?.controls?.length}
      />
    </ProgressionHeadingLinks>
  );
}

function PathSearchInput(props: React.ComponentPropsWithRef<"input">) {
  const Input = searchableSelectProps.components.input;
  return <Input {...props} autoCapitalize="none" spellCheck={false} />;
}
const inputComponents = { input: PathSearchInput };

function PathInput({
  input,
  generation,
  target,
  disabled,
  edit,
}: Props & {
  input: ProgressionInputView;
  disabled: boolean;
  edit: (change: PathEdit, trigger: HTMLElement) => void;
}) {
  const [search, setSearch] = useState("");
  const [open, setOpen] = useState(false);
  const control = useRef<HTMLDivElement>(null);
  const id = useId();
  const activation = useContext(ProgressionActivation);
  const pages = useInfiniteQuery({
    ...inputOptionsQuery(target, generation, input, search),
    enabled: open,
  });
  const loading = useDelayedLoading(pages.isFetching);
  const selected = input.selected.map((option) => option.key);
  const limit = input.multiple ? input.max_selections : undefined;
  const options =
    pages.data?.pages.flatMap((page) => page.options) ??
    (search.trim() ? [] : input.options);
  const more = () => {
    if (pages.hasNextPage && !pages.isFetching) void pages.fetchNextPage();
  };
  const failure = pages.error && (
    <div role="presentation" onMouseDown={(event) => event.preventDefault()}>
      <ProgressionError
        title="Unable to load options"
        error={pages.error}
        onReload={activation?.reload}
        retry={() => {
          control.current?.querySelector("input")?.focus({ preventScroll: true });
          setOpen(true);
          void (pages.isFetchNextPageError ? pages.fetchNextPage() : pages.refetch());
        }}
      />
    </div>
  );
  function change(values: string | string[] | null | undefined) {
    const trigger = control.current;
    if (!trigger || disabled) return;
    const next = Array.isArray(values) ? values : values ? [values] : [];
    if (limit != null && next.length > limit) return;
    const added = next.find((key) => !selected.includes(key));
    const removed = selected.find((key) => !next.includes(key));
    if (!next.length && selected.length)
      edit({ input: input.key, operation: "clear" }, trigger);
    else if (added)
      edit(
        { input: input.key, operation: input.multiple ? "add" : "set", value: added },
        trigger,
      );
    else if (removed)
      edit({ input: input.key, operation: "remove", value: removed }, trigger);
    setSearch("");
    setOpen(false);
  }
  return (
    <div
      className="progression-path__field"
      ref={control}
      data-progression-input={input.key}
    >
      <div className="progression-path__caption">
        <label htmlFor={id}>{input.label}</label>
        {!!selected.length && (
          <Button
            type="link"
            size="small"
            disabled={disabled}
            aria-label={"Clear " + input.label}
            onClick={() => change(undefined)}
          >
            Clear
          </Button>
        )}
      </div>
      <Select<string | string[] | null>
        {...searchableSelectProps}
        components={inputComponents}
        id={id}
        aria-label={input.label}
        aria-describedby={input.origin ? id + "-origin" : undefined}
        placeholder={input.placeholder}
        mode={input.multiple ? "multiple" : undefined}
        maxCount={limit}
        value={input.multiple ? selected : (selected[0] ?? null)}
        labelRender={({ value, label }) =>
          input.selected.find((option) => option.key === value)?.title ?? label
        }
        options={options.map((option) => ({ value: option.key, label: option.title }))}
        tagRender={({ value }) => {
          const tag = input.selected.find((option) => option.key === value);
          if (!tag) return <></>;
          return (
            <span className="progression-path__selection">
              {tag.title}
              <Button
                size="small"
                type="text"
                disabled={disabled}
                aria-label={"Remove " + tag.title}
                onKeyDown={(event) => {
                  // Select handles Enter, Space and Backspace on its container.
                  // Keep native tag button activation and allow Escape to close.
                  if (event.key !== "Escape") event.stopPropagation();
                }}
                onMouseDown={(event) => {
                  event.preventDefault();
                  event.stopPropagation();
                }}
                onClick={(event) => {
                  event.stopPropagation();
                  if (control.current)
                    edit(
                      { input: input.key, operation: "remove", value: tag.key },
                      control.current,
                    );
                }}
                icon={<X size={14} aria-hidden />}
              />
            </span>
          );
        }}
        open={open && !disabled}
        disabled={disabled}
        virtual={false}
        loading={loading}
        notFoundContent={
          failure ??
          (pages.isFetching
            ? loading
              ? "Loading options…"
              : null
            : "No matching options")
        }
        showSearch={{
          filterOption: false,
          searchValue: search,
          // Select emits an empty search after closing. Keep a failed query
          // available for the inline Retry when focus leaves the popup.
          onSearch: (value) => {
            if (open || value) setSearch(value);
          },
        }}
        onOpenChange={(visible) => {
          setOpen(visible);
          if (!visible && !pages.error) setSearch("");
        }}
        onChange={change}
        onPopupScroll={(event) => {
          const menu = event.currentTarget;
          if (menu.scrollHeight - menu.scrollTop - menu.clientHeight < 80) more();
        }}
        popupRender={(menu) => (
          <>
            {menu}
            {!!options.length && failure}
            {pages.hasNextPage && !pages.error && (
              <Button
                size="small"
                type="link"
                onMouseDown={(event) => event.preventDefault()}
                onClick={more}
              >
                Show more
              </Button>
            )}
          </>
        )}
      />
      {input.origin && (
        <span className="muted" id={id + "-origin"}>
          {input.origin}
        </span>
      )}
      {!open && failure}
    </div>
  );
}

export function ProgressionControls({
  target,
  generation,
  graph,
}: Props & { graph?: boolean }) {
  const activation = useContext(ProgressionActivation);
  const id = useId();
  const result = useQuery(progressionContextQuery(target, generation));
  const loading = useDelayedLoading(result.isPending);
  if (result.error)
    return (
      <ProgressionError
        title="Unable to load path"
        error={result.error}
        onReload={activation?.reload}
        retry={() => void result.refetch()}
      />
    );
  if (!result.data) return loading ? <div role="status">Loading path…</div> : null;
  const { controls, option_count, exits, empty_reason } = result.data;
  const selected = controls
    ?.flatMap((input) => input.selected.map((option) => option.title))
    .join(" · ");
  // A comparison card still describes the whole offer while the inspector
  // describes one path. Label the narrower count without repeating each tag.
  const label =
    (result.data.label !== selected ? result.data.label : undefined) ??
    (graph && selected ? "Current path" : undefined);
  if (!label && !controls?.length && !exits?.length && !empty_reason) return null;
  const pending = activation?.pending?.sourceId === id ? activation.pending : undefined;
  const count = optionSummary(option_count);
  return (
    <div className="progression-path" role="group" aria-label="Current path">
      {(label || count) && (
        <div className="progression-path__label">
          {label && <strong>{label}</strong>}
          {count && <span>{count}</span>}
        </div>
      )}
      {controls?.map((input) => (
        <PathInput
          key={JSON.stringify([target, input.key])}
          target={target}
          input={input}
          generation={generation}
          disabled={
            !!pending &&
            !pending.failed &&
            !pending.recovery &&
            !!pending.edit?.multiple
          }
          edit={(edit, trigger) =>
            activation?.activate({
              destination: target,
              sourceId: id,
              trigger,
              mode: activation.mode,
              label: input.label,
              edit: { change: edit, multiple: input.multiple },
              link: progressionDestination(target, activation.mode),
            })
          }
        />
      ))}
      {empty_reason && (
        <span className="muted" role="status">
          {empty_reason}
        </span>
      )}
      {pending?.recovery && (
        <div role="status">
          This path is no longer available with those answers.{" "}
          <ListLink link={pending.recovery} />{" "}
          <Button size="small" onClick={activation?.cancel}>
            Cancel
          </Button>
        </div>
      )}
      {pending?.failed && (
        <div role="alert">
          Could not update {pending.label}.{" "}
          <Button size="small" onClick={activation?.retry}>
            {pending.refresh ? "Refresh reference data" : "Retry"}
          </Button>
          <Button size="small" onClick={activation?.cancel}>
            Cancel
          </Button>
        </div>
      )}
      {exits?.length ? (
        <div className="progression-path__exits">
          {exits.map((link) => (
            <ListLink key={link.witness} link={link} />
          ))}
        </div>
      ) : null}
    </div>
  );
}
