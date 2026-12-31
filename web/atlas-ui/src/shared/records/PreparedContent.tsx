import { useRouter } from "@tanstack/react-router";
import type { JournalPassageFocus } from "./journalPassage";
import { attachInlineAction, detachInlineAction } from "../ui/actions/InlineAction";
import {
  referenceExternalUrl,
  referenceRecordTarget,
} from "./recordReferenceDestination";
import { destinationHref, isPrimaryActivation } from "../../app/navigation";
import { recordDestination } from "../../app/destinations";
import { prepareReadingHtml } from "./PreparedHtml";
import { referenceDestination, useReferenceHelpNavigation } from "./ReferenceHelp";
import DOMPurify from "dompurify";
import { Alert, Typography } from "antd";
import { documentHeadings, markAuthoredHeadingDepth } from "./documentHeadings";
import "../../styles/ui/journal-reading.css";
import {
  useMemo,
  useContext,
  useEffectEvent,
  useLayoutEffect,
  useRef,
  useState,
  useCallback,
  type ReactPortal,
} from "react";
import { createPortal } from "react-dom";
import { CheckDetails } from "./CheckDetails";
import { EncounterContentCurrent } from "./encounterReading";
import { ContentRoll } from "../dice/ContentRoll";
import { ValueExplanation } from "../ui/ValueExplanation";
import type {
  InlineDamageLabelView,
  PreparedContentFieldView,
  PreparedFieldBodyView,
  PreparedReferenceView,
  RecordRelationshipView,
  RecordNavigationView,
} from "../../generated/atlas";
import {
  useSourceSectionSelection,
  type SourceContentLocation,
} from "./SourceSectionSelectionContext";
export type QuickReadBody = {
  detail: import("../../generated/atlas").RecordDetailView;
  onReference: RecordReferenceHandler;
  fallback: import("react").ReactNode;
};
export type GraphQuickRead = {
  generation: string;
  preview?: (props: QuickReadBody) => import("react").ReactNode;
  navigation: RecordNavigationView;
  target?: import("../../app/progressionLocation").ProgressionTarget;
  label: string;
  update: (
    state: "pending" | "presented" | "return" | "navigate",
    cancel?: () => void,
  ) => void;
};
export type RecordReferenceOrigin = (
  | { kind: "progression-list"; quickRead?: never }
  | { kind: "progression-graph"; quickRead?: GraphQuickRead }
) & {
  linkKey: string;
  rememberHandoff: () => void;
};
export type RecordReferenceHandler = (
  recordKey: string,
  anchor?: HTMLElement,
  navigation?: RecordNavigationView,
  landing?: RecordNavigationView,
  origin?: RecordReferenceOrigin,
) => void;
const NO_RELATIONSHIPS: RecordRelationshipView[] = [];
// Plain check/area text inside a reference remains part of that reference.
const ACTIVATION_MARKER = "[data-atlas-reference]";

type DamageLabelState = { authored: Node[]; current?: InlineDamageLabelView };

function showDamageLabel(
  marker: HTMLElement,
  labels: WeakMap<HTMLElement, DamageLabelState>,
  label: InlineDamageLabelView | undefined,
) {
  let state = labels.get(marker);
  if (!state) {
    state = { authored: Array.from(marker.childNodes) };
    labels.set(marker, state);
  }
  if (
    state.current?.before === label?.before &&
    state.current?.formula === label?.formula &&
    state.current?.after === label?.after
  )
    return;
  state.current = label;
  if (!label) {
    marker.replaceChildren(...state.authored);
    return;
  }
  const formula = marker.ownerDocument.createElement("span");
  formula.setAttribute("data-atlas-roll-formula", "");
  formula.textContent = label.formula;
  marker.replaceChildren(label.before, formula, label.after);
}

export function PreparedContent({
  content,
  relationships = NO_RELATIONSHIPS,
  onReference,
  documentNavigation = false,
  sectionLanding,
  passageFocus,
  omitTerminalReference,
}: {
  omitTerminalReference?: number;
  documentNavigation?: boolean;
  sectionLanding?: string;
  passageFocus?: JournalPassageFocus;
  content: PreparedContentFieldView;
  relationships?: RecordRelationshipView[];
  onReference: RecordReferenceHandler;
}) {
  const atlasRouter = useRouter();
  const references = useMemo(
    () =>
      relationships.filter(
        (reference) =>
          JSON.stringify(reference.source) === JSON.stringify(content.locator),
      ),
    [relationships, content.locator],
  );
  return (
    <PreparedContentBody
      body={content.body}
      sourceLocation={content.locator}
      sourceFingerprint={content.source_fingerprint}
      sectionRendering={content.section_rendering}
      ruleTagHelp={content.rule_tag_help}
      documentNavigation={
        documentNavigation
          ? {
              identity: JSON.stringify(content.locator),
              landing: sectionLanding,
              href: destinationHref(
                recordDestination({
                  recordKey: content.locator.record,
                  selection: {
                    record_key: content.locator.record,
                    embedded_path: content.locator.embedded_path,
                    spell_rank: undefined,
                    field: null,
                    passage: null,
                    source_fingerprint: content.source_fingerprint,
                  },
                }),
                atlasRouter,
              ),
            }
          : undefined
      }
      passageFocus={passageFocus}
      omitTerminalReference={omitTerminalReference}
      references={references}
      onReference={onReference}
    />
  );
}
export function PreparedContentBody({
  body,
  references,
  onReference,
  documentNavigation,
  sourceLocation,
  sectionRendering,
  ruleTagHelp,
  sourceFingerprint,
  passageFocus,
  omitTerminalReference,
}: {
  omitTerminalReference?: number;
  sourceLocation?: SourceContentLocation;
  sourceFingerprint?: string | null;
  passageFocus?: JournalPassageFocus;
  sectionRendering?: PreparedContentFieldView["section_rendering"];
  ruleTagHelp?: PreparedContentFieldView["rule_tag_help"];
  documentNavigation?: {
    identity: string;
    href: string;
    landing?: string;
  };
  body: PreparedFieldBodyView;
  references: (PreparedReferenceView | RecordRelationshipView)[];
  onReference: RecordReferenceHandler;
}) {
  const atlasRouter = useRouter();
  const encounterContentCurrent = useContext(EncounterContentCurrent);
  const sourceSelection = useSourceSectionSelection(sourceLocation, sourceFingerprint);
  const supportedVersion =
    sourceLocation && "trait_key" in sourceLocation
      ? "trait-definition-centroid/v1"
      : "structural-source-sections/v4";
  const focus = passageFocus?.navigation;
  const passage = focus?.passage;
  const verifiedPassage =
    focus &&
    passage?.kind === "html_section" &&
    documentNavigation &&
    sourceLocation &&
    "record" in sourceLocation &&
    focus.record_key === sourceLocation.record &&
    focus.field === sourceLocation.field &&
    focus.source_fingerprint === sourceFingerprint &&
    JSON.stringify(focus.embedded_path) ===
      JSON.stringify(sourceLocation.embedded_path) &&
    passage.selection_version === sectionRendering?.selection_version &&
    passage.prepared_html_sha256 === sectionRendering?.canonical_html_sha256
      ? passage
      : undefined;
  const sourceHtml =
    (sourceSelection || verifiedPassage) &&
    sectionRendering?.selection_version === supportedVersion
      ? sectionRendering.html
      : undefined;
  const container = useRef<HTMLDivElement>(null);
  const [interactionPortals, setInteractionPortals] = useState<ReactPortal[]>([]);
  const rollHosts = useRef(new Map<string, HTMLElement>());
  const plainCheckText = useRef(new WeakMap<HTMLElement, string>());
  const damageLabels = useRef(new WeakMap<HTMLElement, DamageLabelState>());
  const damageActions = useRef(
    new WeakMap<HTMLElement, { identity: string; host: HTMLElement }>(),
  );
  const parkedRollFocus = useRef<{ marker: HTMLElement; host?: HTMLElement } | null>(
    null,
  );
  const referenceHandler = useRef(onReference);
  useLayoutEffect(() => {
    referenceHandler.current = onReference;
  }, [onReference]);
  const openReference = useCallback<RecordReferenceHandler>(
    (...args) => referenceHandler.current(...args),
    [],
  );
  // Source and passage selection depend on the original paragraph topology.
  const omittedReference =
    sourceSelection || passageFocus ? undefined : omitTerminalReference;
  const readingHtml = useMemo(
    () =>
      sourceHtml !== undefined
        ? prepareReadingHtml(sourceHtml)
        : body.kind === "html"
          ? prepareReadingHtml(body.html, omittedReference)
          : "",
    [body, sourceHtml, omittedReference],
  );
  const documentIdentity = documentNavigation?.identity;
  const prepared = useMemo(
    () =>
      documentIdentity
        ? documentHeadings(readingHtml, documentIdentity)
        : { html: markAuthoredHeadingDepth(readingHtml), outline: [] },
    [readingHtml, documentIdentity],
  );
  const { html, outline } = prepared;
  const excludedSections = JSON.stringify(sourceSelection?.excluded ?? []);
  const selectedSections = JSON.stringify(sourceSelection?.selected ?? []);
  const sectionLanding = documentNavigation?.landing;
  const landedSection = useRef<string | null>(null);
  const handledPassage = useRef<string | null>(null);
  const focusKey = focus ? JSON.stringify(focus) : null;
  const onPassageReady = passageFocus?.onReady;
  const sectionOrdinal = verifiedPassage?.section_ordinal;
  useLayoutEffect(() => {
    if (!focusKey) {
      handledPassage.current = null;
      return;
    }
    if (handledPassage.current === focusKey) return;
    // The preview host's scroll ref and open state settle after child layout effects.
    const frame = requestAnimationFrame(() => {
      handledPassage.current = focusKey;
      const target =
        sectionOrdinal === undefined
          ? undefined
          : Array.from(
              container.current?.querySelectorAll<HTMLElement>(
                "[data-atlas-source-section]",
              ) ?? [],
            ).find(
              (element) =>
                element.dataset.atlasSourceSection === String(sectionOrdinal) &&
                !element.closest("[data-atlas-inclusion], .prepared-inclusion"),
            );
      if (onPassageReady) onPassageReady(target);
      else if (target) {
        target.tabIndex = -1;
        target.scrollIntoView({ block: "start" });
        target.focus({ preventScroll: true });
      }
    });
    return () => cancelAnimationFrame(frame);
  }, [focusKey, html, onPassageReady, sectionOrdinal]);
  useLayoutEffect(() => {
    if (!sectionLanding || landedSection.current === sectionLanding) return;
    const target = [
      ...(container.current?.querySelectorAll<HTMLElement>(".document-heading") ?? []),
    ].find((heading) => heading.id === sectionLanding);
    if (target) {
      landedSection.current = sectionLanding;
      target.scrollIntoView({ block: "start" });
      target.focus({ preventScroll: true });
    }
  }, [html, sectionLanding]);
  useLayoutEffect(() => {
    if (!container.current || !html) return;
    const tables = Array.from(container.current.querySelectorAll("table")).filter(
      (table) => !table.parentElement?.closest("table"),
    );
    const updateOverflow = () => {
      for (const table of tables) {
        const region = table.parentElement!;
        if (region.scrollWidth > region.clientWidth) {
          region.tabIndex = 0;
          region.setAttribute("role", "region");
          region.setAttribute(
            "aria-label",
            table.caption?.textContent?.trim() || "Reference table",
          );
        } else {
          region.removeAttribute("tabindex");
          region.removeAttribute("role");
          region.removeAttribute("aria-label");
        }
      }
    };
    const observer = new ResizeObserver(updateOverflow);
    for (const table of tables) {
      // Keep the authored nodes and reading position on unchanged-content updates.
      let region = table.parentElement!;
      if (!region.classList.contains("prepared-content__table-scroll")) {
        region = document.createElement("div");
        region.className = "prepared-content__table-scroll";
        table.replaceWith(region);
        region.append(table);
      }
      observer.observe(region);
      observer.observe(table);
    }
    updateOverflow();
    return () => observer.disconnect();
  }, [html]);
  const navigateHelp = useReferenceHelpNavigation();
  const openHelp = useEffectEvent(navigateHelp);
  useLayoutEffect(() => {
    if (!ruleTagHelp || !container.current) return;
    const items = container.current.querySelectorAll("ul[data-atlas-rule-tags] > li");
    const links: HTMLAnchorElement[] = [];
    for (const { ordinal, help } of ruleTagHelp) {
      const item = items.item(ordinal);
      if (
        !item ||
        item.querySelector(
          "a, button, [data-atlas-reference], [data-atlas-interaction]",
        )
      )
        continue;
      const link = document.createElement("a");
      link.className = "prepared-rule-tag-link";
      link.href = destinationHref(
        referenceDestination(help.destination, help.definition_key),
        atlasRouter,
      );
      link.append(...item.childNodes);
      item.append(link);
      link.onclick = (event) => {
        event.stopPropagation();
        if (!isPrimaryActivation(event)) return;
        event.preventDefault();
        openHelp(help, link);
      };
      links.push(link);
    }
    return () => {
      for (const link of links) {
        link.onclick = null;
        link.replaceWith(...link.childNodes);
      }
    };
  }, [html, ruleTagHelp, atlasRouter]);
  // Native links must exist before parent reading hosts restore a bookmark.
  useLayoutEffect(() => {
    if (body.kind !== "html") return;
    const markers = container.current?.querySelectorAll<HTMLElement>(
      "[data-atlas-reference],[data-atlas-interaction]",
    );
    const listeners: Array<() => void> = [];
    const portals: ReactPortal[] = [];
    const activeRolls = new Set<string>();
    markers?.forEach((originalMarker) => {
      let marker = originalMarker;
      const namespace = marker
        .closest("[data-atlas-inclusion]")
        ?.getAttribute("data-atlas-inclusion");
      const inclusion =
        namespace == null
          ? undefined
          : body.inclusions.find((entry) => entry.namespace === Number(namespace));
      const markerReferences =
        namespace == null ? references : (inclusion?.references ?? []);
      const markerControls =
        namespace == null ? body.controls : (inclusion?.controls ?? []);
      const ref = marker.getAttribute("data-atlas-reference");
      const fact =
        ref === null ? null : markerReferences.find((r) => r.ordinal === Number(ref));
      const control =
        ref === null
          ? markerControls.find(
              (c) =>
                c.ordinal === Number(marker.getAttribute("data-atlas-interaction")),
            )?.control
          : null;
      if (control?.kind === "check" || control?.kind === "template") {
        marker.removeAttribute("href");
        marker.removeAttribute("role");
        marker.removeAttribute("tabindex");
        if (control.kind === "check" && (control.details || control.inline_dc)) {
          const dc = control.inline_dc;
          const identity = `check:${namespace ?? "host"}:${marker.getAttribute("data-atlas-interaction")}`;
          activeRolls.add(identity);
          let host = rollHosts.current.get(identity);
          if (!host) {
            host = document.createElement("span");
            rollHosts.current.set(identity, host);
          }
          const previousText =
            host.parentElement === marker
              ? plainCheckText.current.get(host)
              : undefined;
          const authoredText = previousText ?? marker.textContent ?? "";
          const text = authoredText.trim();
          const useText = Boolean(
            text &&
            (previousText !== undefined || !marker.childElementCount) &&
            !marker.closest("a, [data-atlas-reference], button"),
          );
          const label =
            (encounterContentCurrent ? dc?.label : undefined) ?? (text || "Check");
          if (useText) {
            if (previousText === undefined) {
              plainCheckText.current.set(host, authoredText);
              host.className = "prepared-check-label";
              marker.replaceChildren(host);
            }
          } else {
            if (previousText !== undefined) host.replaceWith(previousText);
            plainCheckText.current.delete(host);
            host.className = "";
            const target = marker.closest<HTMLElement>("a[href], button") ?? marker;
            attachInlineAction(target, host);
          }
          portals.push(
            createPortal(
              <CheckDetails
                label={label}
                details={control.details}
                inlineDc={dc}
                current={encounterContentCurrent}
                iconOnly={!useText}
              />,
              host,
              identity,
            ),
          );
        }
        return;
      }
      if (fact?.self_action_reference) {
        marker.removeAttribute("href");
        marker.removeAttribute("role");
        marker.removeAttribute("tabindex");
        marker.removeAttribute("aria-disabled");
        marker.removeAttribute("title");
        return;
      }
      if (control?.kind === "damage" || control?.kind === "command") {
        const damage =
          control.kind === "damage" && encounterContentCurrent
            ? control.encounter_damage
            : undefined;
        const offer = control.roll;
        const literal = control.literal;
        const useRoll =
          offer && literal && (encounterContentCurrent || !offer.encounter);
        const reason = damage?.unavailable_reason;
        marker.removeAttribute("role");
        const ordinal = marker.getAttribute("data-atlas-interaction");
        const identity = `${namespace ?? "host"}:${ordinal}:${JSON.stringify(useRoll ? offer : reason)}`;
        // Keep focus in the reading while a revision-bound action is withdrawn.
        const previous = damageActions.current.get(marker);
        if (previous && previous.identity !== identity) {
          const doc = marker.ownerDocument;
          const focused = doc.activeElement;
          const dialogId = previous.host
            .querySelector("button[aria-controls]")
            ?.getAttribute("aria-controls");
          if (
            previous.host.contains(focused) ||
            (dialogId && doc.getElementById(dialogId)?.contains(focused))
          ) {
            marker.tabIndex = -1;
            marker.focus({ preventScroll: true });
            parkedRollFocus.current = { marker };
          }
          damageActions.current.delete(marker);
        }
        if (control.kind === "damage")
          showDamageLabel(marker, damageLabels.current, damage?.label ?? undefined);
        if (useRoll || reason) {
          activeRolls.add(identity);
          let host = rollHosts.current.get(identity);
          if (!host) {
            host = document.createElement("span");
            rollHosts.current.set(identity, host);
          }
          const formula = Array.from(
            marker.querySelectorAll<HTMLElement>("[data-atlas-roll-formula]"),
          ).find((node) => node.closest("[data-atlas-interaction]") === marker);
          const target = formula ?? marker;
          damageActions.current.set(marker, { identity, host });
          attachInlineAction(
            target.closest<HTMLElement>("a[href], button") ?? target,
            host,
          );
          portals.push(
            createPortal(
              reason ? (
                <ValueExplanation
                  iconOnly
                  label="Encounter formula unavailable"
                  content={reason}
                >
                  {null}
                </ValueExplanation>
              ) : useRoll ? (
                <ContentRoll offer={offer} presentation={literal} />
              ) : null,
              host,
              identity,
            ),
          );
          if (parkedRollFocus.current?.marker === marker)
            parkedRollFocus.current.host = host;
        }
        return;
      }
      const url = referenceExternalUrl(fact?.destination);
      if (
        url &&
        marker.tagName === "A" &&
        DOMPurify.isValidAttribute("a", "href", url)
      ) {
        marker.setAttribute("href", url);
        marker.removeAttribute("role");
        marker.removeAttribute("tabindex");
        return;
      }
      const authoredTarget = referenceRecordTarget(fact?.destination);
      if (!authoredTarget) {
        marker.removeAttribute("href");
        marker.removeAttribute("role");
        marker.removeAttribute("tabindex");
        if (ref !== null) {
          marker.setAttribute("aria-disabled", "true");
          marker.setAttribute("title", "Reference unavailable");
        }
        return;
      }
      const readingTarget = fact?.contextual_target ?? authoredTarget;
      if (readingTarget) {
        if (
          fact?.contextual_target &&
          (fact.contextual_target.record_key !== authoredTarget.record_key ||
            JSON.stringify(fact.contextual_target.embedded_path) !==
              JSON.stringify(authoredTarget.embedded_path))
        )
          marker.setAttribute("title", "Spell from this item");
        marker.removeAttribute("aria-disabled");
        if (marker.tagName !== "A") {
          const link = document.createElement("a");
          for (const attribute of marker.attributes)
            link.setAttribute(attribute.name, attribute.value);
          link.append(...marker.childNodes);
          marker.replaceWith(link);
          marker = link;
        }
        marker.setAttribute(
          "href",
          destinationHref(
            recordDestination({
              recordKey: readingTarget.record_key,
              selection: readingTarget,
            }),
            atlasRouter,
          ),
        );
        marker.removeAttribute("role");
      }
      marker.tabIndex = 0;
      const ownsEvent = (e: Event) => {
        const target = e.target as Element;
        if (target.closest("button")) return false;
        const link = target.closest("a[href]");
        return (
          target.closest(ACTIVATION_MARKER) === marker &&
          (!link || link === marker || !marker.contains(link))
        );
      };
      const activate = (e: Event) => {
        if (!ownsEvent(e)) return;
        const marker = (e.target as Element).closest(ACTIVATION_MARKER);
        if (!marker || !container.current?.contains(marker)) return;
        if (e instanceof MouseEvent && !isPrimaryActivation(e)) return;
        e.preventDefault();
        const reference = marker.getAttribute("data-atlas-reference");
        if (reference !== null) {
          const ordinal = Number(reference);
          const fact = markerReferences.find((r) => r.ordinal === ordinal);
          const authored = referenceRecordTarget(fact?.destination);
          if (!authored) return;
          const target = fact?.contextual_target ?? authored;
          openReference(target.record_key, marker as HTMLElement, target);
          return;
        }
      };
      const keyboard = (e: KeyboardEvent) => {
        if (!ownsEvent(e)) return;
        if ((e.key === "Enter" || e.key === " ") && isPrimaryActivation(e)) {
          e.preventDefault();
          marker.click();
        }
      };
      marker.addEventListener("click", activate);
      marker.addEventListener("keydown", keyboard);
      listeners.push(() => {
        marker.removeEventListener("click", activate);
        marker.removeEventListener("keydown", keyboard);
      });
    });
    for (const [identity, host] of rollHosts.current) {
      if (!activeRolls.has(identity)) {
        const authoredText = plainCheckText.current.get(host);
        if (authoredText === undefined) detachInlineAction(host);
        else host.replaceWith(authoredText);
        rollHosts.current.delete(identity);
      }
    }
    setInteractionPortals(portals);
    return () => listeners.forEach((remove) => remove());
  }, [body, references, openReference, html, encounterContentCurrent, atlasRouter]);
  useLayoutEffect(() => {
    const parked = parkedRollFocus.current;
    if (!parked) return;
    if (parked.marker.ownerDocument.activeElement === parked.marker) {
      const button = parked.host?.querySelector("button");
      if (!button) return;
      button.focus({ preventScroll: true });
    }
    parked.marker.removeAttribute("tabindex");
    parkedRollFocus.current = null;
  }, [interactionPortals]);
  useLayoutEffect(() => {
    if (sourceHtml === undefined) return;
    const excluded = new Set<number>(JSON.parse(excludedSections));
    const selected = new Set<number>(JSON.parse(selectedSections));
    container.current
      ?.querySelectorAll<HTMLElement>("[data-atlas-source-section]")
      .forEach((section) => {
        const ownSection = !section.closest(
          ".prepared-inclusion, .prepared-inclusion-unavailable",
        );
        const ordinal = Number(section.dataset.atlasSourceSection);
        section.classList.toggle(
          "source-section-excluded",
          ownSection && excluded.has(ordinal),
        );
        section.classList.toggle(
          "source-section-selected",
          ownSection && selected.has(ordinal),
        );
      });
  }, [html, sourceHtml, excludedSections, selectedSections, references]);
  if (body.kind === "unavailable")
    return (
      <Alert
        type="info"
        title={"Content unavailable: " + body.state.replace(/_/g, " ")}
      />
    );
  if (body.kind === "bounded")
    return (
      <Alert type="info" title="Content reading limit" description={body.reason} />
    );
  if (body.kind === "plain" && sourceHtml === undefined)
    return (
      <p className={documentNavigation ? "prose prose--narrative" : "prose"}>
        {body.text}
      </p>
    );
  const reading = (
    <>
      {outline.length > 0 && (
        <nav className="document-outline" aria-label="On this page">
          <strong>On this page</strong>
          <ul>
            {outline.map((section) => (
              <li key={section.id}>
                <Typography.Link
                  href={`${documentNavigation!.href}#${encodeURIComponent(section.id)}`}
                  onClick={(event) => {
                    if (!isPrimaryActivation(event)) return;
                    event.preventDefault();
                    const heading = [
                      ...(container.current?.querySelectorAll<HTMLElement>(
                        ".document-heading",
                      ) ?? []),
                    ].find((heading) => heading.id === section.id);
                    heading?.scrollIntoView({ block: "start" });
                    heading?.focus({ preventScroll: true });
                  }}
                >
                  {section.label}
                </Typography.Link>
              </li>
            ))}
          </ul>
        </nav>
      )}
      <div
        ref={container}
        className={
          sourceHtml === undefined
            ? "prepared-content"
            : "prepared-content prepared-content--source"
        }
        dangerouslySetInnerHTML={{ __html: html }}
      />
    </>
  );
  return (
    <>
      {interactionPortals}
      {documentNavigation ? (
        <div
          className={`document-reading${outline.length ? " document-reading--outlined" : ""}`}
        >
          {reading}
        </div>
      ) : (
        reading
      )}
    </>
  );
}
