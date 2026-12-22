import { progressionScroller } from "./progressionScroller";
import {
  createContext,
  useCallback,
  useContext,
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
import { ProgressionError } from "./ProgressionError";

export type ListTarget = { section: string; level?: string };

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
  const top = scroller?.getBoundingClientRect().top ?? 0;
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
// Each pager reports only its visible section. In particular, rank steps and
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
  return (
    <Heading
      data-list-section={sectionKey}
      id={id ?? fallbackId}
      ref={captureHeading}
      tabIndex={-1}
    >
      {title}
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

export function ProgressionListContinuation({
  error,
  errorTitle,
  retry,
  onReload,
  reloadLabel,
  more,
}: {
  error: unknown;
  errorTitle?: string;
  retry: () => void;
  onReload?: () => void;
  reloadLabel?: string;
  more?: { label: string; loading: boolean; activate: () => void };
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
      {error == null && more && (
        <Button
          className="record-progression__more"
          aria-label={more.label}
          aria-busy={more.loading}
          size="small"
          loading={more.loading}
          onClick={more.activate}
        >
          {more.label}
        </Button>
      )}
    </>
  );
}

export function ProgressionListLayout({
  children,
  queryKey,
}: {
  children: ReactNode;
  queryKey: QueryKey;
}) {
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
  const navigation = useRef<HTMLElement>(null);
  const focusKey = useRef<string | undefined>(undefined);
  const popoverId = useId();
  const [counts, setCounts] = useState<Count[]>([]);
  const registerCount = useCallback((value: Count) => {
    setCounts((current) => [...current, value]);
    return () => setCounts((current) => current.filter((item) => item !== value));
  }, []);
  const [targets, setTargets] = useState<SectionTarget[]>([]);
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
        (layout.current?.parentElement?.clientWidth ?? pane.clientWidth) >=
          64 * rootSize && space >= 22 * rootSize;
      setWide(nextWide);
      if (nextWide) setOpen(false);
      const bottomInset = parseFloat(getComputedStyle(pane).paddingBlockEnd);
      layout.current?.style.setProperty(
        "--progression-outline-space",
        `${Math.max(0, pane.clientHeight - bottomInset)}px`,
      );
      if (!retaining || admitted === undefined) {
        // A long collapsed section still needs navigation. Reserve the same
        // outline before opening it so neither the header nor the text shifts.
        const nextAdmitted =
          targets.length > 1 &&
          (body.offsetHeight > space + 24 ||
            !!body.querySelector("[data-access-fold]"));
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
    if (layout.current?.parentElement) observer.observe(layout.current.parentElement);
    return () => observer.disconnect();
  }, [admitted, compactSlot, retaining, targets.length]);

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
  }

  const summary = ordered.flatMap((target) => {
    const parts = counts.filter(
      ({ section }) => section === target.node.dataset.listSection,
    );
    const total = parts.reduce((sum, item) => sum + item.count, 0);
    return total
      ? [{ target, total, partial: parts.some((item) => item.partial) }]
      : [];
  });
  const show = admitted && ordered.length > 0;
  const links = show && (
    <ul>
      {ordered.map((target) => (
        <li key={target.node.id}>
          <Button
            type="link"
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
          </Button>
        </li>
      ))}
    </ul>
  );

  return (
    <SectionNavigation value={register}>
      <div
        className="progression-list-layout"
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
          {summary.some(({ total, partial }) => total > 8 || partial) && (
            <nav className="progression-counts" aria-label="Progression summary">
              {summary.map(({ target, total, partial }) => (
                <Button key={target.node.id} type="link" onClick={() => jump(target)}>
                  {target.title} {total}
                  {partial ? " loaded" : ""}
                </Button>
              ))}
            </nav>
          )}
          <RegisterCount value={registerCount}>{children}</RegisterCount>
        </div>
      </div>
    </SectionNavigation>
  );
}
