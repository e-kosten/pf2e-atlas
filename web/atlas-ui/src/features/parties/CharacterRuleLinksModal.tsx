import { useRouter } from "@tanstack/react-router";
import { literalInputProps } from "../../shared/ui/forms/literalInputProps";
import { useContextualBack } from "../../app/contextualBack";
import type { CharacterAbilityView } from "../../app/routeSearch";
import { readingView, type RecordExploreTab } from "../../app/urlState";
import { Button, Dropdown, Input, List, Space, Typography } from "antd";
import { Ellipsis } from "lucide-react";
import {
  useEffect,
  useEffectEvent,
  useId,
  useImperativeHandle,
  useCallback,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
  type Ref,
  type RefObject,
} from "react";
import type {
  PcAbilitySelection,
  PcAbilityView,
  PcReferenceView,
} from "../../generated/atlas";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import type { RuleLinkTarget } from "../../shared/characters/CharacterSheetParts";
import { AtlasModal } from "../../shared/ui/overlays/AtlasModal";
import { restoreOverlayFocus } from "../../shared/ui/overlays/restoreOverlayFocus";
import { isArtifactGenerationChanged } from "../../shared/queries/referenceQueries";
import { BrowseReader } from "../../shared/records/BrowseReader";
import { BrowsePaneHeader } from "../../shared/records/BrowsePaneHeader";
import {
  hasReferenceSelectionStatus,
  ReferenceSelectionStatus,
} from "../../shared/records/ReferenceSelectionStatus";
import { usePreparedReferenceSelection } from "../../shared/records/usePreparedReferenceSelection";
import {
  useReferenceReading,
  rootNavigation,
} from "../../shared/records/useReferenceReading";
import { AbilityRulePicker } from "./AbilityRulePicker";

type AbilityView = Exclude<CharacterAbilityView, { kind: "links" }>;
export type AbilityNavigation = {
  view: CharacterAbilityView | null;
  canReturnToReview: boolean;
  open: (view: CharacterAbilityView) => void;
  back: () => void;
  close: () => void;
};

type AbilityDocument = Pick<PcReferenceView, "sections" | "imported">;
type AbilityFrame = {
  view: CharacterAbilityView;
  originIndex?: number;
  reviewIndex?: number;
  explore?: {
    identity: string;
    tab?: RecordExploreTab;
    visit?: string;
    owner?: string;
    inner?: boolean;
    bookmark?: import("../../shared/records/embeddedProgressionVisit").EmbeddedBookmark;
    readIndex?: number;
  };
};
export type RuleLinksModalHandle = {
  review: (opener: HTMLElement) => void;
  find: (target: RuleLinkTarget) => void;
  retire: () => void;
  retainsDraft: import("../../app/contextualBack").DraftTraversal;
};

export function hasImportedRuleLinks(doc?: AbilityDocument | null) {
  return Boolean(doc?.sections.some((section) => section.abilities.length));
}

export const reviewRuleLinksLabel = "Review imported rule links";

export type AbilityLinkChange = {
  abilityKey: string;
  selection: PcAbilitySelection;
  recordTitle?: string;
};
type AbilityLinkMutation = {
  error: Error | null;
  isPending: boolean;
  reset: () => void;
  mutate: (input: AbilityLinkChange, options: { onSuccess: () => void }) => void;
};

const abilityLabel = (ability: PcAbilityView) =>
  ability.choice ? `${ability.label} (${ability.choice})` : ability.label;

export function CharacterRuleLinksModal({
  doc,
  link,
  linkErrorAction,
  blocked = false,
  review = false,
  navigation,
  active = true,
  generation,
  revision,
  onReviewImport,
  ref,
  fallbackFocus,
}: {
  doc?: AbilityDocument | null;
  link: AbilityLinkMutation;
  linkErrorAction?: ReactNode;
  blocked?: boolean;
  review?: boolean;
  navigation?: AbilityNavigation;
  active?: boolean;
  generation?: string;
  revision?: number;
  onReviewImport?: () => void;
  ref?: Ref<RuleLinksModalHandle>;
  fallbackFocus: RefObject<HTMLElement | null>;
}) {
  const titleId = useId();
  const [filter, setFilter] = useState("");
  const [localFrame, setLocalFrame] = useState<AbilityFrame | null>(null);
  const currentFrame = useRef(localFrame);
  function showFrame(frame: AbilityFrame | null) {
    currentFrame.current = frame;
    setLocalFrame(frame);
  }
  const requestedView = navigation ? navigation.view : (localFrame?.view ?? null);
  const modalOpen = active && requestedView !== null;
  const history = useRouter({ warn: false })?.history;
  const task = requestedView?.kind === "links" ? null : requestedView;
  const sections = doc?.sections;
  const abilities = useMemo(
    () => sections?.flatMap((section) => section.abilities) ?? [],
    [sections],
  );
  const selected = abilities.find(
    (ability) => ability.ability_key === task?.abilityKey,
  );
  const view = selected ? task : null;
  const finding = view?.kind === "find";
  const canReturnToReview =
    navigation?.canReturnToReview ?? localFrame?.reviewIndex !== undefined;
  const recordKey =
    view?.kind === "read" && selected?.record_title ? selected.record_key : undefined;
  const reading = useReferenceReading(
    null,
    modalOpen && Boolean(recordKey),
    0,
    generation,
  );
  const selection = usePreparedReferenceSelection(
    reading,
    modalOpen && !finding,
    JSON.stringify([requestedView, revision]),
    generation ?? null,
  );
  const abilityHistory = useContextualBack(
    (next: AbilityFrame | null) => {
      selection.cancel();
      link.reset();
      showFrame(next);
    },
    () => currentFrame.current,
  );
  const nestedHistory = useRef<RuleLinksModalHandle["retainsDraft"]>(undefined);
  const registerNested = useCallback(
    (owns: NonNullable<RuleLinksModalHandle["retainsDraft"]>) => {
      nestedHistory.current = owns;
      return () => {
        if (nestedHistory.current === owns) nestedHistory.current = undefined;
      };
    },
    [],
  );
  const retireHistory = abilityHistory.retire;
  useLayoutEffect(
    () => () => {
      retireHistory(false);
    },
    [retireHistory],
  );
  const detail = reading.detail;
  const exploreIdentity =
    review && view?.kind === "read" && recordKey === detail?.record.record_key && detail
      ? JSON.stringify([view.abilityKey, detail.artifact_generation, detail.selected])
      : undefined;
  const explore = localFrame?.explore;
  const exploring = Boolean(explore && explore.identity === exploreIdentity);
  const selectRecord = reading.select;
  const abilityRows = useRef(new Map<string, HTMLElement>());
  const abilityFilter = useRef<React.ComponentRef<typeof Input>>(null);
  const root = useRef<HTMLDivElement>(null);
  const sheetOpener = useRef<{ opener: HTMLElement; anchorId?: string }>(null);
  const opener = useRef<HTMLElement | null>(null);
  const linkedAbility = useRef<string | null>(null);
  const previousView = useRef<AbilityView | null>(null);
  const [completedLink, setCompletedLink] = useState<string>();
  const completingLink = link.isPending || completedLink !== undefined;
  const busy = blocked || completingLink;
  const returningAfterLink = useRef(false);
  useLayoutEffect(() => {
    returningAfterLink.current = false;
    if (!modalOpen || !completingLink) return;
    return history?.block({
      blockerFn: () => !returningAfterLink.current,
      enableBeforeUnload: false,
    });
  }, [history, completingLink, modalOpen]);
  const reviewChangedGeneration =
    onReviewImport && isArtifactGenerationChanged(selection.current?.error);

  useLayoutEffect(() => {
    selectRecord(recordKey ? { navigation: rootNavigation(recordKey) } : null);
  }, [recordKey, selectRecord, view?.abilityKey]);

  useLayoutEffect(() => {
    if (view) {
      previousView.current = view;
      return;
    }
    const previous = previousView.current;
    if (!previous || !modalOpen) return;
    const frame = requestAnimationFrame(() => {
      const linkedKey = linkedAbility.current;
      const previousRow = abilityRows.current.get(previous.abilityKey);
      const target = linkedKey
        ? abilityRows.current
            .get(linkedKey)
            ?.querySelector<HTMLElement>(".character-ability-link")
        : opener.current?.isConnected
          ? opener.current
          : previousRow?.querySelector<HTMLElement>("button");
      // A successful link write can close the task before the updated row commits.
      // Leave the focus return pending until the linked ability is rendered.
      if (
        linkedKey &&
        !target &&
        abilities.some(
          (ability) => ability.ability_key === linkedKey && !ability.record_title,
        )
      )
        return;
      previousView.current = null;
      linkedAbility.current = null;
      if (target) target.focus({ preventScroll: true });
      else abilityFilter.current?.focus({ preventScroll: true });
      opener.current = null;
    });
    return () => cancelAnimationFrame(frame);
  }, [abilities, view, modalOpen]);

  function open(next: CharacterAbilityView, anchor?: HTMLElement | null) {
    if (!view && anchor) opener.current = anchor;
    if (navigation) navigation.open(next);
    else {
      // A prepared selection can settle after the reader entered Explore.
      const previous = currentFrame.current;
      const frame = {
        view: next,
        originIndex: previous?.originIndex ?? history?.location.state.__TSR_index,
        reviewIndex:
          previous?.view.kind === "links"
            ? history?.location.state.__TSR_index
            : previous?.reviewIndex,
      };
      if (!previous || previous.view.kind === "links" || previous.explore)
        abilityHistory.enter(previous, frame);
      else abilityHistory.replaceFrame(frame);
      showFrame(frame);
    }
  }

  function closeTask() {
    selection.cancel();
    link.reset();
    if (navigation) navigation.back();
    else if (!abilityHistory.returnToPrevious())
      showFrame(
        canReturnToReview
          ? { view: { kind: "links" }, originIndex: localFrame?.originIndex }
          : null,
      );
  }

  function returnFromReader() {
    if (navigation || localFrame?.reviewIndex === undefined) return closeTask();
    if (abilityHistory.returnToIndex(localFrame.reviewIndex)) return;
    // The link review may have aged out of the bounded history.
    selection.cancel();
    link.reset();
    const frame: AbilityFrame = {
      view: { kind: "links" },
      originIndex: localFrame.originIndex,
    };
    abilityHistory.replaceFrame(frame);
    showFrame(frame);
  }

  function closeModal() {
    selection.cancel();
    link.reset();
    if (navigation) navigation.close();
    else if (!abilityHistory.returnToIndex(localFrame?.originIndex)) {
      abilityHistory.retire(false);
      showFrame(null);
    }
  }

  useImperativeHandle(ref, () => ({
    retainsDraft(from, to) {
      return !!(
        review &&
        active &&
        !busy &&
        !reviewChangedGeneration &&
        (abilityHistory.ownsTraversal(from, to) ||
          (modalOpen && view?.kind === "read" && nestedHistory.current?.(from, to)))
      );
    },
    review(opener) {
      sheetOpener.current = { opener };
      open({ kind: "links" });
    },
    find(target) {
      sheetOpener.current = target;
      open({ kind: "find", abilityKey: target.abilityKey });
    },
    retire() {
      selection.cancel();
      showFrame(null);
      abilityHistory.retire(false);
    },
  }));

  function readDocument() {
    if (!exploring || !localFrame) return;
    if (explore && abilityHistory.returnToIndex(explore.readIndex)) return;
    const frame = { ...localFrame, explore: undefined };
    abilityHistory.replaceFrame(frame);
    showFrame(frame);
  }

  function setExploreMode(mode: "read" | "explore", tab?: RecordExploreTab) {
    if (currentFrame.current !== localFrame) return;
    if (mode === "read") {
      readDocument();
    } else if (modalOpen && localFrame && exploreIdentity && !exploring) {
      const visit = crypto.randomUUID();
      const frame = {
        ...localFrame,
        explore: {
          identity: exploreIdentity,
          tab,
          readIndex: history?.location.state.__TSR_index,
          visit,
          owner: visit,
        },
      };
      abilityHistory.enter(localFrame, frame);
      showFrame(frame);
    }
  }

  function setExploreTab(tab: string) {
    if (!localFrame || !explore || !exploring) return;
    const frame = {
      ...localFrame,
      explore: { ...explore, tab: readingView({ record_tab: tab }).tab },
    };
    abilityHistory.replaceFrame(frame);
    showFrame(frame);
  }

  function startSearch(ability: PcAbilityView, anchor?: HTMLElement | null) {
    selection.cancel();
    link.reset();
    open({ kind: "find", abilityKey: ability.ability_key }, anchor);
  }

  function submitLink(
    abilityKey: string,
    candidate: PcAbilitySelection,
    recordTitle?: string,
  ) {
    link.mutate(
      { abilityKey, selection: candidate, recordTitle },
      {
        onSuccess: () => setCompletedLink(abilityKey),
      },
    );
  }

  const finishLink = useEffectEvent((abilityKey: string) => {
    setCompletedLink(undefined);
    if (view?.kind !== "find" || view.abilityKey !== abilityKey) return;
    linkedAbility.current = abilityKey;
    returningAfterLink.current = true;
    returnFromReader();
  });
  useEffect(() => {
    if (link.isPending || !completedLink) return;
    const frame = requestAnimationFrame(() => finishLink(completedLink));
    return () => cancelAnimationFrame(frame);
  }, [completedLink, link.isPending]);

  const term = filter.trim().toLocaleLowerCase();
  const visible = (sections ?? []).flatMap((section) => {
    const matches = section.abilities.filter((ability) =>
      [abilityLabel(ability), ability.record_title].some((label) =>
        label?.toLocaleLowerCase().includes(term),
      ),
    );
    return matches.length ? [{ ...section, abilities: matches }] : [];
  });

  const content = (
    <div ref={root} className="pc-ability-browser">
      {link.error && (
        <ErrorNotice
          error={link.error}
          title={
            review
              ? "Review the import again to link this rule"
              : "Could not save rule link"
          }
          action={linkErrorAction}
        />
      )}
      {task && (!view || (view.kind === "read" && !recordKey)) && doc && (
        <ErrorNotice
          title="Ability reference unavailable"
          error={new Error("Ability reference unavailable")}
          action={<Button onClick={closeTask}>Dismiss</Button>}
        />
      )}
      <div className="pc-ability-browser__list" hidden={finding}>
        <BrowseReader
          exploreLocation={
            review
              ? {
                  contextual: {
                    active: modalOpen && view?.kind === "read",
                    abilityKey: view?.abilityKey,
                    visit: exploring ? explore?.visit : undefined,
                    owner: exploring ? explore?.owner : undefined,
                    inner: explore?.inner,
                    bookmark: exploring ? explore?.bookmark : undefined,
                    registerNested,
                    push(visit, bookmark, replace) {
                      if (
                        !exploring ||
                        !localFrame ||
                        !explore ||
                        currentFrame.current !== localFrame
                      )
                        return;
                      const next = {
                        ...localFrame,
                        explore: { ...explore, visit, bookmark, inner: true },
                      };
                      if (replace) abilityHistory.replaceFrame(next);
                      else abilityHistory.enter(localFrame, next);
                      showFrame(next);
                    },
                  },
                  mode: exploring ? "explore" : "read",
                  tab: exploring ? explore?.tab : undefined,
                  progressionGraph: undefined,
                  setMode: setExploreMode,
                  setTab: setExploreTab,
                  resetUnavailableVersions: readDocument,
                }
              : undefined
          }
          resultsLabel="PC abilities"
          resultsIdentity={filter}
          resultsLoading={false}
          selectedRecordKey={recordKey ?? null}
          reading={reading}
          fullWidthUntilSelection
          observeWidth
          returnLabel="Back to abilities"
          manageReaderHistory={false}
          onReaderClose={returnFromReader}
          onClearSelection={returnFromReader}
          renderResultsPaneHeader={() => (
            <BrowsePaneHeader className="reference-browser__toolbar">
              <Space orientation="vertical" size="small" style={{ width: "100%" }}>
                {doc?.imported && (
                  <>
                    <Input
                      {...literalInputProps}
                      aria-label="Find an ability"
                      ref={abilityFilter}
                      placeholder="Find an ability"
                      value={filter}
                      onChange={(event) => setFilter(event.target.value)}
                      allowClear
                    />
                    <nav
                      className="character-reference__sections"
                      aria-label="Ability sections"
                    >
                      {visible.map((section) => {
                        const id = `${titleId}-${section.kind}`;
                        return (
                          <a
                            key={section.kind}
                            href={`#${id}`}
                            onClick={(event) => {
                              event.preventDefault();
                              const target = root.current?.querySelector<HTMLElement>(
                                `[id="${id}"]`,
                              );
                              const controls = event.currentTarget.closest(
                                ".reference-results__controls",
                              );
                              const scroller = target?.closest(
                                ".reference-results__scroll",
                              );
                              if (
                                target &&
                                scroller &&
                                controls &&
                                getComputedStyle(controls).position === "sticky"
                              ) {
                                scroller.scrollTop +=
                                  target.getBoundingClientRect().top -
                                  controls.getBoundingClientRect().bottom;
                              } else {
                                target?.scrollIntoView({ block: "start" });
                              }
                            }}
                          >
                            {section.label}
                          </a>
                        );
                      })}
                    </nav>
                  </>
                )}
              </Space>
            </BrowsePaneHeader>
          )}
        >
          <div className="pc-ability-browser__rows">
            {doc?.imported ? (
              <>
                {visible.map((section) => (
                  <section
                    key={section.kind}
                    id={`${titleId}-${section.kind}`}
                    className="character-ability-section"
                  >
                    <h3>
                      {section.label} <span>{section.abilities.length}</span>
                    </h3>
                    <List
                      size="small"
                      dataSource={section.abilities}
                      renderItem={(ability) => {
                        const label = abilityLabel(ability);
                        const reviewAction = review
                          ? ability.record_title
                            ? "Change link"
                            : "Link rule"
                          : undefined;
                        const canUseAutomatic =
                          ability.manual && ability.automatic_match_available;
                        const preparing =
                          selection.current?.request.navigation.record_key ===
                            ability.record_key &&
                          selection.current?.name === label &&
                          hasReferenceSelectionStatus(selection.current);
                        return (
                          <List.Item key={ability.ability_key}>
                            <div
                              className="character-ability-row"
                              ref={(node) => {
                                if (node)
                                  abilityRows.current.set(ability.ability_key, node);
                                else abilityRows.current.delete(ability.ability_key);
                              }}
                            >
                              <div>
                                {ability.record_key && ability.record_title ? (
                                  <Button
                                    type="link"
                                    className="character-ability-link"
                                    aria-current={
                                      view?.kind === "read" &&
                                      view.abilityKey === ability.ability_key
                                        ? "true"
                                        : undefined
                                    }
                                    style={{
                                      paddingInline: 0,
                                      whiteSpace: "normal",
                                      height: "auto",
                                      textAlign: "start",
                                    }}
                                    data-record-key={ability.record_key}
                                    onClick={(event) => {
                                      const anchor = event.currentTarget;
                                      void selection.select({
                                        request: {
                                          navigation: rootNavigation(
                                            ability.record_key!,
                                          ),
                                        },
                                        name: label,
                                        generation: generation ?? null,
                                        commit: () =>
                                          open(
                                            {
                                              kind: "read",
                                              abilityKey: ability.ability_key,
                                            },
                                            anchor,
                                          ),
                                      });
                                    }}
                                  >
                                    {label}
                                  </Button>
                                ) : (
                                  <>
                                    <Typography.Text>{label}</Typography.Text>
                                    {review && (
                                      <span className="character-secondary">
                                        {ability.record_key
                                          ? "Reference unavailable"
                                          : ability.ambiguous
                                            ? "Multiple matches"
                                            : "No automatic match"}
                                      </span>
                                    )}
                                  </>
                                )}
                                {ability.record_title &&
                                  ability.record_title.trim().toLocaleLowerCase() !==
                                    ability.label.trim().toLocaleLowerCase() && (
                                    <span className="character-secondary">
                                      {ability.record_title}
                                    </span>
                                  )}
                              </div>
                              {preparing ? (
                                <ReferenceSelectionStatus
                                  selection={selection}
                                  generationChangedAction={
                                    reviewChangedGeneration
                                      ? {
                                          label: "Review latest changes",
                                          message: "Reference collection changed",
                                        }
                                      : undefined
                                  }
                                  onRetry={
                                    reviewChangedGeneration
                                      ? () => {
                                          selection.cancel();
                                          onReviewImport();
                                        }
                                      : undefined
                                  }
                                />
                              ) : (
                                <Space wrap>
                                  {!review &&
                                  ability.record_key &&
                                  ability.record_title ? (
                                    <Dropdown
                                      trigger={["click"]}
                                      menu={{
                                        items: [
                                          { key: "change", label: "Change link" },
                                          ...(canUseAutomatic
                                            ? [
                                                {
                                                  key: "automatic",
                                                  label: "Use automatic match",
                                                },
                                              ]
                                            : []),
                                        ],
                                        onClick: ({ key }) => {
                                          if (key === "change")
                                            startSearch(
                                              ability,
                                              abilityRows.current
                                                .get(ability.ability_key)
                                                ?.querySelector<HTMLElement>(
                                                  ".character-link-options",
                                                ),
                                            );
                                          else
                                            submitLink(ability.ability_key, {
                                              kind: "automatic",
                                            });
                                        },
                                      }}
                                    >
                                      <Button
                                        size="small"
                                        className="character-link-options"
                                        aria-label={`Link options for ${label}`}
                                        type="text"
                                        icon={<Ellipsis size={16} aria-hidden="true" />}
                                        disabled={busy}
                                      ></Button>
                                    </Dropdown>
                                  ) : (
                                    <>
                                      <Button
                                        size="small"
                                        disabled={review ? busy : link.isPending}
                                        aria-label={`${reviewAction ?? "Search"} for ${label}`}
                                        onClick={(event) =>
                                          startSearch(ability, event.currentTarget)
                                        }
                                      >
                                        {reviewAction ??
                                          (ability.record_key
                                            ? "Find replacement"
                                            : "Find rule")}
                                        {reviewAction === "Link rule" && "…"}
                                      </Button>
                                      {!review && canUseAutomatic && (
                                        <Button
                                          size="small"
                                          disabled={busy}
                                          onClick={() =>
                                            submitLink(ability.ability_key, {
                                              kind: "automatic",
                                            })
                                          }
                                        >
                                          Use automatic match
                                        </Button>
                                      )}
                                    </>
                                  )}
                                </Space>
                              )}
                            </div>
                          </List.Item>
                        );
                      }}
                    />
                  </section>
                ))}
                {visible.length === 0 && (
                  <p>
                    {filter ? "No matching abilities." : "No abilities in this export."}
                  </p>
                )}
              </>
            ) : doc ? (
              <Typography.Text type="secondary">
                This PC has no Pathbuilder reference yet.
              </Typography.Text>
            ) : null}
          </div>
        </BrowseReader>
      </div>
      {finding && selected && (
        <AbilityRulePicker
          key={selected.ability_key}
          query={view.query ?? selected.label}
          onSearch={(query) => open({ ...view, query })}
          onBack={canReturnToReview ? closeTask : undefined}
          onLink={({ key, title, generation }) =>
            submitLink(
              selected.ability_key,
              {
                kind: "manual",
                record_key: key,
                expected_artifact_generation: generation,
              },
              title,
            )
          }
          disabled={busy}
          backDisabled={completingLink}
        />
      )}
    </div>
  );

  return (
    <AtlasModal
      open={modalOpen}
      title={
        <h2 className="rule-links-modal__title">
          {finding && selected
            ? `Find a rule for ${abilityLabel(selected)}`
            : "Rule links"}
        </h2>
      }
      layout="browse"
      width={1060}
      styles={{ body: { display: "flex", flexDirection: "column" } }}
      footer={null}
      confirmLoading={link.isPending}
      closable={!completingLink}
      keyboard={!completingLink}
      mask={{ closable: !completingLink }}
      onCancel={closeModal}
      focusable={{ focusTriggerAfterClose: false }}
      afterOpenChange={(opened) => {
        if (!opened) return;
        if (finding)
          root.current?.querySelector<HTMLInputElement>('input[type="search"]')?.focus({
            preventScroll: true,
          });
        else if (!task) abilityFilter.current?.focus({ preventScroll: true });
      }}
      afterClose={() => {
        const source = sheetOpener.current;
        restoreOverlayFocus(() => {
          if (source?.opener.isConnected) return source.opener;
          const anchor = source?.anchorId
            ? source.opener.ownerDocument.getElementById(source.anchorId)
            : null;
          return anchor?.querySelector("a") ?? anchor ?? fallbackFocus.current;
        }, root.current?.closest<HTMLElement>('[role="dialog"]'));
        previousView.current = null;
        linkedAbility.current = null;
        opener.current = null;
      }}
    >
      {content}
    </AtlasModal>
  );
}
