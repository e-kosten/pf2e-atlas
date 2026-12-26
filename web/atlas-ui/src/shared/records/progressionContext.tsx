import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { Button, Select, Space, Typography, type InputRef } from "antd";
import { X } from "lucide-react";
import { searchableSelectProps } from "../ui/pickers/searchableSelectProps";
import { ChoicePicker } from "../ui/pickers/ChoicePicker";
import { useContext, useEffect, useId, useRef, useState } from "react";
import { progressionDestination } from "../../app/destinations";
import type { ProgressionTarget } from "../../app/progressionLocation";
import type {
  ProgressionInputView,
  ProgressionPathContextView,
} from "../../generated/atlas";
import { useDelayedLoading } from "../ui/LoadingStatus";
import { ProgressionError } from "./ProgressionError";
import { ListLink, ListLinks, Qualifications } from "./ProgressionListLinks";
import {
  ProgressionHeadingLinks,
  ProgressionSections,
  type ListPart,
} from "./ProgressionListLayout";
import {
  ProgressionActivation,
  type SubjectActivation,
} from "./ProgressionSubjectLink";
import { optionSummary } from "./ProgressionRelationship";
import { section } from "./progressionSections";
import {
  inputOptionsQuery,
  progressionContextQuery,
  sameTarget,
  type PathEdit,
} from "./progressionContextQueries";

type Props = { target: ProgressionTarget; generation: string };

export function ProgressionPathSections({
  parts,
  context,
  visibleNotes,
  target,
  children,
  generation,
  optionsFirst,
}: {
  parts: readonly ListPart[];
  visibleNotes?: readonly string[];
  target?: ProgressionTarget;
  children?: React.ReactNode;
  generation: string;
  optionsFirst?: boolean;
  context?: ProgressionPathContextView;
}) {
  const sections = [...parts];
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
      ...section(
        "pools",
        pools.every((l) => l.section === "feat_slots") ? "Choices" : undefined,
      ),
      body: <ListLinks links={pools} section="pools" />,
    });
  // A summary introduces the path. Editable fields accompany the options
  // they narrow, after prerequisites and other incoming relationships.
  const controls = target && (
    <ProgressionControls target={target} generation={generation} />
  );
  const editable = !!context?.controls?.length;
  return (
    <ProgressionHeadingLinks value={headings}>
      {!editable && target?.kind !== "choice" && controls}
      {children}
      {!editable && target?.kind === "choice" && controls}
      <ProgressionSections
        parts={sections}
        optionsFirst={optionsFirst}
        beforeOptions={editable && controls}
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
  pendingEdit,
  edit,
}: Props & {
  input: ProgressionInputView;
  disabled: boolean;
  pendingEdit?: SubjectActivation["edit"];
  edit: (change: PathEdit, trigger: HTMLElement, requestedTitle?: string) => void;
}) {
  const [search, setSearch] = useState("");
  const [open, setOpen] = useState(false);
  const control = useRef<HTMLDivElement>(null);
  const searchRef = useRef<InputRef>(null);
  const id = useId();
  const activation = useContext(ProgressionActivation);
  const text = search.trim();
  const [settled, setSettled] = useState("");
  useEffect(() => {
    const timer = setTimeout(() => setSettled(text), 140);
    return () => clearTimeout(timer);
  }, [text]);
  const waiting = !!text && text !== settled;
  const [offset, setOffset] = useState(0);
  const searchable = input.next_offset != null;
  const page = useQuery({
    ...inputOptionsQuery(target, generation, input, text, offset),
    enabled: searchable && open && !waiting,
    placeholderData: keepPreviousData,
  });
  const stale = waiting || page.isPlaceholderData || page.isFetching;
  const loading = useDelayedLoading(open && stale);
  const selected = input.selected.map((o) => o.key);
  const current = page.data ?? (!offset && !text ? input : undefined);
  const options = current?.options ?? [];
  const choices = options.map(({ key, title }) => ({ value: key, label: title }));
  const pending = useDelayedLoading(!!pendingEdit);
  const requestedTitle = pendingEdit?.requestedTitle;
  const titleFor = (key: string) =>
    input.selected.find((o) => o.key === key)?.title ??
    options.find((o) => o.key === key)?.title ??
    key;
  const full =
    input.multiple &&
    input.max_selections != null &&
    selected.length >= input.max_selections;
  function change(value?: string) {
    // A clear always applies to the whole field and can supersede an
    // in-flight add. Incremental changes need the committed selection.
    if ((disabled && value !== undefined) || !control.current) return;
    if (value === undefined) {
      if (selected.length)
        edit({ input: input.key, operation: "clear" }, control.current);
      else activation?.cancel();
      return;
    }
    const exists = selected.includes(value);
    if (!input.multiple && exists) {
      if (pendingEdit) activation?.cancel();
      else if (searchable)
        edit({ input: input.key, operation: "clear" }, control.current);
      return;
    }
    if (!exists && full) return;
    edit(
      {
        input: input.key,
        value,
        operation: input.multiple ? (exists ? "remove" : "add") : "set",
      },
      control.current,
      input.multiple ? undefined : titleFor(value),
    );
  }
  const failure = page.error ? (
    <ProgressionError
      title="Unable to load options"
      error={page.error}
      onReload={activation?.reload}
      retry={() => {
        searchRef.current?.focus();
        void page.refetch();
      }}
    />
  ) : undefined;
  const size = input.next_offset ?? input.options.length;
  const total = current?.total ?? 0;
  const label =
    requestedTitle && !open
      ? requestedTitle + "…"
      : (input.selected[0]?.title ?? input.placeholder);
  return (
    <div
      className="progression-path__field"
      ref={control}
      data-progression-input={input.key}
    >
      <label htmlFor={id}>{input.label}</label>
      {searchable ? (
        <div className="progression-path__select" aria-busy={!!pendingEdit}>
          <ChoicePicker
            id={id}
            label={input.label}
            disabled={disabled}
            choices={choices}
            visibleChoices={failure ? [] : choices}
            paged={{ error: failure, searchRef }}
            selected={selected}
            stateOf={(key) => (selected.includes(key) ? "include" : "neutral")}
            labelForValue={titleFor}
            open={open}
            onOpenChange={setOpen}
            text={search}
            onTextChange={(value) => {
              setOffset(0);
              setSearch(value);
            }}
            filterChoices={false}
            loading={stale}
            loadingLabel={loading ? "Loading options…" : undefined}
            searchPending={stale}
            emptyMessage={failure || stale ? "" : "No matching options"}
            pageKey={JSON.stringify([text, offset])}
            valueEditing={{
              scalar: !input.multiple,
              triggerText: input.multiple ? input.placeholder : label,
              onClear: () => change(),
              triggerLabel: input.label,
              unavailable: (key) =>
                stale || !!page.error || (full && !selected.includes(key)),
            }}
            onChange={(value, state) => {
              if (stale && state === "include") return;
              change(value);
              return "close";
            }}
          >
            <div className="common-choice-footer">
              <div className="common-choice-progress">
                <Typography.Text type="secondary" role="status">
                  {loading
                    ? "Loading options…"
                    : current && total > 0
                      ? `${total} ${total === 1 ? "option" : "options"}` +
                        (total > size
                          ? ` · Page ${Math.floor((current && "offset" in current ? current.offset : 0) / size) + 1} of ${Math.ceil(total / size)}`
                          : "")
                      : null}
                </Typography.Text>
              </div>
              <Space size="small">
                <Button
                  size="small"
                  aria-disabled={stale || !offset}
                  onClick={() => {
                    if (!stale && offset) setOffset(Math.max(0, offset - size));
                  }}
                >
                  Previous
                </Button>
                <Button
                  size="small"
                  aria-disabled={stale || current?.next_offset == null}
                  onClick={() => {
                    if (!stale && current?.next_offset != null)
                      setOffset(current.next_offset);
                  }}
                >
                  Next
                </Button>
              </Space>
            </div>
          </ChoicePicker>
        </div>
      ) : (
        <Select<string | string[]>
          {...searchableSelectProps}
          components={inputComponents}
          allowClear={
            selected.length ? { label: "Clear " + input.label, tabIndex: 0 } : false
          }
          onClear={() => {
            change();
            setOpen(false);
          }}
          showSearch={{ optionFilterProp: "label" }}
          aria-busy={!!pendingEdit}
          aria-describedby={input.origin ? id + "-origin" : undefined}
          labelRender={({ value, label }) =>
            requestedTitle && !open ? (
              <span className="muted">{requestedTitle}…</span>
            ) : (
              (input.selected.find((option) => option.key === value)?.title ?? label)
            )
          }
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

          id={id}
          aria-label={input.label}
          className="progression-path__select"
          disabled={disabled}
          loading={pending}
          open={open}
          onOpenChange={setOpen}
          virtual={false}
          mode={input.multiple ? "multiple" : undefined}
          maxCount={input.max_selections}
          placeholder={requestedTitle && !open ? label : input.placeholder}
          value={input.multiple ? selected : (selected[0] ?? null)}
          options={choices.map((o) => ({
            ...o,
            disabled: full && !selected.includes(o.value),
          }))}
          onSelect={(value) => {
            change(String(value));
            setOpen(false);
          }}
          onDeselect={(value) => change(String(value))}
        />
      )}
      {input.origin && (
        <span id={id + "-origin"} className="muted">
          {input.origin}
        </span>
      )}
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
  // A choice with only a link back to its full set already has a total
  // on Options. Keep that link next to the qualification it removes.
  const count =
    target.kind === "choice" && !controls?.length && !label
      ? undefined
      : optionSummary(option_count);
  return (
    <div
      className="progression-path"
      data-editable={controls?.length ? "" : undefined}
      role="group"
      aria-label="Current path"
    >
      {controls?.map((input) => (
        <PathInput
          key={JSON.stringify([generation, target, input.key])}
          target={target}
          input={input}
          generation={generation}
          disabled={
            !!pending &&
            !pending.failed &&
            !pending.recovery &&
            !!pending.edit?.multiple
          }
          pendingEdit={
            pending?.edit?.change.input === input.key &&
            !pending.failed &&
            !pending.recovery
              ? pending.edit
              : undefined
          }
          edit={(edit, trigger, requestedTitle) =>
            activation?.activate({
              destination: target,
              sourceId: id,
              trigger,
              mode: activation.mode,
              label: input.label,
              edit: { change: edit, multiple: input.multiple, requestedTitle },
              link: progressionDestination(target, activation.mode),
            })
          }
        />
      ))}
      {(label || count) && (
        <div className="progression-path__label">
          {label && <span className="record-progression__meta">{label}</span>}
          {count && <span>{count}</span>}
        </div>
      )}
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
