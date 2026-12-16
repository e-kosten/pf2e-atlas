import { isJournalPassage, type JournalPassageFocus } from "./journalPassage";
import { useAtlasRouter } from "../../app/router";
import { Fragment, useContext, useLayoutEffect } from "react";
import { RecordIdentityBadges } from "./RecordIdentityBadges";
import {
  ownerReturnHref,
  isPrimaryActivation,
  navigatePath,
  destinationHref,
  type Destination,
} from "../../app/navigation";
import { AtlasLink } from "../../app/AtlasLink";
import {
  creatureFamilyDestination,
  equipmentFamilyDestination,
  recordDestination,
} from "../../app/destinations";
import { ReferenceProfiles } from "./ReferenceProfiles";
import { RecordGrants } from "./RecordGrants";
import { JournalContents } from "./JournalContents";
import { DocumentIdentityHeader } from "./DocumentIdentityHeader";
import { TraitBadge } from "./TraitBadge";
import { RollTableReading } from "./RollTableReading";
import { SpellRankControl } from "./SpellRankControl";
import { SpellRankValue } from "./SpellRankValue";
import { recordReadingIdentity } from "./useRetainedRecord";
import { RecordProvenanceAction } from "./RecordProvenanceAction";
import type { MouseEvent, ReactNode, Ref } from "react";
import { Button, Collapse, ConfigProvider } from "antd";
import type {
  JournalHeaderLinkView,
  NamedCreatureLinksView,
  RecordTitleLinkView,
  PreparedContentFieldView,
  ProgressionInlineLinkView,
  RecordNavigationView,
  RecordPresentationView,
  RecordRelationshipView,
  RecordSummaryView,
  ReferenceHelpView,
  ActionCostView,
  CreatureFamilyView,
  EquipmentFamilyReferenceView,
  FactView,
} from "../../generated/atlas";
import { SpellEffectPreview } from "./SpellEffectPreview";
import { ActorActivity } from "./ActorReference";
import { FactLine, factText, isEmptyFactValue } from "./presentationFacts";
import { PreparedContent, type RecordReferenceHandler } from "./PreparedContent";
import { PrerequisiteContent } from "./PrerequisiteContent";
import { OpenRecordProgression } from "./recordExploreLocation";
import { useReferenceRecordNavigation } from "./ReferenceHelp";
import { SpellReference } from "./SpellReference";
import { PhysicalReference } from "./PhysicalReference";
import { ActionCost } from "./ActionCost";
import { CreatureReference } from "./CreatureReference";
import type { ActorEncounterContent } from "./ActorEncounterLayout";
import { HazardReference } from "./HazardReference";
import type { EmbeddedReadingContext } from "./EmbeddedAbilityReading";
import { activityAddress } from "./embeddedNavigation";
import { ChevronLeft, GitFork } from "lucide-react";
const contentRoleLabels: Record<string, string> = {
  name: "Name",
  description: "Description",
  notes: "Notes",
  routine: "Routine",
  disable: "Disable",
  reset: "Reset",
  stealth: "Detection details",
  biography: "Biography",
  caption: "Caption",
  tableresult: "Table result",
};
export function ContentFields({
  fields,
  relationships = [],
  onReference,
  inlineAbility = false,
  hideDescriptionHeading = false,
  introduction,
  progressionLinks,
  showProgression,
  documentNavigation = false,
  sectionLanding,
  passageFocus,
  journalLink,
}: {
  journalLink?: JournalHeaderLinkView;
  documentNavigation?: boolean;
  sectionLanding?: string;
  passageFocus?: JournalPassageFocus;
  fields: PreparedContentFieldView[];
  relationships?: RecordRelationshipView[];
  onReference: RecordReferenceHandler;
  inlineAbility?: boolean;
  hideDescriptionHeading?: boolean;
  introduction?: PreparedContentFieldView;
  progressionLinks?: ProgressionInlineLinkView[];
  showProgression?: boolean;
}) {
  const open = useContext(OpenRecordProgression);
  const openProgression =
    showProgression && fields.some(isVisiblePrerequisite) ? open : undefined;
  const visibleFields = fields.filter(contentFieldVisible);
  const prerequisites = visibleFields.filter((field) => field.role === "prerequisite");
  return (
    <>
      {prerequisites.length > 0 && (
        <div className="record-fact record-reference__prerequisites">
          {openProgression ? (
            <div className="record-reference__prerequisite-heading">
              <strong>Prerequisites</strong>
              <Button
                type="text"
                className="record-reference__progression-action"
                icon={<GitFork size={15} aria-hidden="true" />}
                onClick={openProgression}
              >
                Progression
              </Button>
            </div>
          ) : (
            <strong>Prerequisites</strong>
          )}
          <ul>
            {prerequisites.map((field) => (
              <li key={JSON.stringify(field.locator)}>
                <PrerequisiteContent
                  content={field}
                  documentNavigation={documentNavigation}
                  sectionLanding={sectionLanding}
                  relationships={relationships}
                  onReference={onReference}
                  links={progressionLinks}
                />
              </li>
            ))}
          </ul>
        </div>
      )}
      {visibleFields
        .filter((field) => field.role !== "prerequisite")
        .map((field) => (
          <section
            className="record-reference__content"
            key={JSON.stringify(field.locator)}
          >
            {field === introduction ||
            (hideDescriptionHeading &&
              field.role === "description") ? null : inlineAbility ? (
              field.role !== "description" && (
                <h5>
                  {contentRoleLabels[field.role] ?? field.role}
                  {field.routine_header && ` · ${field.routine_header.actions}`}
                </h5>
              )
            ) : (
              <h3>
                {contentRoleLabels[field.role] ?? field.role}
                {field.routine_header && ` · ${field.routine_header.actions}`}
              </h3>
            )}
            {field.routine_header && field.routine_header.traits.length > 0 && (
              <div className="badge-row record-reference__traits">
                {field.routine_header.traits.map((trait) => (
                  <TraitBadge key={trait.value} trait={trait} />
                ))}
              </div>
            )}
            <PreparedContent
              content={field}
              documentNavigation={documentNavigation}
              sectionLanding={sectionLanding}
              passageFocus={field.role === "description" ? passageFocus : undefined}
              omitTerminalReference={
                journalLink &&
                JSON.stringify(journalLink.source) === JSON.stringify(field.locator)
                  ? journalLink.ordinal
                  : undefined
              }
              relationships={relationships}
              onReference={onReference}
            />
          </section>
        ))}
    </>
  );
}
export function isVisiblePrerequisite(field: PreparedContentFieldView) {
  return (
    field.role === "prerequisite" &&
    field.body.kind !== "unavailable" &&
    contentFieldVisible(field)
  );
}

export function contentFieldVisible(field: PreparedContentFieldView) {
  if (field.body.kind === "unavailable" && field.body.state === "not_applicable")
    return false;
  if (field.body.kind === "plain") return field.body.text.trim().length > 0;
  if (field.body.kind === "html")
    return field.body.html.trim().length > 0 || field.body.controls.length > 0;
  return true;
}
export function recordClassification(presentation: RecordPresentationView) {
  if (
    presentation.body.kind === "hazard" &&
    presentation.body.value.complex.state === "value"
  ) {
    return `${presentation.body.value.complex.value ? "Complex" : "Simple"} ${presentation.classification}`;
  }
  return presentation.classification;
}
type IdentityActions = ReactNode | ((secondaryActions: ReactNode) => ReactNode);
function RecordIdentityLinks({
  label,
  records,
  onReference,
  contextFor,
}: {
  label: string;
  records: RecordTitleLinkView[];
  onReference?: RecordReferenceHandler;
  contextFor?: (recordKey: string) => string | undefined;
}) {
  return (
    <p className="record-reference__family">
      {label} <span aria-hidden="true">·</span>{" "}
      {records.map((record, index) => (
        <Fragment key={record.record_key}>
          {index > 0 && ", "}
          <AtlasLink
            {...recordDestination({ recordKey: record.record_key })}
            onClick={(event) => {
              if (onReference && isPrimaryActivation(event)) {
                event.preventDefault();
                onReference(record.record_key, event.currentTarget);
              }
            }}
          >
            {[record.title, contextFor?.(record.record_key)]
              .filter(Boolean)
              .join(" · ")}
          </AtlasLink>
        </Fragment>
      ))}
    </p>
  );
}

function NamedCreatureLinkRows({
  links,
  onReference,
  contextFor,
}: {
  links?: NamedCreatureLinksView;
  onReference?: RecordReferenceHandler;
  contextFor?: (recordKey: string) => string | undefined;
}) {
  const base = links?.base;
  const named = links?.named ?? [];
  return (
    <>
      {base && (
        <RecordIdentityLinks
          label="Base creature"
          records={[base]}
          onReference={onReference}
        />
      )}
      {named.length > 0 && (
        <RecordIdentityLinks
          label="Named creatures"
          records={named}
          onReference={onReference}
          contextFor={contextFor}
        />
      )}
    </>
  );
}

type JournalOverview =
  JournalHeaderLinkView | { kind: "class"; navigation: RecordNavigationView };

export function journalOverview(
  presentation: RecordPresentationView,
): JournalOverview | undefined {
  const { body } = presentation;
  if (body.kind === "class" && body.value.journal) {
    return { kind: "class", navigation: body.value.journal.navigation };
  }
  return presentation.journal_link;
}

function JournalOverviewLink({
  link,
  onReference,
}: {
  link: JournalOverview;
  onReference?: RecordReferenceHandler;
}) {
  const { navigation } = link;
  return (
    <p className="record-reference__family">
      {link.kind === "archetype" && "Archetype: "}
      {link.kind === "mythic_destiny" && "Mythic destiny: "}
      <AtlasLink
        {...recordDestination({
          recordKey: navigation.record_key,
          selection: navigation,
        })}
        onClick={(event) => {
          if (!onReference || !isPrimaryActivation(event)) return;
          event.preventDefault();
          onReference(navigation.record_key, event.currentTarget, navigation);
        }}
      >
        {link.kind === "class"
          ? "Full class rules"
          : link.kind === "ancestry"
            ? "Full ancestry rules"
            : link.label}
      </AtlasLink>
    </p>
  );
}

export function RecordIdentity({
  identity,
  classFeatureClass,
  journalLink,
  equipmentFamily,
  creatureFamily,
  canonicalRecord,
  adaptedFrom,
  namedCreatureLinks,
  dependentFeatsLink,
  onIdentityReference,
  onFamilyNavigate,
  classification,
  rankControl,
  actionCost,
  root,
  selection,
  onOwnerReturn,
  visibleOwnerRecordKey,
  referenceHelp,
  referenceTitle,
  stacked = true,
  headingRef,
  headingId,
  actions,
  showOwnerReturn = true,
  badgeExplanations,
}: {
  identity?: RecordSummaryView;
  classFeatureClass?: RecordTitleLinkView;
  journalLink?: JournalOverview;
  equipmentFamily?: EquipmentFamilyReferenceView;
  creatureFamily?: CreatureFamilyView;
  canonicalRecord?: RecordTitleLinkView;
  adaptedFrom?: RecordTitleLinkView;
  namedCreatureLinks?: NamedCreatureLinksView;
  dependentFeatsLink?: ReactNode;
  onIdentityReference?: RecordReferenceHandler;
  onFamilyNavigate?: (event: MouseEvent<HTMLElement>, destination: Destination) => void;
  stacked?: boolean;
  headingRef?: Ref<HTMLHeadingElement>;
  headingId?: string;
  actions?: IdentityActions;
  showOwnerReturn?: boolean;
  badgeExplanations?: ReactNode;
  classification: string;
  rankControl?: ReactNode;
  actionCost?: FactView<ActionCostView>;
  root?: RecordSummaryView;
  selection?: RecordNavigationView;
  referenceHelp?: ReferenceHelpView;
  referenceTitle?: string;
  visibleOwnerRecordKey?: string;
  onOwnerReturn?: (
    parent: string,
    landing: RecordNavigationView,
    anchor: HTMLElement,
  ) => void;
}) {
  const atlasRouter = useAtlasRouter();
  const referenceNavigation = useReferenceRecordNavigation();
  const openIdentityReference = onIdentityReference ?? referenceNavigation;
  const source = identity?.publication?.trim();
  const scenario = identity?.creature_display;
  const scenarioContext = scenario?.scenario_context;
  const familyDestination =
    creatureFamily && (equipmentFamily || creatureFamily.show_reader_link)
      ? creatureFamilyDestination(creatureFamily.id)
      : equipmentFamily
        ? equipmentFamilyDestination(equipmentFamily.id)
        : undefined;
  const showSource =
    source &&
    !(
      scenario?.scenario_context && scenario.uses.some(({ label }) => label === source)
    );
  const secondaryActions = referenceHelp ? (
    <RecordProvenanceAction help={referenceHelp} title={referenceTitle} />
  ) : null;
  return (
    <DocumentIdentityHeader
      title={
        <>
          {identity?.title ?? "Reference"}{" "}
          {actionCost?.state === "value" && actionCost.value?.glyph && (
            <ActionCost fact={actionCost} />
          )}
        </>
      }
      classification={classification}
      classificationControl={rankControl}
      stacked={stacked}
      headingRef={headingRef}
      headingId={headingId}
      actions={
        typeof actions === "function" ? (
          actions(secondaryActions)
        ) : (
          <>
            {secondaryActions}
            {actions}
          </>
        )
      }
      attribution={
        <div className="record-reference__attribution">
          {(familyDestination || scenarioContext) && (
            <div className="record-reference__context">
              {familyDestination && (
                <p className="record-reference__family">
                  Family:{" "}
                  <AtlasLink
                    {...familyDestination}
                    onClick={(event) => {
                      if (isPrimaryActivation(event))
                        onFamilyNavigate?.(event, familyDestination);
                    }}
                  >
                    {creatureFamily?.name ?? equipmentFamily?.name}
                  </AtlasLink>
                </p>
              )}
              {familyDestination && scenarioContext && (
                <span
                  className="record-reference__context-separator"
                  aria-hidden="true"
                >
                  ·
                </span>
              )}
              {scenarioContext && (
                <p className="record-reference__scenario">
                  {[
                    scenarioContext.startsWith("Party levels ")
                      ? scenarioContext.replace("Party levels ", "Party levels: ")
                      : `Scenario use: ${scenarioContext}`,
                    ...(scenario?.qualifiers ?? []),
                  ].join(" · ")}
                </p>
              )}
            </div>
          )}
          {classFeatureClass && (
            <RecordIdentityLinks
              label="Class"
              records={[classFeatureClass]}
              onReference={onIdentityReference ?? referenceNavigation}
            />
          )}
          {dependentFeatsLink && (
            <div className="record-reference__context">
              <p>Progression: {dependentFeatsLink}</p>
            </div>
          )}
          {canonicalRecord && (
            <RecordIdentityLinks
              label="Canonical record"
              records={[canonicalRecord]}
              onReference={onIdentityReference}
            />
          )}
          {adaptedFrom && (
            <RecordIdentityLinks
              label="Adapted from"
              records={[adaptedFrom]}
              onReference={onIdentityReference ?? referenceNavigation}
            />
          )}
          <NamedCreatureLinkRows
            links={namedCreatureLinks}
            onReference={onIdentityReference}
            contextFor={(key) => {
              const link = namedCreatureLinks?.named.find(
                (entry) => entry.record_key === key,
              );
              if (
                !link ||
                !namedCreatureLinks?.named.some(
                  (entry) => entry !== link && entry.title === link.title,
                )
              ) {
                return undefined;
              }
              const record = creatureFamily?.members
                .flatMap((member) => member.records)
                .find((entry) => entry.record_key === key);
              return (
                record?.creature_display?.scenario_context ??
                record?.level_label ??
                undefined
              );
            }}
          />
          {journalLink && (
            <JournalOverviewLink
              link={journalLink}
              onReference={openIdentityReference}
            />
          )}
          {showSource && (
            <p className="muted record-reference__source">
              Source: <span>{source}</span>
            </p>
          )}
        </div>
      }
      navigation={
        showOwnerReturn &&
        root &&
        root.record_key !== visibleOwnerRecordKey &&
        selection?.embedded_path.length ? (
          <Button
            type="link"
            size="small"
            className="record-reference__owner"
            icon={<ChevronLeft size={14} aria-hidden="true" />}
            aria-label={`Return to ${root.title}`}
            href={ownerReturnHref(
              root.record_key,
              activityAddress(selection),
              atlasRouter,
            )}
            onClick={(event) => {
              if (!isPrimaryActivation(event)) return;
              event.preventDefault();
              if (onOwnerReturn)
                onOwnerReturn(
                  root.record_key,
                  activityAddress(selection),
                  event.currentTarget,
                );
              else
                navigatePath(
                  ownerReturnHref(
                    root.record_key,
                    activityAddress(selection),
                    atlasRouter,
                  ),
                  atlasRouter,
                );
            }}
          >
            {root.title}
          </Button>
        ) : null
      }
    >
      <RecordIdentityBadges identity={identity} />
      {badgeExplanations && <div className="badge-row">{badgeExplanations}</div>}
    </DocumentIdentityHeader>
  );
}
export function RecordPresentationIdentity({
  presentation,
  equipmentFamily,
  creatureFamily,
  canonicalRecord,
  adaptedFrom,
  namedCreatureLinks,
  dependentFeatsLink,
  onIdentityReference,
  onFamilyNavigate,
  root,
  selection,
  relationships = [],
  onRankChange,
  encounterRankSelection,
  onOwnerReturn,
  visibleOwnerRecordKey,
  showOwnerReturn = true,
  stacked = true,
  headingRef,
  headingId,
  actions,
}: {
  presentation?: RecordPresentationView;
  equipmentFamily?: EquipmentFamilyReferenceView;
  creatureFamily?: CreatureFamilyView;
  canonicalRecord?: RecordTitleLinkView;
  adaptedFrom?: RecordTitleLinkView;
  namedCreatureLinks?: NamedCreatureLinksView;
  dependentFeatsLink?: ReactNode;
  onIdentityReference?: RecordReferenceHandler;
  onFamilyNavigate?: (event: MouseEvent<HTMLElement>, destination: Destination) => void;
  root?: RecordSummaryView;
  selection?: RecordNavigationView;
  relationships?: RecordRelationshipView[];
  onRankChange?: (rank: number | undefined) => void;
  encounterRankSelection?: RecordNavigationView;
  onOwnerReturn?: (
    parent: string,
    landing: RecordNavigationView,
    anchor: HTMLElement,
  ) => void;
  visibleOwnerRecordKey?: string;
  showOwnerReturn?: boolean;
  stacked?: boolean;
  headingRef?: Ref<HTMLHeadingElement>;
  headingId?: string;
  actions?: IdentityActions;
}) {
  const body = presentation?.body;
  const identityChanges =
    body?.kind === "spell"
      ? body.value.rank_changes?.filter((change) =>
          ["traits", "rarity"].includes(change.fact.kind),
        )
      : undefined;
  const documentIdentity = stacked;
  const provenance = selection?.embedded_path.length
    ? relationships.find(
        (relationship) =>
          relationship.origin === "structured" &&
          relationship.kind === "CompendiumProvenance" &&
          relationship.destination.kind === "resolved_record",
      )
    : undefined;
  const abilityHelp =
    selection?.embedded_path.length && body?.kind === "activity"
      ? body.value.help
      : undefined;
  const referenceHelp =
    abilityHelp ??
    (provenance?.destination.kind === "resolved_record"
      ? {
          definition_key: null,
          destination: {
            kind: "record" as const,
            navigation: provenance.destination.target,
          },
        }
      : undefined);
  return (
    <RecordIdentity
      stacked={documentIdentity}
      headingRef={headingRef}
      headingId={headingId}
      actions={actions}
      showOwnerReturn={showOwnerReturn}
      identity={presentation?.identity}
      classFeatureClass={presentation?.class_feature_class}
      journalLink={presentation && journalOverview(presentation)}
      equipmentFamily={equipmentFamily}
      creatureFamily={creatureFamily}
      canonicalRecord={canonicalRecord}
      adaptedFrom={adaptedFrom}
      namedCreatureLinks={namedCreatureLinks}
      dependentFeatsLink={dependentFeatsLink}
      onIdentityReference={onIdentityReference}
      onFamilyNavigate={onFamilyNavigate}
      badgeExplanations={
        identityChanges?.length
          ? identityChanges.map((change) => (
              <SpellRankValue
                key={change.fact.kind}
                change={change}
                label={change.fact.kind === "traits" ? "Traits" : "Rarity"}
              >
                {change.fact.kind === "traits" ? "Trait changes" : "Rarity change"}
              </SpellRankValue>
            ))
          : undefined
      }
      classification={presentation ? recordClassification(presentation) : ""}
      rankControl={
        body?.kind === "spell" && onRankChange && body.value.base_rank.value != null ? (
          <SpellRankControl
            key={recordReadingIdentity(selection?.record_key ?? null, selection)}
            spell={body.value}
            classification={presentation ? recordClassification(presentation) : ""}
            embedded={Boolean(selection?.embedded_path.length)}
            encounterSelection={encounterRankSelection}
            onChange={onRankChange}
          />
        ) : undefined
      }
      actionCost={body?.kind === "activity" ? body.value.action_cost : undefined}
      visibleOwnerRecordKey={visibleOwnerRecordKey}
      root={root}
      selection={selection}
      onOwnerReturn={onOwnerReturn}
      referenceTitle={abilityHelp ? undefined : provenance?.target_title}
      referenceHelp={referenceHelp}
    />
  );
}
export function RecordPresentation({
  presentation,
  root,
  selection,
  relationships = [],
  onReference,
  onRankChange,
  compact = false,
  encounter = false,
  castingAnnotations,
  activityRolls,
  hideIdentity = false,
  identityInHost = false,
  identityActions,
  showOwnerReturn = true,
  reading,
  onOwnerReturn,
  visibleOwnerRecordKey,
  sectionLanding,
  actorEncounter,
  actorSheet,
  progressionLinks,
  showProgression,
}: {
  actorEncounter?: ActorEncounterContent;
  actorSheet?: ReactNode;
  progressionLinks?: ProgressionInlineLinkView[];
  showProgression?: boolean;
  sectionLanding?: string;
  presentation: RecordPresentationView;
  root?: RecordSummaryView;
  selection?: RecordNavigationView;
  relationships?: RecordRelationshipView[];
  onReference: RecordReferenceHandler;
  onRankChange?: (rank: number | undefined) => void;
  compact?: boolean;
  encounter?: boolean;
  castingAnnotations?: import("./ActorReference").CastingAnnotations;
  activityRolls?: (
    activity: import("../../generated/atlas").ActorActivityView,
  ) => ReactNode;
  hideIdentity?: boolean;
  identityInHost?: boolean;
  identityActions?: IdentityActions;
  showOwnerReturn?: boolean;
  reading?: EmbeddedReadingContext;
  visibleOwnerRecordKey?: string;
  onOwnerReturn?: (
    parent: string,
    landing: RecordNavigationView,
    anchor: HTMLElement,
  ) => void;
}) {
  const { componentDisabled } = ConfigProvider.useConfig();
  const body = presentation.body;
  const inlinePage = body.kind === "journal" ? body.value.inline_page : null;
  const journalPage = body.kind === "journal_page" ? body.value : inlinePage?.page;
  const inlineTitle =
    body.kind === "journal" && inlinePage?.page.show_body_heading.value
      ? body.value.pages.value?.[0]?.link.title
      : undefined;
  const showInlineTitle = inlineTitle && inlineTitle !== presentation.identity.title;
  const proseFields = inlinePage?.content ?? presentation.content;
  const descriptions = proseFields.filter(
    (field) => field.role === "description" && contentFieldVisible(field),
  );
  const actor =
    body.kind === "creature"
      ? body.value
      : body.kind === "hazard"
        ? body.value.actor
        : null;
  const content = (
    <ContentFields
      fields={
        body.kind === "hazard"
          ? presentation.content.filter((field) => field.role !== "stealth")
          : presentation.content
      }
      relationships={relationships}
      onReference={onReference}
    />
  );
  const renderContent = (include: (field: PreparedContentFieldView) => boolean) => {
    const fields = presentation.content.filter(
      (field) => include(field) && contentFieldVisible(field),
    );
    return fields.length ? (
      <ContentFields
        fields={fields}
        relationships={relationships}
        onReference={onReference}
      />
    ) : null;
  };
  const usedOwned =
    actor?.activities.value?.map((activity) => JSON.stringify(activity.navigation)) ??
    [];
  const embedded = presentation.embedded.filter(
    (link) => !usedOwned.includes(JSON.stringify(link.navigation)),
  );
  const flavorFields = proseFields.filter(
    (field) =>
      contentFieldVisible(field) &&
      (body.kind !== "hazard" || field.role === "description"),
  );
  const focus = reading?.landing;
  const onLandingReady = reading?.onLandingReady;
  const handlesJournalLanding =
    Boolean(journalPage) && flavorFields.some((field) => field.role === "description");
  useLayoutEffect(() => {
    if (isJournalPassage(focus) && !handlesJournalLanding && onLandingReady) {
      const frame = requestAnimationFrame(() => onLandingReady());
      return () => cancelAnimationFrame(frame);
    }
  }, [focus, handlesJournalLanding, onLandingReady]);
  const hasIdentity = !hideIdentity || identityInHost;
  const bodyOverview =
    !hasIdentity && body.kind === "class" && journalOverview(presentation);
  const flavor =
    flavorFields.length > 0 || showInlineTitle ? (
      <div className="record-reference__flavor">
        {showInlineTitle && <h3>{inlineTitle}</h3>}
        <ContentFields
          fields={flavorFields}
          journalLink={hasIdentity ? presentation.journal_link : undefined}
          progressionLinks={progressionLinks}
          showProgression={showProgression}
          introduction={
            body.kind === "creature" &&
            !encounter &&
            flavorFields[0].role === "notes" &&
            ["html", "plain"].includes(flavorFields[0].body.kind)
              ? flavorFields[0]
              : undefined
          }
          relationships={inlinePage?.relationships ?? relationships}
          onReference={onReference}
          documentNavigation={Boolean(journalPage)}
          sectionLanding={sectionLanding}
          passageFocus={
            journalPage && reading?.landing && isJournalPassage(reading.landing)
              ? { navigation: reading.landing, onReady: reading.onLandingReady }
              : undefined
          }
          hideDescriptionHeading={
            journalPage?.show_body_heading.value === false ||
            (body.kind !== "creature" &&
              descriptions.length === 1 &&
              descriptions[0].body.kind !== "unavailable")
          }
        />
      </div>
    ) : null;
  return (
    <article
      data-selection-search
      data-selection-search-disabled={componentDisabled || undefined}
      className={`record-reference${compact ? " record-reference--compact" : ""}${encounter ? " record-reference--encounter" : ""}`}
    >
      {!hideIdentity && !identityInHost && (
        <RecordPresentationIdentity
          actions={identityActions}
          onIdentityReference={onReference}
          presentation={presentation}
          root={root}
          selection={selection}
          relationships={relationships}
          onRankChange={onRankChange}
          onOwnerReturn={onOwnerReturn}
          visibleOwnerRecordKey={visibleOwnerRecordKey}
          showOwnerReturn={showOwnerReturn}
        />
      )}
      {body.kind === "spell" ? (
        <SpellReference spell={body.value}>{!encounter && flavor}</SpellReference>
      ) : body.kind === "physical_reference" ? (
        <PhysicalReference
          item={body.value}
          identity={presentation.identity}
          onReference={onReference}
        >
          {!encounter && flavor}
        </PhysicalReference>
      ) : (
        body.kind !== "activity" &&
        body.kind !== "creature" &&
        body.kind !== "hazard" && (
          <ReferenceProfiles body={body} onReference={onReference}>
            {bodyOverview ? (
              <>
                {!encounter && flavor}
                <JournalOverviewLink link={bodyOverview} onReference={onReference} />
              </>
            ) : (
              !encounter && flavor
            )}
          </ReferenceProfiles>
        )
      )}
      {body.kind === "creature" &&
        (actorSheet ? (
          <>
            {actorSheet}
            {flavor}
          </>
        ) : (
          <CreatureReference
            actor={body.value}
            recordKey={presentation.identity.record_key}
            prose={flavor}
            encounter={encounter}
            encounterContent={actorEncounter}
            reading={reading}
            onReference={onReference}
            activityRolls={activityRolls}
            castingAnnotations={castingAnnotations}
            sectionLanding={sectionLanding}
          />
        ))}
      {body.kind === "hazard" && (
        <HazardReference
          hazard={body.value}
          encounter={encounter}
          encounterContent={actorEncounter}
          reading={reading}
          onReference={onReference}
          activityRolls={activityRolls}
          castingAnnotations={castingAnnotations}
          content={{
            description: flavor,
            detection: presentation.content
              .filter((field) => field.role === "stealth" && contentFieldVisible(field))
              .map((field) => (
                <PreparedContent
                  key={JSON.stringify(field.locator)}
                  content={field}
                  relationships={relationships}
                  onReference={onReference}
                />
              )),
            disable: renderContent((field) => field.role === "disable"),
            routine: renderContent((field) => field.role === "routine"),
            reset: renderContent((field) => field.role === "reset"),
            other: renderContent(
              (field) =>
                !["description", "stealth", "disable", "routine", "reset"].includes(
                  field.role,
                ),
            ),
          }}
        />
      )}
      {body.kind === "activity" && (
        <>
          {" "}
          <ActorActivity
            activity={body.value}
            onReference={onReference}
            selected
            hideFrequency={
              !encounter &&
              Boolean(body.value.frequency.value?.repeats_description) &&
              descriptions.some((field) => field.body.kind === "html")
            }
            hideCost={
              hasIdentity &&
              body.value.action_cost.state === "value" &&
              Boolean(body.value.action_cost.value?.glyph)
            }
          />
          {body.value.spell_effect && (
            <SpellEffectPreview view={body.value.spell_effect} />
          )}
          {!encounter &&
            (body.value.spell_effect && !body.value.spell_effect.unavailable ? (
              <section className="record-reference__rules">
                <h3>Rules</h3>
                {flavor}
              </section>
            ) : (
              flavor
            ))}
        </>
      )}
      {body.kind === "roll_table" &&
        (selection && reading?.generation ? (
          <RollTableReading
            key={JSON.stringify([selection, reading.generation])}
            table={body.value}
            selection={selection}
            context={reading}
            onReference={onReference}
          />
        ) : (
          <>
            <FactLine label="Formula" fact={body.value.formula} required />
            {body.value.results.state !== "value" && <p>Table results unavailable</p>}
          </>
        ))}
      {body.kind === "journal" &&
        (body.value.pages.value ? (
          body.value.pages.value.length === 0 && <p>No pages.</p>
        ) : (
          <p>Pages unavailable {factText(body.value.pages)}</p>
        ))}
      {journalPage?.media_notice && <p>{journalPage.media_notice}</p>}
      {body.kind === "table_result" && (
        <div className="record-fact-list">
          <FactLine label="Range" fact={body.value.range} required />
          <FactLine label="Weight" fact={body.value.weight} />
          <FactLine label="Result type" fact={body.value.result_type} required />
        </div>
      )}
      {encounter &&
        body.kind !== "creature" &&
        body.kind !== "hazard" &&
        presentation.content.some(contentFieldVisible) && (
          <Collapse
            size="small"
            ghost
            items={[{ key: "content", label: "Source description", children: content }]}
          />
        )}
      {body.kind === "journal" && !inlinePage && (
        <JournalContents
          key={recordReadingIdentity(presentation.identity.record_key, selection)}
          pages={body.value.pages}
          onReference={onReference}
        />
      )}
      {!actorSheet &&
        body.kind !== "journal" &&
        !(body.kind === "roll_table" && selection && reading?.generation) &&
        (body.kind === "roll_table"
          ? (body.value.results.value ?? []).map((row) => row.link)
          : embedded
        ).length > 0 && (
          <section className="record-reference__embedded">
            <h3>
              {body.kind === "roll_table"
                ? "Results"
                : embedded.every(
                      (link) =>
                        link.navigation.embedded_path[
                          link.navigation.embedded_path.length - 1
                        ]?.collection === "/pages",
                    )
                  ? "Pages"
                  : "Contents"}
            </h3>
            {(body.kind === "roll_table"
              ? (body.value.results.value ?? []).map((row) => row.link)
              : embedded
            ).map((link, index) => (
              <div key={index}>
                <Button
                  type="link"
                  href={destinationHref(
                    recordDestination({
                      recordKey: link.navigation.record_key,
                      selection: link.navigation,
                    }),
                  )}
                  onClick={(event) => {
                    if (!isPrimaryActivation(event)) return;
                    event.preventDefault();
                    onReference(
                      link.navigation.record_key,
                      event.currentTarget,
                      link.navigation,
                    );
                  }}
                >
                  {link.title}
                </Button>
                <ActionCost
                  fact={link.action_cost}
                  omitPassive={link.family !== "spell"}
                />
                {link.usage && !isEmptyFactValue(link.usage) && (
                  <span className="muted"> {link.usage}</span>
                )}
              </div>
            ))}
          </section>
        )}
      {presentation.grants && (
        <RecordGrants grants={presentation.grants} onReference={onReference} />
      )}
    </article>
  );
}
