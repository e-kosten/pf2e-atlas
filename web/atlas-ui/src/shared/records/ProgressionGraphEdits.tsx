import { Button, Checkbox, Dropdown, Input, Popover } from "antd";
import {
  ChevronDown,
  ChevronRight,
  Ellipsis,
  BookOpen,
  ListChecks,
  Split,
  Plus,
  X,
} from "lucide-react";
import {
  useId,
  useMemo,
  useEffectEvent,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
  type MouseEvent,
  type RefObject,
} from "react";
import { GraphPathChooser } from "./GraphPathChooser";
import { ProgressionSubjectLink, SubjectFeedback } from "./ProgressionSubjectLink";
import type { ProgressionTarget } from "../../app/progressionLocation";
import { isPrimaryActivation } from "../../app/navigation";
import { AtlasTooltip } from "../ui/AtlasTooltip";
import { InlineIconButton } from "../ui/actions/InlineAction";
import { SpellBrowse } from "./SpellProgression";
import { spellRankOffer } from "./progressionQuickSpells";
import { previewTicket, QuickRuleView } from "./ProgressionQuickPreview";
import { ReferenceHelpProvider } from "./ReferenceHelp";
import type { RecordReferenceHandler } from "./PreparedContent";
import { ProgressionReadLink } from "./ProgressionRelationship";
import { PaneIconButton } from "../ui/actions/PaneAction";
import { ErrorNotice } from "../feedback/ErrorNotice";
import { LoadingStatus, useDelayedLoading } from "../ui/LoadingStatus";
import { literalInputProps } from "../ui/forms/literalInputProps";
import { useGraphEdits } from "./progressionGraphEditContext";
import {
  canPreviewChoice,
  quickLevelLimit,
  filterQuickSections,
  quickDestination,
  type QuickEntry,
  type QuickSection,
} from "./progressionQuickChoices";
import type { PickerRequest } from "./useQuickPicker";
import { ContributionSubject, DecisionHeading } from "./ProgressionContributions";
import { memberRoleKey } from "./progressionContributionGroups";
import {
  GraphAddIndicator,
  graphAddDescription,
  graphAddDirections,
} from "./GraphAddIndicator";
import { GraphActionAnchor } from "./GraphActionAnchor";
import { useGraphRemoval } from "./ProgressionGraphRemoval";
import "./progressionQuickPicker.css";

function host(trigger: HTMLElement) {
  return trigger.closest<HTMLElement>(".progression-graph__body") ?? document.body;
}

export function CardMenu({
  id,
  children,
  extra = [],
  pivot,
  onPivot,
}: {
  id: string;
  children?: ReactNode;
  pivot?: ProgressionTarget;
  onPivot?: (trigger: HTMLElement) => void;
  extra?: { key: string; label: string; onClick: (trigger: HTMLElement) => void }[];
}) {
  const { graph, operate } = useGraphEdits();
  const { frame } = graph;
  const removal = useGraphRemoval();
  const [card, setCard] = useState<HTMLButtonElement>();
  const trigger = useRef<HTMLDivElement>(null);
  const actionButton = useRef<HTMLButtonElement>(null);
  const native = useRef<HTMLSpanElement>(null);
  const [choosing, setChoosing] = useState(false);
  const sourceId = useId();
  const opener = { sourceId, trigger: actionButton };
  function rememberPivot() {
    if (actionButton.current) onPivot?.(actionButton.current);
  }
  const item = frame?.canvas.items.get(id);
  if (!frame || !item || removal?.active) return children;
  const allowRemove = graph.removable(id);
  const entries = [
    ...(pivot
      ? [
          {
            key: "pivot",
            label: graph.ambiguous ? (
              "Explore from here"
            ) : (
              <span ref={native}>
                <ProgressionSubjectLink
                  subject={pivot}
                  onActivate={rememberPivot}
                  opener={opener}
                  mode="graph"
                  label={item.label}
                >
                  Explore from here
                </ProgressionSubjectLink>
              </span>
            ),
          },
        ]
      : []),
    ...extra.map(({ key, label }) => ({ key, label })),
    ...(allowRemove ? [{ key: "remove", label: "Remove from graph" }] : []),
  ];
  if (!entries.length) return children;
  const run = (key: string, element: HTMLElement) => {
    setCard(undefined);
    const action = extra.find((entry) => entry.key === key);
    if (action) {
      action.onClick(element);
      return;
    }
    if (key === "remove") {
      operate({ kind: "remove-card", id }, element);
    }
  };
  const menu = {
    items: entries,
    onClick: ({
      key,
      domEvent,
    }: {
      key: string;
      domEvent: { target: EventTarget };
    }) => {
      if (key === "pivot") {
        if (graph.ambiguous) setChoosing(true);
        else if (!(domEvent.target instanceof Element && domEvent.target.closest("a")))
          native.current?.querySelector("a")?.click();
        return;
      }
      const element = card ?? trigger.current?.querySelector("button");
      if (card) card.focus({ preventScroll: true });
      if (element) run(key, element);
    },
  };
  if (!children) {
    const control = (
      <Button
        ref={actionButton}
        type="text"
        size="small"
        data-progression-path-trigger={pivot ? "pivot" : undefined}
        aria-label={"Actions for " + item.label}
        icon={<Ellipsis size={16} />}
      />
    );
    const dismiss = () => {
      setChoosing(false);
      actionButton.current?.focus({ preventScroll: true });
    };
    return (
      <>
        <Dropdown trigger={["click"]} getPopupContainer={host} menu={menu}>
          <div ref={trigger} className="progression-graph__more">
            {pivot && graph.ambiguous ? (
              <GraphPathChooser
                opener="pivot"
                open={choosing}
                onDismiss={dismiss}
                content={graph.ambiguous.map((a) => (
                  <ProgressionSubjectLink
                    key={a.step.offer}
                    subject={a.target}
                    mode="graph"
                    opener={opener}
                    label={item.label}
                    onActivate={() => {
                      rememberPivot();
                      dismiss();
                    }}
                  >
                    {a.label}
                  </ProgressionSubjectLink>
                ))}
              >
                {control}
              </GraphPathChooser>
            ) : (
              control
            )}
          </div>
        </Dropdown>
        {pivot && <SubjectFeedback sourceId={sourceId} />}
      </>
    );
  }
  return (
    <>
      <div
        className="progression-graph__card-menu"
        data-card-menu-open={card ? "" : undefined}
        onClickCapture={card ? () => setCard(undefined) : undefined}
        onContextMenu={(event) => {
          event.preventDefault();
          setCard(event.currentTarget.querySelector("button") ?? undefined);
        }}
        onKeyDownCapture={(event) => {
          const target = event.target;
          if (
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
            setCard(target);
          }
          if (
            !card &&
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
        {children}
      </div>
      {card && (
        <Dropdown
          open
          // eslint-disable-next-line jsx-a11y/no-autofocus -- Arrow keys belong to the menu the user just opened.
          autoFocus
          onOpenChange={(open) => {
            if (!open) setCard(undefined);
          }}
          trigger={["click"]}
          getPopupContainer={host}
          menu={{
            ...menu,
            onKeyDown: (event) => {
              if (event.key !== "Escape") return;
              event.preventDefault();
              event.stopPropagation();
              setCard(undefined);
              card.focus({ preventScroll: true });
            },
          }}
        >
          <GraphActionAnchor anchor={card} />
        </Dropdown>
      )}
    </>
  );
}

export function QuickAdd({
  id,
  label,
  tabIndex,
}: {
  id: string;
  label: string;
  tabIndex?: number;
}) {
  const { graph, picker, focusEndpoint } = useGraphEdits();
  const descriptionId = useId();
  const removal = useGraphRemoval();
  const button = useRef<HTMLButtonElement>(null);
  const request = picker.request?.id === id ? picker.request : undefined;
  const states = graph.branches.get(id);
  const exhausted =
    !graph.searchable.has(id) &&
    states?.size &&
    [...states.values()].every((s) => s === "exhausted");
  if (removal?.active || (!request && exhausted)) return null;
  const directions = graphAddDirections(graph, id);
  const description =
    graph.searchable.has(id) && !directions.upstream && !directions.downstream
      ? "Search spells by rank"
      : graphAddDescription(directions);
  const close = () => {
    picker.dismiss();
    if (exhausted) focusEndpoint(id);
    else button.current?.focus({ preventScroll: true });
  };
  return (
    <>
      <button
        className="progression-graph__quick"
        tabIndex={tabIndex}
        data-quick-for={id}
        data-progression-path-trigger={"quick:" + id}
        type="button"
        ref={button}
        onClick={() => (request ? close() : picker.show(id))}
        aria-expanded={!!request}
        aria-haspopup="dialog"
        aria-describedby={descriptionId}
        title={description}
        aria-label={"Add connections for " + label}
      >
        <GraphAddIndicator
          {...directions}
          vertical={graph.frame?.orientation === "top-down"}
        />
        <span id={descriptionId} hidden>
          {description}
        </span>
      </button>
      {request && (
        <Popover
          trigger="click"
          placement="bottomLeft"
          autoAdjustOverflow={false}
          motion={{ motionName: "" }}
          classNames={{ root: "progression-graph__quick-popover" }}
          styles={{ root: { left: "var(--quick-left)", top: "var(--quick-top)" } }}
          open
          onOpenChange={(open) => {
            if (!open) picker.dismiss(true);
          }}
          arrow={false}
          getPopupContainer={host}
          content={
            <QuickChoices
              anchor={button}
              request={request}
              label={label}
              close={close}
            />
          }
        >
          <GraphActionAnchor anchor={button} />
        </Popover>
      )}
    </>
  );
}

type PickerActions = {
  request: PickerRequest;
  pending: boolean;
  toggle: (entries: readonly QuickEntry[]) => void;
  expand: (key: string) => void;
  submit: (entries: readonly QuickEntry[], trigger: HTMLElement) => void;
  details: (entry: QuickEntry) => void;
  read: (entry: QuickEntry, event: MouseEvent<HTMLElement>) => void;
};

// Ant handles dismissal and the portal. Position from the opening button
// and the available screen, never the height of the current search results.
function positionQuickPicker(
  panel: HTMLElement,
  button: HTMLElement,
  saved: PickerRequest["placementRef"],
) {
  const popup = panel.closest<HTMLElement>(".progression-graph__quick-popover");
  if (!popup) return;
  const container = host(button);
  const place = (resize?: Event) => {
    // Drawing a branch can move a member from the inspector onto the
    // canvas. Its replacement button belongs to the same open picker.
    const previous =
      !resize && saved.current?.host === container ? saved.current : undefined;
    const rect = button.getBoundingClientRect();
    const parent = popup.offsetParent;
    const origin =
      parent && parent !== document.body
        ? parent.getBoundingClientRect()
        : { left: -window.scrollX, top: -window.scrollY };
    const gap = 12;
    const width = popup.offsetWidth;
    const height =
      parseFloat(getComputedStyle(panel).maxHeight) +
      popup.offsetHeight -
      panel.offsetHeight;
    const right = rect.right + gap;
    const left = rect.left - gap - width;
    const edge = window.innerWidth - width - gap;
    const x =
      previous?.x ??
      (left >= gap
        ? left
        : right <= edge
          ? right
          : Math.max(gap, Math.min(edge, (rect.left + rect.right - width) / 2)));
    const beside = right <= edge || left >= gap;
    const y =
      previous?.y ??
      Math.max(
        gap,
        Math.min(
          window.innerHeight - height - gap,
          beside ? rect.top - 24 : rect.bottom + gap,
        ),
      );
    saved.current = { host: container, x, y };
    popup.style.setProperty("--quick-left", x - origin.left + "px");
    popup.style.setProperty("--quick-top", y - origin.top + "px");
  };
  place();
  window.addEventListener("resize", place);
  return () => window.removeEventListener("resize", place);
}

function QuickChoices({
  anchor,
  request,
  label,
  close,
}: {
  anchor: RefObject<HTMLButtonElement | null>;
  request: PickerRequest;
  label: string;
  close: () => void;
}) {
  const { graph, operate, picker, inspect, readChoice } = useGraphEdits();
  const { frame, quick } = graph;
  const {
    id,
    filter,
    leadsOnly,
    checked,
    showingChecked,
    expanded,
    target,
    positionRef,
  } = request;
  const { change } = picker;
  const panel = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (panel.current && anchor.current)
      return positionQuickPicker(panel.current, anchor.current, request.placementRef);
  }, [anchor, request.placementRef]);
  const input = useRef<HTMLInputElement>(null);
  const nextFocus = useRef<string | undefined>(undefined);
  function remember() {
    graph.rememberBookmark({
      quick: {
        id,
        filter,
        leadsOnly,
        top: positionRef.current.top,
        expanded: [...expanded],
      },
    });
  }
  const rememberAtClose = useEffectEvent(remember);
  useLayoutEffect(() => () => rememberAtClose(), []);
  const source = quick?.id === id ? quick : undefined;
  const loading = !source || (source.pending && !source.ambiguous);
  const partial = source?.error || source?.ambiguous;
  // Let fast reads settle before showing an incomplete catalog. Once open,
  // appending pages and checking another source never replace the list.
  const delayed = useDelayedLoading(loading);
  const [revealed, setRevealed] = useState(!!request.commit);
  const reveal = revealed || !loading || delayed || !!target;
  if (reveal && !revealed) setRevealed(true);
  const sections = useMemo(
    () => (reveal && source ? graph.quickCatalog : []),
    [reveal, source, graph.quickCatalog],
  );
  const entries = sections.flatMap((s) => s.entries);
  const rule = request.rule;
  const ruleEntry = rule && entries.find((entry) => entry.key === rule.key);
  const returnBook = useRef<string | undefined>(undefined);
  const sourceLink = useRef<HTMLElement | undefined>(undefined);
  const readSource: RecordReferenceHandler | undefined =
    readChoice &&
    ((record, trigger, navigation, landing) => {
      if (!navigation || graph.batchPending) return;
      sourceLink.current = trigger;
      const key = rule?.key ?? JSON.stringify(["source", navigation, landing]);
      remember();
      readChoice(record, trigger, navigation, landing, {
        kind: "progression-graph",
        linkKey: key,
        rememberHandoff: remember,
        quickRead: {
          navigation,
          generation: graph.generation,
          label: ruleEntry?.title ?? label,
          update: picker.read(key),
        },
      });
    });
  const back = () => {
    if (!rule) return;
    returnBook.current = rule.key;
    change({ rule: undefined });
  };
  const exitMissingRule = useEffectEvent(() => {
    if (rule && !ruleEntry && !loading && !partial) back();
  });
  useLayoutEffect(() => exitMissingRule(), [rule, ruleEntry, loading, partial]);
  const matching = filterQuickSections(sections, { filter, leadsOnly });
  const visible = showingChecked
    ? filterQuickSections(sections, { checked })
    : checked
      ? filterQuickSections(sections, { filter, leadsOnly, additionsOnly: true })
      : matching;
  const selectedEntries = entries.filter((e) => checked?.has(e.key));
  const matchingKeys = new Set(
    matching.flatMap((section) => section.entries.map((e) => e.key)),
  );
  const hidden = checked
    ? [...checked].filter((key) => !matchingKeys.has(key)).length
    : 0;
  const countChecked = checked?.size ?? 0;
  const invalid = countChecked > selectedEntries.length;
  const querying = !!filter.trim() || leadsOnly || !!showingChecked;
  const empty = !loading && !partial && !visible.length;
  const complete = empty && !querying && !checked;
  const closeButton = useRef<HTMLButtonElement>(null);
  // Shrinking from thirteen remaining choices to twelve must not expand
  // unrelated sections or move their controls out from under the pointer.
  const [foldSections, setFoldSections] = useState(false);
  if (!foldSections && entries.length > 12 && sections.length > 1)
    setFoldSections(true);
  const pending = graph.batchPending;
  const cancel = () => change({ checked: undefined, showingChecked: false });
  const goTop = () => {
    positionRef.current = { top: 0 };
    if (list.current) list.current.scrollTop = 0;
  };
  const handoff = target && quickDestination(sections, target);
  // A focused result can arrive before the ordinary pages. Keep it in view
  // as groups fill in above it, until the user moves focus or scrolls.
  const handoffAnchor = useRef<HTMLElement | null>(null);
  const restore = useEffectEvent(() => {
    const panel = list.current;
    if (!panel) return;
    const controls = [...panel.querySelectorAll<HTMLElement>("[data-quick-key]")];
    if (target && handoff) {
      const activation = handoff.entry || handoff.child || handoff.parent;
      const destination = controls.find((c) => c.dataset.quickKey === activation.key);
      if (!destination) return;
      const next = new Set(expanded);
      next.add(handoff.parent.key);
      if (handoff.child) next.add(handoff.child.key);
      change({ target: undefined, expanded: next });
      destination.focus({ preventScroll: true });
      panel.scrollTop +=
        destination.getBoundingClientRect().top - panel.getBoundingClientRect().top;
      positionRef.current.top = panel.scrollTop;
      handoffAnchor.current = destination;
    } else if (!target) {
      const focused = handoffAnchor.current;
      if (focused && focused === document.activeElement && panel.contains(focused)) {
        const row = focused.getBoundingClientRect();
        const bounds = panel.getBoundingClientRect();
        if (row.top < bounds.top || row.bottom > bounds.bottom)
          panel.scrollTop += row.top - bounds.top;
        positionRef.current.top = panel.scrollTop;
        return;
      }
      handoffAnchor.current = null;
      if (positionRef.current.top && panel.scrollHeight > panel.clientHeight)
        panel.scrollTop = positionRef.current.top;
      if (positionRef.current.focus && document.activeElement === document.body)
        controls
          .find((c) => c.dataset.quickKey === positionRef.current.focus)
          ?.focus({ preventScroll: true });
    }
  });
  useLayoutEffect(() => {
    const control = complete ? closeButton.current : input.current;
    control?.focus({ preventScroll: true });
  }, [positionRef, complete]);
  useLayoutEffect(() => restore(), [sections, target, loading]);
  const reader = request.reader;
  useLayoutEffect(() => {
    if (!list.current) return;
    if (reader?.state === "return" && !reader.book && sourceLink.current) {
      const trigger = sourceLink.current;
      sourceLink.current = undefined;
      if (!rule) list.current.scrollTop = positionRef.current.top;
      (trigger.isConnected ? trigger : input.current)?.focus({ preventScroll: true });
      return;
    }
    if (rule) return;
    const key =
      returnBook.current ??
      (reader?.state === "return" && reader.book ? reader.key : undefined);
    if (!key) return;
    returnBook.current = undefined;
    const book = list.current.querySelector<HTMLElement>(
      '[data-quick-read="' + CSS.escape(key) + '"] :is(a,button)',
    );
    list.current.scrollTop = positionRef.current.top;
    (book ?? input.current ?? anchor.current)?.focus({ preventScroll: true });
  }, [anchor, positionRef, reader, rule]);
  const committed =
    request.commit?.version === request.version ? request.commit : undefined;
  useLayoutEffect(() => {
    // WebKit can focus the surrounding scroll pane after a pointer add.
    // Resume in the picker unless focus has moved to another control.
    const active = document.activeElement;
    if (!committed || (active !== input.current && !active?.contains(panel.current)))
      return;
    const key = nextFocus.current;
    const next =
      key &&
      list.current?.querySelector<HTMLElement>(
        '[data-quick-key="' + CSS.escape(key) + '"]',
      );
    if (next) next.focus({ preventScroll: true });
    else {
      input.current?.focus({ preventScroll: true });
      input.current?.select();
    }
  }, [committed]);
  if (!frame) return null;
  const actions: PickerActions = {
    details: ({ key }) => {
      if (pending) return;
      remember();
      change({ rule: { key, token: Symbol() } });
    },
    read: ({ navigation, key, title, target }, event) => {
      if (!readChoice || !navigation || !isPrimaryActivation(event)) return;
      event.preventDefault();
      if (pending) return;
      const trigger = event.currentTarget;
      trigger.focus({ preventScroll: true });
      remember();
      const book = previewTicket(key);
      readChoice(navigation.record_key, trigger, navigation, undefined, {
        kind: "progression-graph",
        linkKey: key,
        rememberHandoff: remember,
        quickRead: {
          navigation,
          label: title,
          target,
          generation: graph.generation,
          preview: book.render,
          update: picker.read(key, book),
        },
      });
    },
    request,
    pending,
    toggle: (rows) => {
      const next = new Set(checked);
      const clear = rows.every((row) => next.has(row.key));
      for (const row of rows) {
        if (clear) next.delete(row.key);
        else next.add(row.key);
      }
      change({ checked: next, showingChecked: !!next.size && showingChecked });
    },
    expand: (key) => {
      const next = new Set(expanded);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      change({ expanded: next, target: undefined });
    },
    submit: (rows, trigger) => {
      if (!source || !rows.length || pending) return;
      picker.cancelPendingRead();
      // Save reading position before the session takes the one Undo snapshot.
      remember();
      const options = [
        ...(list.current?.querySelectorAll<HTMLElement>("button[data-quick-key]") ??
          []),
      ];
      const index = options.indexOf(trigger);
      nextFocus.current =
        index < 0
          ? undefined
          : (options[index + 1] ?? options[index - 1])?.dataset.quickKey;
      const additions = rows.map((row) => row.addition);
      operate({ kind: "add-rows", id, owner: source.owner, additions }, trigger);
    },
  };
  const collapse = !querying && foldSections;
  const combined =
    selectedEntries.length && !invalid
      ? graph.quickInputs?.(selectedEntries.map((row) => row.addition))
      : undefined;
  return (
    <div
      ref={panel}
      className="progression-graph__quick-panel"
      data-waiting={!reveal || undefined}
      data-picker={id}
      data-progression-path-choice={"quick:" + id}
      inert={picker.covered || reader?.state === "presented"}
      role="dialog"
      aria-label={"Add connections for " + label}
      onKeyDownCapture={(event) => {
        if (!event.currentTarget.contains(event.target as Node)) return;
        if (event.key === "Tab" && rule) {
          const controls = [
            ...event.currentTarget.querySelectorAll<HTMLElement>(
              "a[href],button,input,select,textarea,[tabindex]",
            ),
          ].filter(
            (el) =>
              el.tabIndex >= 0 &&
              !el.matches(":disabled") &&
              el.getClientRects().length > 0,
          );
          if (
            event.target ===
            (event.shiftKey ? controls[0] : controls[controls.length - 1])
          ) {
            event.preventDefault();
            (event.shiftKey ? controls[controls.length - 1] : controls[0])?.focus();
          }
        }
        if (event.key === "Escape") {
          event.preventDefault();
          event.stopPropagation();
          if (reader?.state === "pending") picker.cancelPendingRead();
          else if (rule) back();
          else if (checked) cancel();
          else close();
        }
      }}
    >
      {rule && ruleEntry && (
        <QuickRuleView
          entry={ruleEntry}
          facts={
            graph.quickPreview?.token === rule.token
              ? graph.quickPreview.facts
              : undefined
          }
          back={back}
          close={close}
          onReference={readSource}
        />
      )}
      <div
        className="progression-graph__quick-choices"
        hidden={!!ruleEntry}
        inert={!!ruleEntry}
      >
        <span className="sr-only" role="status">
          {committed?.feedback}
        </span>
        <div className="progression-graph__picker-title">
          <strong>{label}</strong>
          {(!!entries.length || !!checked) && (
            <PaneIconButton
              icon={<ListChecks size={17} aria-hidden />}
              label="Select multiple"
              aria-pressed={!!checked}
              disabled={pending}
              onClick={() => (checked ? cancel() : change({ checked: new Set() }))}
            />
          )}
          <PaneIconButton
            ref={closeButton}
            icon={<X size={16} aria-hidden />}
            label="Close connections"
            onClick={close}
          />
        </div>
        {!complete && (
          <div className="progression-graph__quick-filter">
            <Input
              {...literalInputProps}
              aria-label="Filter connections"
              placeholder="Filter connections"
              value={filter}
              ref={(el) => {
                input.current = el?.input ?? null;
              }}
              allowClear
              onChange={(event) => {
                goTop();
                change({
                  filter: event.target.value,
                  target: undefined,
                  showingChecked: false,
                });
              }}
            />
            {(leadsOnly || entries.some((entry) => entry.leadsTo)) && (
              <AtlasTooltip title="Leads to options" placement="right">
                <Button
                  aria-label="Filter connections that lead to options"
                  color={leadsOnly ? "primary" : "default"}
                  variant="outlined"
                  aria-pressed={leadsOnly}
                  icon={<Split size={16} aria-hidden />}
                  onClick={() => {
                    goTop();
                    change({
                      leadsOnly: !leadsOnly,
                      target: undefined,
                      showingChecked: false,
                    });
                  }}
                />
              </AtlasTooltip>
            )}
          </div>
        )}
        <div
          className="progression-graph__next-list"
          data-empty={empty || undefined}
          ref={list}
          onScroll={(event) => {
            if (event.currentTarget.scrollTop !== positionRef.current.top)
              handoffAnchor.current = null;
            positionRef.current = {
              ...positionRef.current,
              top: event.currentTarget.scrollTop,
            };
          }}
          onFocus={(event) => {
            positionRef.current = {
              ...positionRef.current,
              focus:
                event.target.closest<HTMLElement>("[data-quick-key]")?.dataset.quickKey,
            };
          }}
        >
          <ReferenceHelpProvider onReference={readSource}>
            {visible.map((section) => (
              <ConnectionSection
                key={section.key}
                section={section}
                actions={actions}
                collapsible={collapse}
                reveal={handoff?.parent.key === section.key ? handoff : undefined}
              />
            ))}
          </ReferenceHelpProvider>
          {source?.ambiguous ? (
            <Button
              type="link"
              onClick={() => {
                close();
                inspect(id);
              }}
            >
              Choose path for {label}
            </Button>
          ) : source?.error ? (
            <ErrorNotice
              compact
              error={source.error}
              title={"Could not check all connections for " + label + "."}
              action={
                <Button type="link" onClick={() => graph.retryQuick(id)}>
                  Retry {label}
                </Button>
              }
            />
          ) : null}
          {loading && !visible.length && committed && <div>{committed.feedback}</div>}
          {loading && <LoadingStatus label="Checking connections…" />}
          {empty && (
            <div role="status">
              {showingChecked
                ? "No selected connections available"
                : committed?.filter === filter && filter
                  ? committed.feedback
                  : querying
                    ? "No matching connections"
                    : "All connections shown"}
            </div>
          )}
        </div>
        {checked && (
          <div className="progression-graph__selection">
            {combined && (
              <small className="progression-graph__combined">{combined}</small>
            )}
            {invalid && !loading && (
              <div role="status">
                Some selections are unavailable. Clear them or retry.
              </div>
            )}
            <div className="progression-graph__selection-actions">
              <span role="status">
                {countChecked} selected
                {hidden > 0 && !showingChecked && " · " + hidden + " hidden"}
              </span>
              <Button size="small" onClick={cancel}>
                Cancel
              </Button>
              <Button
                size="small"
                type="primary"
                icon={<Plus size={15} aria-hidden />}
                disabled={!countChecked || invalid || pending}
                onClick={(e) => actions.submit(selectedEntries, e.currentTarget)}
              >
                Add {countChecked}
              </Button>
            </div>
            {(hidden > 0 || showingChecked) && (
              <div>
                <Button
                  type="link"
                  size="small"
                  onClick={() => {
                    goTop();
                    change({ showingChecked: !showingChecked });
                  }}
                >
                  {showingChecked ? "Back to matches" : "Show selected"}
                </Button>
                {hidden > 0 && (
                  <Button
                    type="link"
                    size="small"
                    onClick={() =>
                      change({
                        checked: new Set(
                          [...checked].filter((k) => matchingKeys.has(k)),
                        ),
                        showingChecked: false,
                      })
                    }
                  >
                    Clear hidden
                  </Button>
                )}
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}

function ConnectionSection({
  section,
  actions,
  collapsible,
  reveal,
  child = false,
}: {
  section: QuickSection;
  actions: PickerActions;
  collapsible: boolean;
  reveal?: ReturnType<typeof quickDestination>;
  child?: boolean;
}) {
  const { quickInputs } = useGraphEdits().graph;
  const { request, pending, toggle, expand, submit } = actions;
  const { expanded, checked, filter, showingChecked } = request;
  const { key, heading, label, direct, entries, children, drawn, complete } = section;
  const filtered = (!!filter.trim() || request.leadsOnly) && !showingChecked;
  // New pages may cross the folding threshold. Leave any previously
  // exposed rows open, including a row with keyboard focus or a check.
  const [initiallyOpen, setInitiallyOpen] = useState(
    !filtered && !showingChecked && !collapsible,
  );
  const open = !collapsible || initiallyOpen || expanded.has(key) || !!reveal;
  const count = entries.length;
  const selected = checked
    ? entries.filter((entry) => checked.has(entry.key)).length
    : 0;
  const matches = count + direct.filter((entry) => !("addition" in entry)).length;
  const noun = count === 1 ? "match" : "matches";
  const status = showingChecked
    ? count + " selected"
    : !complete
      ? undefined
      : checked
        ? selected + " of " + count + (filtered ? " " + noun : "") + " selected"
        : filtered
          ? matches + (matches === 1 ? " match" : " matches")
          : drawn
            ? drawn + " of " + (drawn + count) + " on graph"
            : count
              ? count + " available"
              : "Search only";
  const duplicate = open && (count === 1 || (children.length === 1 && !direct.length));
  const bulk = count > 0 && complete && !duplicate && !showingChecked;
  const extra =
    bulk && !checked ? quickInputs?.(entries.map((e) => e.addition)) : undefined;
  const context = section.section.contribution;
  const first = entries[0]?.addition.row.choice;
  const subtitle = extra && <small>{extra}</small>;
  const content = (
    <span>
      <strong>{heading}</strong>
      {(collapsible || checked || count > 1 || drawn > 0 || !complete) && (
        <small className="progression-graph__scope-status">{status}</small>
      )}
      {subtitle}
    </span>
  );
  const roles = new Set<string>();
  return (
    <section
      aria-label={label}
      data-group-section={section.section.key}
      className={child ? "progression-graph__subsection" : undefined}
    >
      <div className="progression-graph__scope">
        {collapsible ? (
          <Button
            type="text"
            className="progression-graph__quick-section"
            aria-expanded={open}
            data-quick-key={key}
            onClick={() => {
              setInitiallyOpen(false);
              if (!initiallyOpen || expanded.has(key)) expand(key);
            }}
          >
            {open ? (
              <ChevronDown size={14} aria-hidden />
            ) : (
              <ChevronRight size={14} aria-hidden />
            )}
            {content}
          </Button>
        ) : (
          <h5 data-quick-key={key} tabIndex={-1}>
            {content}
          </h5>
        )}
        {bulk &&
          (checked ? (
            <Checkbox
              checked={selected === count}
              className="progression-graph__check-scope"
              indeterminate={selected > 0 && selected < count}
              disabled={pending}
              aria-label={"Select " + (filtered ? "matches in " : "") + label}
              onChange={() => toggle(entries)}
            />
          ) : (
            <Button
              className="progression-graph__scope-add"
              color="primary"
              variant="text"
              size="small"
              aria-label={
                "Add " + count + (filtered ? " " + noun : "") + " for " + label
              }
              aria-disabled={pending}
              onClick={(e) => submit(entries, e.currentTarget)}
              icon={<Plus aria-hidden size={15} />}
            >
              Add {count}
            </Button>
          ))}
      </div>
      {open && (
        <>
          {section.sharedDetails?.map((term) => (
            <p key={term}>{term}</p>
          ))}
          {context && first?.kind === "access" && (
            <div className="progression-graph__contribution">
              <DecisionHeading
                context={context}
                route={first.route}
                guidance={
                  entries[0]?.addition.direction === "up" ||
                  section.section.kind === "contributes_to"
                    ? context.input_label
                    : context.guidance
                }
              />
              <ContributionSubject
                record={
                  section.section.kind === "contributes_to"
                    ? context.provider
                    : context.input
                }
              />
            </div>
          )}
          {direct.map((entry) => {
            if (!("addition" in entry))
              return (
                <div className="progression-graph__quick-row" key={entry.key}>
                  <div className="progression-graph__rank">
                    <strong>{entry.title}</strong>
                    <small>{entry.details}</small>
                    {!entry.browse.step!.spell!.schedule_track &&
                      !entry.browse.step!.spell!.graph!.onward && (
                        <small>
                          {entry.browse.step!.spell!.graph!.details.join(" ")}
                        </small>
                      )}
                  </div>
                  <RankSearch entry={entry} />
                </div>
              );
            const choice = entry.addition.row.choice;
            const contribution = choice.kind === "access" && choice.contribution;
            const role = contribution && memberRoleKey(contribution, choice.route);
            const header =
              role &&
              !roles.has(role) &&
              contribution &&
              [contribution.member_label, contribution.restriction]
                .filter(Boolean)
                .join(" · ");
            if (role) roles.add(role);
            return (
              <ConnectionRow
                key={entry.key}
                entry={entry}
                actions={actions}
                header={header || undefined}
                also={quickInputs?.([entry.addition])}
              />
            );
          })}
          {children.map((part) => (
            <ConnectionSection
              key={part.key}
              child
              section={part}
              actions={actions}
              collapsible={
                !filtered &&
                !showingChecked &&
                (children.length > 1 || !part.section.contribution) &&
                count > quickLevelLimit
              }
              reveal={reveal?.child?.key === part.key ? reveal : undefined}
            />
          ))}
        </>
      )}
    </section>
  );
}

function RankSearch({ entry }: { entry: Pick<QuickEntry, "title" | "browse"> }) {
  const { generation } = useGraphEdits().graph;
  if (!entry.browse) return null;
  const spell = entry.browse.step?.spell;
  const forClass = !spell?.schedule_track && spell?.class_branch;
  return (
    <span className="progression-graph__rank-search">
      <SpellBrowse link={entry.browse} generation={generation}>
        Search
        <span className="sr-only">
          {forClass
            ? " " + forClass + " spells · "
            : spell?.graph?.rank === 0 && !spell.schedule_track
              ? " spells · "
              : " for "}
          {entry.title}
          {spell?.casting_branch && " · " + spell.casting_branch}
        </span>
      </SpellBrowse>
    </span>
  );
}

function ConnectionRow({
  entry,
  actions,
  header,
  also,
}: {
  entry: QuickEntry;
  actions: PickerActions;
  header?: string;
  also?: string;
}) {
  const { key, title, details, addition } = entry;
  const { request, pending, submit, toggle } = actions;
  const { checked } = request;
  const choice = addition.row.choice;
  const rank = spellRankOffer(choice);
  const inlineCount = entry.leadsTo && rank;
  const offer =
    entry.browse ?? (rank && choice.kind === "access" ? choice.action : undefined);
  const spell = offer?.step?.spell;
  const preview = [
    "Preview " + title,
    !spell?.schedule_track && spell?.class_branch,
    spell?.casting_branch,
  ]
    .filter(Boolean)
    .join(" · ");
  const content = (
    <span>
      <strong>{title}</strong>
      {details && (
        <small>
          {details}
          {inlineCount && " · " + entry.leadsTo}
        </small>
      )}
      {!inlineCount && entry.leadsTo && <small>{entry.leadsTo}</small>}
      {also && <small>{also}</small>}
    </span>
  );
  return (
    <>
      {header && <small className="progression-graph__role">{header}</small>}
      <div
        className="progression-graph__quick-row"
        data-contribution-route={
          choice.kind === "access" && choice.contribution ? choice.route.id : undefined
        }
      >
        {checked ? (
          <Checkbox
            className="progression-graph__next"
            checked={checked.has(key)}
            data-quick-key={key}
            disabled={pending}
            onChange={() => toggle([entry])}
          >
            {content}
          </Checkbox>
        ) : (
          <button
            type="button"
            className="progression-graph__next"
            data-quick-key={key}
            aria-disabled={pending}
            onClick={(e) => submit([entry], e.currentTarget)}
          >
            {content}
            <Plus size={15} aria-hidden />
          </button>
        )}
        {!checked && entry.browse && <RankSearch entry={entry} />}
        {!checked && canPreviewChoice(entry) && (
          <span data-quick-read={key}>
            {entry.navigation ? (
              <ProgressionReadLink
                navigation={entry.navigation}
                label={preview}
                onClick={(event) => actions.read(entry, event)}
              />
            ) : (
              <InlineIconButton
                icon={<BookOpen size={15} aria-hidden />}
                label={preview}
                disabled={pending}
                onClick={() => actions.details(entry)}
              />
            )}
          </span>
        )}
      </div>
    </>
  );
}
