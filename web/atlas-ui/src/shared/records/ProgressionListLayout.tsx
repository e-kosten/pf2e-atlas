import { orderSections, type Section } from "./progressionSections";
import {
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
  type RefObject,
} from "react";
import { createPortal } from "react-dom";
import { Button, Popover } from "antd";
import { useQueryClient, type QueryKey } from "@tanstack/react-query";
import { ChevronDown } from "lucide-react";
import { progressionNeedsReload } from "./recordExploreQueries";
import { LoadingStatus, loadingFeedbackDelay } from "../ui/LoadingStatus";
import { FirstListPage, ListReads, createListReads } from "./progressionListReads";
import { ProgressionError } from "./ProgressionError";
import type { ProgressionViewState } from "./progressionVisit";
import type { ProgressionMode } from "../../app/progressionLocation";

export type ListTarget = { section: string; level?: string; explicit: boolean };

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
export function markListTarget(heading: HTMLElement | null) {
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
  if (!section) return;
  const value = heading
    .closest("section")
    ?.querySelector<HTMLElement>("[data-progression-feat-level]")
    ?.dataset.progressionFeatLevel;
  return {
    section,
    explicit: !!explicit,
    level:
      value && value !== "any"
        ? JSON.stringify([section, value === "unlisted" ? null : Number(value)])
        : undefined,
  };
}

export const ProgressionListControls = createContext<HTMLElement | null>(null);

type SectionTarget = { node: HTMLHeadingElement; title: string };
type RegisterSection = (target: SectionTarget) => () => void;
const SectionNavigation = createContext<RegisterSection | undefined>(undefined);

type Count = { section: string; count: number; partial: boolean };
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

// Each stream reports only its visible section. In particular, rank steps and
// excluded archetype offers never contribute to the dependent count.
export function ProgressionListCount({ section, count, partial }: Count) {
  const register = useContext(RegisterCount);
  useLayoutEffect(
    () => register?.({ section, count, partial }),
    [register, section, count, partial],
  );
  return null;
}

export function ProgressionListHeading({
  title,
  sectionKey,
  id,
  heading = "h2",
  headingRef,
  navigable = true,
}: {
  title: string;
  sectionKey?: string;
  id?: string;
  heading?: "h2" | "h3";
  headingRef?: RefObject<HTMLHeadingElement | null>;
  navigable?: boolean;
}) {
  const fallbackId = useId();
  const register = useContext(SectionNavigation);
  const captureHeading = useCallback(
    (node: HTMLHeadingElement | null) => {
      if (headingRef) headingRef.current = node;
      if (!node) return;
      const unregister = navigable ? register?.({ node, title }) : undefined;
      return () => {
        unregister?.();
        if (headingRef?.current === node) headingRef.current = null;
      };
    },
    [headingRef, navigable, register, title],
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
      {total && <span className="progression-section-count">{total}</span>}
    </Heading>
  );
}

export function ProgressionListSection({
  title,
  sectionKey,
  children,
  controls,
  heading = "h2",
  headingRef,
  navigable = true,
  className,
  pages,
}: {
  title: string;
  sectionKey?: string;
  children: ReactNode;
  controls?: ReactNode;
  heading?: "h2" | "h3";
  headingRef?: RefObject<HTMLHeadingElement | null>;
  navigable?: boolean;
  className?: string;
  pages?: string;
}) {
  const id = useId();
  const label = (
    <ProgressionListHeading
      title={title}
      sectionKey={sectionKey}
      id={id}
      heading={heading}
      headingRef={headingRef}
      navigable={navigable}
    />
  );
  return (
    <section aria-labelledby={id} className={className} data-progression-pages={pages}>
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

export function ProgressionSections({ parts }: { parts: readonly ListPart[] }) {
  const sections = new Map<string, ListPart[]>();
  for (const part of orderSections(parts)) {
    const peers = sections.get(part.key) ?? [];
    peers.push(part);
    sections.set(part.key, peers);
  }
  return [...sections].map(([key, peers]) => {
    const first = peers[0];
    if (peers.every((p) => p.navigable === false && p.body == null)) return null;
    if (first.standalone) return <Fragment key={key}>{first.body}</Fragment>;
    return (
      <ProgressionListSection
        key={key}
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
    );
  });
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

// Regrouping can insert headings or providers before the reader's row.
// Track the live occurrence in this List, including on engines without
// native scroll anchoring. A new scroll or focus always replaces the anchor.
function useListReadingPosition(reading: RefObject<HTMLDivElement | null>) {
  useLayoutEffect(() => {
    const body = reading.current;
    if (!body) return;
    const doc = body.ownerDocument;
    let anchor: { node: Element; pane: Element; offset: number } | undefined;
    const capture = (event?: Event) => {
      if (event?.type === "scroll" && !progressionScrollTarget(event)?.contains(body))
        return;
      const pane = progressionScroller(body);
      anchor = undefined;
      if (!pane || !pane.clientHeight) return;
      const { top, bottom } = progressionScrollBounds(pane);
      const focused = doc.activeElement;
      const visible = (node: Element) => {
        const rect = node.getBoundingClientRect();
        return rect.bottom > top && rect.top < bottom;
      };
      const node =
        focused && body.contains(focused) && visible(focused)
          ? focused
          : pane.scrollTop > 0 && body.querySelector(".progression-list-status")
            ? [...body.querySelectorAll("[data-progression-subject]")].find(visible)
            : undefined;
      if (node) anchor = { node, pane, offset: node.getBoundingClientRect().top - top };
    };
    const observer = new MutationObserver(() => {
      if (!anchor) return;
      const { node, pane, offset } = anchor;
      if (
        !node.isConnected ||
        !node.getClientRects().length ||
        progressionScroller(body) !== pane
      ) {
        anchor = undefined;
        return;
      }
      const delta =
        node.getBoundingClientRect().top - progressionScrollBounds(pane).top - offset;
      if (Math.abs(delta) > 1) pane.scrollTop += delta;
    });
    observer.observe(body, { childList: true, subtree: true, characterData: true });
    doc.addEventListener("scroll", capture, true);
    const clear = () => {
      anchor = undefined;
    };
    doc.addEventListener("pointerdown", clear, true);
    body.addEventListener("focusin", capture);
    return () => {
      observer.disconnect();
      doc.removeEventListener("scroll", capture, true);
      doc.removeEventListener("pointerdown", clear, true);
      body.removeEventListener("focusin", capture);
    };
  }, [reading]);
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
  useListReadingPosition(reading);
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
    const next = navigation.current?.querySelector<HTMLElement>(
      focused === "trigger" || !wide
        ? "button"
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
    target.node.scrollIntoView({ block: "start" });
    target.node.focus({ preventScroll: true });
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
  const links = show && (
    <ul>
      {ordered.map((target) => {
        const total = wide && totals.get(target.node.dataset.listSection ?? "");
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
              </nav>,
              compactSlot,
            )
          ))}
        <div className="progression-list-reading" ref={reading}>
          <FirstListPage value={initial.register}>
            <ListReads value={enqueue}>
              <RegisterCount value={registerCount}>
                <HeadingCounts value={show && wide ? undefined : totals}>
                  {children}
                </HeadingCounts>
              </RegisterCount>
            </ListReads>
          </FirstListPage>
        </div>
      </div>
    </SectionNavigation>
  );
}
