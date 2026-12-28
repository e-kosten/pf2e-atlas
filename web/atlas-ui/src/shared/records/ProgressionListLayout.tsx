import {
  listRole,
  orderListSections,
  type ListRole,
  type Section,
} from "./progressionSections";
import {
  trackProgressionReading,
  progressionScrollBounds,
  progressionScrollTarget,
  progressionScroller,
} from "./progressionScroller";
import {
  Fragment,
  createContext,
  useCallback,
  useContext,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  useSyncExternalStore,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { Button, Popover } from "antd";
import { useQueryClient, type QueryKey } from "@tanstack/react-query";
import { ChevronDown } from "lucide-react";
import { progressionNeedsReload } from "./recordExploreQueries";
import { LoadingStatus, loadingFeedbackDelay } from "../ui/LoadingStatus";
import { FirstListPage, ListReads, createListReads } from "./progressionListReads";
import { ProgressionError } from "./ProgressionError";
import type { ProgressionViewState, ContributionFocus } from "./progressionVisit";
import type { ProgressionMode } from "../../app/progressionLocation";

export type ListTarget = {
  section: string;
  explicit: boolean;
  focus?: ContributionFocus;
};

// A new destination replaces the old Graph position only once the switch
// commits. A cancelled switch must preserve both modes' reading positions.
export function rememberModeScroll(
  saved: ProgressionViewState["scroll"] | undefined,
  mode: ProgressionMode,
  scrollTop: number | undefined,
  target?: ListTarget,
): ProgressionViewState["scroll"] {
  const scroll = { ...saved, [mode]: scrollTop };
  if (target?.explicit) delete scroll.graph;
  return scroll;
}

// Only a deliberate jump or a committed selection supersedes an existing visit.
export function revealListSection(heading: HTMLElement) {
  const previous = heading.closest("section")?.previousElementSibling;
  const destination = previous?.matches(".progression-path") ? previous : heading;
  destination.scrollIntoView?.({ block: "start" });
  heading.focus({ preventScroll: true });
}

function markListTarget(heading: HTMLElement | null) {
  const view = heading?.closest(".record-progression__view");
  if (!view || !heading) return;
  view
    .querySelector("[data-explicit-section]")
    ?.removeAttribute("data-explicit-section");
  if (heading.dataset.listSection) heading.dataset.explicitSection = "";
}
export function listTarget(
  view: HTMLElement | null,
  scroller: Element | null,
  restoring: boolean,
): ListTarget | undefined {
  const explicit = view?.querySelector<HTMLElement>("[data-explicit-section]");
  const top = scroller ? progressionScrollBounds(scroller).top : 0;
  const heading =
    explicit ??
    (!restoring
      ? [...(view?.querySelectorAll<HTMLElement>("[data-list-section]") ?? [])].find(
          (h) => (h.closest("section") ?? h).getBoundingClientRect().bottom > top,
        )
      : undefined);
  const section = heading?.dataset.listSection;
  if (!section || ["choices", "direct_options", "facts"].includes(section)) return;
  return { section, explicit: !!explicit };
}

export const ProgressionListControls = createContext<HTMLElement | null>(null);

const CurrentRole = createContext<ListRole | undefined>(undefined);
type SectionTarget = { node: HTMLHeadingElement; title: string; role?: ListRole };
function listShortcuts(ordered: SectionTarget[]) {
  const first = ordered[0];
  // A class table can fill several screens. Go straight to the decisions
  // even when the class also has ordinary dependents.
  const choices = ordered.some(
    ({ node }) => node.dataset.listSection === "class_features",
  )
    ? ordered.find(({ role }) => role === "option")
    : undefined;
  const next =
    choices ??
    ordered.find(({ role }) => role === "dependent" || role === "option") ??
    ordered.find(({ role }) => role === "rank");
  const source = ordered.find(({ role }) => role === "source");
  return [
    { id: "next", label: "Next steps", target: next },
    { id: "source", label: "How to get it", target: source },
  ].filter(({ target }) => target && target !== first);
}

type RegisterSection = (target: SectionTarget) => () => void;
const SectionNavigation = createContext<RegisterSection | undefined>(undefined);

type Count = { section: string; count: number; partial: boolean; withPicker?: boolean };
const RegisterCount = createContext<((value: Count) => () => void) | undefined>(
  undefined,
);
const HeadingCounts = createContext<ReadonlyMap<string, number> | undefined>(undefined);
function completedCounts(counts: Count[]) {
  const totals = new Map<string, number>();
  for (const { section, count } of counts) {
    if (count) totals.set(section, (totals.get(section) ?? 0) + count);
  }
  for (const { section, partial } of counts) {
    if (partial) totals.delete(section);
  }
  return totals;
}

// Each stream reports the count of its visible section.
export function ProgressionListCount({ section, count, partial, withPicker }: Count) {
  const register = useContext(RegisterCount);
  useLayoutEffect(
    () => register?.({ section, count, partial, withPicker }),
    [register, section, count, partial, withPicker],
  );
  return null;
}

export function ProgressionListHeading({
  title,
  sectionKey,
  id,
  heading = "h2",
  navigable = true,
}: {
  title: string;
  sectionKey?: string;
  id?: string;
  heading?: "h2" | "h3";
  navigable?: boolean;
}) {
  const fallbackId = useId();
  const register = useContext(SectionNavigation);
  const role = useContext(CurrentRole);
  const captureHeading = useCallback(
    (node: HTMLHeadingElement | null) => {
      if (!node) return;
      return navigable ? register?.({ node, title, role }) : undefined;
    },
    [navigable, register, role, title],
  );
  const Heading = heading;
  const counts = useContext(HeadingCounts);
  const total = sectionKey && counts?.get(sectionKey);
  return (
    <Heading
      aria-label={total ? title : undefined}
      aria-description={total ? String(total) : undefined}
      data-list-section={sectionKey}
      id={id ?? fallbackId}
      ref={captureHeading}
      tabIndex={-1}
    >
      {title}
      {total && <span className="progression-section-count">&nbsp;({total})</span>}
    </Heading>
  );
}

export function ProgressionListSection({
  title,
  sectionKey,
  children,
  controls,
  heading = "h2",
  navigable = true,
  className,
}: {
  title: string;
  sectionKey?: string;
  children: ReactNode;
  controls?: ReactNode;
  heading?: "h2" | "h3";
  navigable?: boolean;
  className?: string;
}) {
  const id = useId();
  const label = (
    <ProgressionListHeading
      title={title}
      sectionKey={sectionKey}
      id={id}
      heading={heading}
      navigable={navigable}
    />
  );
  return (
    <section aria-labelledby={id} className={className}>
      {controls ? (
        <div className="record-progression__feat-heading">
          {label}
          {controls}
        </div>
      ) : (
        label
      )}
      {children}
    </section>
  );
}

// A read can supply several sections and several reads can supply a single
// destination. Keep the read's body keyed independently from the heading.
export type ListPart = Section & {
  body: ReactNode;
  stream?: string;
  compact?: boolean;
  standalone?: boolean;
  navigable?: boolean;
};

export function ProgressionSections({
  selectSource = false,
  parts,
  beforeOptions,
}: {
  selectSource?: boolean;
  parts: readonly ListPart[];
  beforeOptions?: ReactNode;
}) {
  const sections = new Map<string, ListPart[]>();
  for (const part of orderListSections(parts, selectSource)) {
    const peers = sections.get(part.key) ?? [];
    peers.push(part);
    sections.set(part.key, peers);
  }
  const ordered = [...sections];
  const rendered: ReactNode[] = ordered.map(([key, peers]) => {
    const first = peers[0];
    if (peers.every((p) => p.navigable === false && p.body == null)) return null;
    return (
      <CurrentRole key={key} value={listRole(first)}>
        {first.standalone ? (
          first.body
        ) : (
          <ProgressionListSection
            title={first.title}
            sectionKey={key}
            navigable={peers.some((p) => p.navigable !== false)}
            className={first.compact ? "record-progression__compact-rows" : undefined}
          >
            {peers.map(({ body, stream }) =>
              stream ? (
                <div
                  key={stream}
                  data-progression-pages={stream}
                  className="record-progression__contribution"
                >
                  {body}
                </div>
              ) : (
                <Fragment key={stream ?? key}>{body}</Fragment>
              ),
            )}
          </ProgressionListSection>
        )}
      </CurrentRole>
    );
  });
  if (beforeOptions) {
    // Retain one control group even when an answer removes the last option.
    // With no remaining answers the editor still belongs before alternative
    // sources. Keep a mandatory source prompt ahead of the editor.
    const index = ordered.findIndex(([, [first]]) => {
      const role = listRole(first);
      return (
        role === "option" ||
        (role === "source" && !(selectSource && first.kind === "providers"))
      );
    });
    rendered.splice(
      index < 0 ? ordered.length : index,
      0,
      <Fragment key="path-controls">{beforeOptions}</Fragment>,
    );
  }
  return rendered;
}

export function ProgressionReadStatus({
  error,
  errorTitle,
  retry,
  onReload,
  reloadLabel,
  pending,
}: {
  error: unknown;
  errorTitle?: string;
  retry: () => void;
  onReload?: () => void;
  reloadLabel?: string;
  pending: boolean;
}) {
  return (
    <>
      {error != null && (
        <ProgressionError
          error={error}
          title={errorTitle}
          retry={retry}
          onReload={onReload}
          reloadLabel={reloadLabel}
        />
      )}
      {error == null && pending && (
        <LoadingStatus
          label="Loading relationships…"
          className="progression-list-status"
        />
      )}
    </>
  );
}

// Measure the opening sections and their outline together. Release as soon as
// the first pages settle, with a short upper bound for slow optional reads.
// Once released, never block interaction again during this visit to List.
function useListOpening(initialQuery?: QueryKey) {
  const client = useQueryClient();
  // A staged switch or a return already has content. Never blank the new
  // view on account of a background read that outlives its preparation.
  // undefined before registration, a count during the first batch, then
  // null once released. Mounts and unmounts in one commit settle together.
  const [waiting, setWaiting] = useState<number | null | undefined>(() =>
    initialQuery && !client.getQueryData(initialQuery) ? undefined : null,
  );
  const register = useCallback(() => {
    setWaiting((n) => (n === null ? null : (n ?? 0) + 1));
    return () => setWaiting((n) => (n == null ? n : n - 1));
  }, []);
  if (waiting === 0) setWaiting(null);
  const opening = !!waiting;
  useEffect(() => {
    if (!opening) return;
    const limit = setTimeout(() => setWaiting(null), loadingFeedbackDelay);
    return () => clearTimeout(limit);
  }, [opening]);
  return { opening, register: waiting === null ? null : register };
}

export function ProgressionListLayout({
  children,
  queryKey,
  initialQuery,
}: {
  children: ReactNode;
  queryKey: QueryKey;
  initialQuery?: QueryKey;
}) {
  const [enqueue] = useState(createListReads);
  const initial = useListOpening(initialQuery);
  const cache = useQueryClient().getQueryCache();
  const isRetaining = () =>
    cache
      .findAll({ queryKey, type: "active" })
      .some(
        ({ state }) =>
          state.fetchStatus === "fetching" ||
          (state.status === "error" && !progressionNeedsReload(state.error)),
      );
  const retaining = useSyncExternalStore(cache.subscribe, isRetaining);
  const compactSlot = useContext(ProgressionListControls);
  const layout = useRef<HTMLDivElement>(null);
  const reading = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (reading.current)
      return trackProgressionReading(reading.current, "list").disconnect;
  }, []);
  const navigation = useRef<HTMLElement>(null);
  const focusKey = useRef<string | undefined>(undefined);
  const popoverId = useId();
  const [counts, setCounts] = useState<Count[]>([]);
  const registerCount = useCallback((value: Count) => {
    setCounts((current) => [...current, value]);
    return () => setCounts((current) => current.filter((item) => item !== value));
  }, []);
  const [targets, setTargets] = useState<SectionTarget[]>([]);
  const totals = completedCounts(counts);
  // An incomplete group can already be long enough to need navigation.
  // Reserve the outline now, while withholding the final number.
  const hasShortcut =
    counts.some(({ count }) => count > 8) ||
    targets.some(({ node }) => (totals.get(node.dataset.listSection ?? "") ?? 0) > 8);
  const [wide, setWide] = useState(false);
  const [admitted, setAdmitted] = useState<boolean>();
  const [open, setOpen] = useState(false);

  const register = useCallback<RegisterSection>((target) => {
    setTargets((current) => [...current, target]);
    return () => setTargets((current) => current.filter((item) => item !== target));
  }, []);

  useLayoutEffect(() => {
    const body = reading.current;
    const pane = progressionScroller(body);
    if (!body || !pane) return;
    const measure = () => {
      const pane = progressionScroller(body);
      if (!pane) return;
      // Only a sibling toolbar reduces the standalone scroll pane's height.
      // Explore's toolbar scrolls with its content. Counting it here can make
      // the outline repeatedly appear and disappear near the threshold.
      const space =
        pane.clientHeight +
        (compactSlot?.parentElement === pane.parentElement
          ? compactSlot.offsetHeight
          : 0);
      const rootSize = parseFloat(getComputedStyle(document.documentElement).fontSize);
      const nextWide =
        getComputedStyle(pane).containerName !== "progression-detail" &&
        (layout.current?.parentElement?.clientWidth ?? pane.clientWidth) >=
          64 * rootSize &&
        space >= 22 * rootSize;
      setWide(nextWide);
      if (nextWide) setOpen(false);
      const bottomInset = parseFloat(getComputedStyle(pane).paddingBlockEnd);
      layout.current?.style.setProperty(
        "--progression-outline-space",
        `${Math.max(0, pane.clientHeight - bottomInset)}px`,
      );
      if (!retaining || !admitted) {
        // A long collapsed section still needs navigation. Reserve the same
        // outline before opening it so neither the header nor the text shifts.
        const nextAdmitted =
          hasShortcut ||
          (targets.length > 1 &&
            (body.offsetHeight > space + 24 ||
              !!body.querySelector("[data-access-fold]")));
        // Remember settled admission. Initial pending sections can still contribute targets.
        if (nextAdmitted || !retaining) setAdmitted(nextAdmitted);
        if (!nextAdmitted) setOpen(false);
      }
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(body);
    observer.observe(pane);
    const frame = body.closest(".progression-page__detail");
    if (frame) observer.observe(frame);
    if (layout.current?.parentElement) observer.observe(layout.current.parentElement);
    return () => observer.disconnect();
  }, [admitted, compactSlot, retaining, targets.length, hasShortcut, initial.opening]);

  const ordered = [...targets].sort((a, b) =>
    a.node.compareDocumentPosition(b.node) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1,
  );
  useLayoutEffect(() => {
    const focused = focusKey.current;
    if (!focused) return;
    const active = document.activeElement;
    if (active && active !== document.body && active.isConnected) return;
    const next =
      navigation.current?.querySelector<HTMLElement>(
        `[data-list-shortcut="${CSS.escape(focused)}"]`,
      ) ??
      navigation.current?.querySelector<HTMLElement>(
        !wide
          ? "button[aria-expanded]"
          : focused === "trigger" || focused === "next" || focused === "source"
            ? "[data-section-target]"
            : `[data-section-target="${CSS.escape(focused)}"]`,
      );
    if (next) {
      next.focus({ preventScroll: true });
      return;
    }
    if (retaining) return;
    const fallback =
      reading.current?.querySelector<HTMLElement>("h2, h3") ??
      reading.current
        ?.closest(".progression-page__detail")
        ?.querySelector<HTMLElement>("h1,h2");
    focusKey.current = undefined;
    fallback?.focus({ preventScroll: true });
  }, [admitted, retaining, targets, wide]);

  function jump(target: SectionTarget) {
    focusKey.current = undefined;
    setOpen(false);
    markListTarget(target.node);
    revealListSection(target.node);
    setActive(target.node.id);
  }

  const show = admitted && ordered.length > 0;
  const [active, setActive] = useState<string>();
  useLayoutEffect(() => {
    const body = reading.current;
    if (!show || !body) return;
    const update = (event?: Event) => {
      if (event && !progressionScrollTarget(event)?.contains(body)) return;
      const pane = progressionScroller(body);
      if (!pane) return;
      const bounds = progressionScrollBounds(pane);
      const explicit = targets.find(({ node }) =>
        node.matches("[data-explicit-section]:focus"),
      );
      if (explicit) {
        const rect = explicit.node.getBoundingClientRect();
        if (rect.top >= bounds.top - 1 && rect.bottom <= bounds.bottom + 1) {
          setActive(explicit.node.id);
          return;
        }
      }
      const top = bounds.top + 25;
      let nearest = -Infinity;
      let current: string | undefined;
      for (const { node } of targets) {
        const y = node.getBoundingClientRect().top;
        if (y <= top && y > nearest) {
          nearest = y;
          current = node.id;
        }
      }
      setActive(current);
    };
    update();
    body.ownerDocument.addEventListener("scroll", update, true);
    return () => body.ownerDocument.removeEventListener("scroll", update, true);
  }, [show, targets, wide]);
  // The number of visible feats describes the selected level. Keep it with its picker
  // even when the outline has room for the other section counts.
  const pickerSections = new Set(
    counts.filter((c) => c.withPicker).map((c) => c.section),
  );
  const headingTotals =
    show && wide
      ? new Map([...totals].filter(([key]) => pickerSections.has(key)))
      : totals;
  const shortcuts = show ? listShortcuts(ordered) : [];
  const directions = shortcuts.length > 0 && (
    <div className="progression-list-shortcuts">
      {shortcuts.map(
        ({ id, label, target }) =>
          target && (
            <Button
              key={id}
              type="link"
              size="small"
              data-list-shortcut={id}
              aria-description={target.title}
              onFocus={() => {
                focusKey.current = id;
              }}
              onBlur={({ relatedTarget }) => {
                if (relatedTarget?.isConnected) focusKey.current = undefined;
              }}
              onClick={() => jump(target)}
            >
              {label}
            </Button>
          ),
      )}
    </div>
  );
  const links = show && (
    <ul>
      {ordered.map((target) => {
        const section = target.node.dataset.listSection ?? "";
        const total = wide && !headingTotals.has(section) && totals.get(section);
        return (
          <li key={target.node.id}>
            <Button
              type="link"
              aria-label={target.title}
              aria-description={total ? String(total) : undefined}
              aria-current={
                (active ?? ordered[0]?.node.id) === target.node.id
                  ? "location"
                  : undefined
              }
              data-section-target={target.node.id}
              onFocus={() => {
                focusKey.current = target.node.id;
              }}
              onBlur={(event) => {
                if (
                  event.relatedTarget instanceof HTMLElement &&
                  event.relatedTarget.isConnected
                )
                  focusKey.current = undefined;
              }}
              onClick={() => jump(target)}
              onKeyDown={(event) => {
                if (wide || event.key !== "Escape") return;
                setOpen(false);
                navigation.current?.querySelector("button")?.focus();
              }}
            >
              {target.title}
              {total && <span className="progression-section-count">{total}</span>}
            </Button>
          </li>
        );
      })}
    </ul>
  );

  return (
    <SectionNavigation value={register}>
      <div
        className="progression-list-layout"
        aria-busy={initial.opening || undefined}
        data-outline={Boolean(show && wide)}
        ref={layout}
      >
        {show &&
          (wide ? (
            <nav
              ref={navigation}
              className="progression-list-outline"
              aria-label="On this page"
            >
              <strong>On this page</strong>
              {directions}
              {links}
            </nav>
          ) : (
            !initial.opening &&
            compactSlot &&
            createPortal(
              <nav
                ref={navigation}
                className="progression-list-jump"
                aria-label="On this page"
                onBlur={({ currentTarget, relatedTarget }) => {
                  if (relatedTarget && !currentTarget.contains(relatedTarget)) {
                    setOpen(false);
                  }
                }}
              >
                <Popover
                  open={open}
                  onOpenChange={setOpen}
                  placement="bottomLeft"
                  trigger="click"
                  getPopupContainer={(trigger) =>
                    trigger.parentElement ?? document.body
                  }
                  content={
                    <div id={popoverId} className="progression-list-jump">
                      {links}
                    </div>
                  }
                >
                  <Button
                    size="small"
                    icon={<ChevronDown aria-hidden="true" size={14} />}
                    aria-expanded={open}
                    aria-controls={open ? popoverId : undefined}
                    onFocus={() => {
                      focusKey.current = "trigger";
                    }}
                    onBlur={(event) => {
                      if (event.relatedTarget?.isConnected)
                        focusKey.current = undefined;
                    }}
                    onKeyDown={(event) => {
                      if (open && event.key === "Escape") setOpen(false);
                    }}
                  >
                    On this page
                  </Button>
                </Popover>
                {directions}
              </nav>,
              compactSlot,
            )
          ))}
        <div className="progression-list-reading" ref={reading}>
          <FirstListPage value={initial.register}>
            <ListReads value={enqueue}>
              <RegisterCount value={registerCount}>
                <HeadingCounts value={headingTotals}>{children}</HeadingCounts>
              </RegisterCount>
            </ListReads>
          </FirstListPage>
        </div>
      </div>
    </SectionNavigation>
  );
}
