import { SpellProgression } from "./SpellProgression";
import { spellChanges } from "./SpellChanges";
import { useConnectionRead } from "./useRecordProgressionPages";
import { comparesOptions } from "./progressionRoute";
import { ListLinks, Qualifications } from "./ProgressionListLinks";
import { recordCaptions } from "./progressionRecordIdentity";
import {
  ProgressionReadStatus,
  ProgressionListHeading,
  ProgressionListCount,
  type ListPart,
  ProgressionListSection,
} from "./ProgressionListLayout";
import {
  presentation,
  accessSection,
  withOutcomes,
  groupedSections,
  sectionTitles,
  section as describeSection,
} from "./progressionSections";
import {
  isAcquisitionRank,
  isExcludedStartingSkill,
  ProgressionOutcomes,
  SpellPoolLink,
} from "./ProgressionOutcomes";
import { ProgressionCasting } from "./ProgressionCasting";
import type {
  ProgressionAccessOccurrenceView,
  ProgressionGraphLinkView,
  ProgressionSubjectView,
  ProgressionFamilyDetails,
  RecordNavigationView,
} from "../../generated/atlas";
import { ProgressionRelationshipIdentity } from "./ProgressionRelationship";
import {
  providerComparison,
  routeLevelFact,
  progressionLevelFacts,
  relationshipNotes,
} from "./progressionAccessPresentation";
import { ClassAdvancement } from "./ReferenceProfiles";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";
import { progressionListSelection } from "./recordExploreQueries";
import {
  type ProgressionContext,
  ProgressionRecordLink,
  ProgressionReference,
} from "./ProgressionListReference";
import { AccessQualifications } from "./ProgressionAccessResults";

export function ClassProgression({
  value,
  context,
}: {
  value: Extract<ProgressionFamilyDetails, { kind: "class" }>;
  context: ProgressionContext;
}) {
  const explorable = new Set(value.explorable_features);
  return (
    <ClassAdvancement
      renderHeading={(title) => (
        <ProgressionListHeading sectionKey="class_features" title={title} />
      )}
      value={{ advancement: value.advancement, journal: null, feat_search: null }}
      casting={
        value.advancement.casting && (
          <ProgressionCasting
            identity={JSON.stringify([
              context.generation,
              value.advancement.casting.feature.record_key,
            ])}
            schedule={value.advancement.casting}
            onReference={context.onReference}
          />
        )
      }
      onReference={context.onReference}
      featureLink={(destination, name, occurrence) =>
        explorable.has(destination.record_key) ? (
          <span className="record-progression__feature-link">
            <ProgressionSubjectLink
              subject={{ kind: "record", record_key: destination.record_key }}
              label={name}
            >
              {name}
            </ProgressionSubjectLink>
            <ProgressionRecordLink
              navigation={destination}
              context={context}
              occurrence={`advancement:${occurrence}`}
              iconLabel={`Read ${name}`}
            />
          </span>
        ) : undefined
      }
    />
  );
}

function HeritageRelationship({
  node,
  context,
}: {
  node: ProgressionSubjectView;
  context: ProgressionContext;
}) {
  return (
    <li>
      {node.navigation ? (
        <ProgressionReference
          navigation={node.navigation}
          result={node}
          label={node.label}
          context={context}
        />
      ) : (
        <div className="record-progression__relation">
          <ProgressionRelationshipIdentity
            optionCount={node.option_count}
            title={
              <ProgressionSubjectLink
                subject={node.subject}
                label={node.label}
                visitScope={node.visit_scope}
              >
                {node.label}
              </ProgressionSubjectLink>
            }
          />
        </div>
      )}
    </li>
  );
}

export function HeritageProgression({
  value,
  context,
}: {
  value: Extract<ProgressionFamilyDetails, { kind: "heritage" }>;
  context: ProgressionContext;
}) {
  if (!value.parent) return value.versatile ? <p>Versatile heritage</p> : null;
  return (
    <ProgressionListSection
      title={sectionTitles.parent}
      sectionKey="parent"
      className="record-progression__compact-rows"
    >
      <ul className="record-progression__relations">
        <HeritageRelationship node={value.parent} context={context} />
      </ul>
    </ProgressionListSection>
  );
}

export function useRecordConnections(
  reads: ReturnType<typeof progressionListSelection>["connections"],
  selection: RecordNavigationView,
  context: ProgressionContext,
  classRecord: boolean,
  optionInstructions?: readonly string[],
  spellOffers: readonly import("../../generated/atlas").ProgressionLinkView[] = [],
) {
  const streams = [
    useConnectionRead(reads.sources, selection, context),
    useConnectionRead(reads.companions, selection, context),
    useConnectionRead(reads.received, selection, context),
    useConnectionRead(reads.grants, selection, context),
    useConnectionRead(reads.influences, selection, context),
    useConnectionRead(reads.effects, selection, context),
  ].filter(({ read }) => read.enabled);
  return {
    pending: streams.some(({ query }) => query.isPending),
    providersPending: streams.some(
      ({ read, query }) =>
        read.direction === "incoming" &&
        (query.isPending || query.isFetching || query.hasNextPage || query.isError),
    ),
    parts: streams.flatMap((stream) =>
      connectionParts(stream, context, classRecord, optionInstructions, spellOffers),
    ),
  };
}

type ConnectionGroup = ReturnType<
  typeof withOutcomes<ProgressionGraphLinkView>
>[number];

function classProficiencySections(group: ConnectionGroup) {
  if (group.outcome !== "proficiencies") return [group];

  const grants = group.grants ?? [];
  const startingGrants = grants.filter(
    (grant) =>
      (grant.grant.steps.length > 0 &&
        grant.grant.steps.every(
          (step) =>
            step.effects.length > 0 &&
            step.effects.every(
              (effect) =>
                effect.kind === "proficiency" &&
                isAcquisitionRank(step.timing, effect.value.level),
            ),
        )) ||
      isExcludedStartingSkill(grant),
  );
  const startingIds = new Set(startingGrants.map(({ id }) => id));
  const grantIds = new Set(grants.map(({ id }) => id));
  function isStarting({ route, contribution }: ProgressionGraphLinkView) {
    if (contribution || route.kind !== "effect") return false;
    const { grant_id, effect, timing } = route.outcome;
    if (grant_id && grantIds.has(grant_id)) return startingIds.has(grant_id);
    // A focused link can arrive before its grant's connection page.
    return (
      effect.kind === "proficiency" && isAcquisitionRank(timing, effect.value.level)
    );
  }
  const startingRows = group.rows.filter(isStarting);
  if (!startingGrants.length && !startingRows.length) return [group];
  const later = {
    ...group,
    key: group.key + "/other",
    grants: grants.filter(({ id }) => !startingIds.has(id)),
    rows: group.rows.filter((row) => !isStarting(row)),
  };
  const starting = {
    ...group,
    title: "Starting proficiencies",
    grants: startingGrants,
    rows: startingRows,
    notes: undefined,
    starting: true,
  };
  return later.grants.length || later.rows.length || later.notes?.length
    ? [starting, later]
    : [starting];
}

function connectionParts(
  {
    read: { direction, scope, sectionKey },
    query,
    pages,
    pagesKey,
    retry,
    partial,
    retired,
  }: ReturnType<typeof useConnectionRead>,
  context: ProgressionContext,
  classRecord: boolean,
  optionInstructions?: readonly string[],
  spellOffers: readonly import("../../generated/atlas").ProgressionLinkView[] = [],
): ListPart[] {
  const initial =
    direction === "outgoing" &&
    (scope === "outcomes" || scope === "declared_grants") &&
    !retired
      ? context.initialPage?.links.filter(({ route }) => {
          // Keep a focused member until its own stream catches up, even
          // when the other outgoing stream has already completed.
          const declared = accessSection(route, false).kind === "declared_grants";
          return declared === (scope === "declared_grants");
        })
      : undefined;
  if (query.isPending && !initial?.length) return [];
  const heading = sectionTitles[sectionKey];
  const links =
    pages?.flatMap((page) => {
      const supplemental: ProgressionGraphLinkView[] = [];
      for (const record of page.record_routes ?? []) {
        for (const route of record.routes ?? []) {
          if (route.kind !== "grant") continue;
          supplemental.push({
            neighbor: {
              subject: { kind: "record", record_key: record.navigation.record_key },
              label: record.title,
              identity: record.identity,
              level: record.level,
              navigation: record.navigation,
            },
            route,
          });
        }
      }
      return [...page.links, ...supplemental];
    }) ?? [];

  if (initial && (query.isPending || query.hasNextPage || query.error)) {
    const ids = new Set(links.map(({ route }) => route.id));
    links.push(...initial.filter(({ route }) => !ids.has(route.id)));
  }
  const contributions = pages?.flatMap((page) => page.contributions ?? []) ?? [];
  const groups = withOutcomes(
    [
      ...(contributions.length
        ? [{ ...describeSection("contributes_to"), rows: contributions }]
        : []),
      ...groupedSections(links, ({ route, neighbor }) => {
        const incoming = direction === "incoming";
        const section = accessSection(route, incoming);
        // A display-only declaration is a source reference. Keep its
        // passage visible without suggesting a second award of the spell.
        if (
          route.kind === "declared_grant" &&
          route.award?.receipt.role === "display_only" &&
          (incoming ? context.parent : neighbor)?.identity?.spell_rank != null
        ) {
          return {
            ...section,
            key: section.key + "/references",
            title: incoming ? "Referenced by" : "References",
          };
        }
        return section;
      }),
    ],
    pages ?? [],
    direction === "outgoing" ? optionInstructions : undefined,
  );
  if (
    direction === "outgoing" &&
    scope === "outcomes" &&
    spellOffers.length &&
    !groups.some((g) => g.outcome === "spellcasting")
  )
    groups.push({
      ...describeSection("outcomes", "Spellcasting"),
      outcome: "spellcasting",
      rows: [],
    });
  if (!groups.length && !query.hasNextPage && !query.error) return [];
  if (!groups.length)
    groups.push({ key: sectionKey, title: heading, kind: sectionKey, rows: [] });
  const sections =
    classRecord && direction === "outgoing"
      ? groups.flatMap(classProficiencySections)
      : groups;
  return sections.map((group, index) => {
    const { key, title, rows, notes, grants } = group;
    const captionFor = recordCaptions(
      rows.map((row) => row.neighbor),
      context.parent,
    );
    // Counts describe neighbors. Keep every source route for the row details.
    const declarations = new Map<string, ProgressionAccessOccurrenceView[]>();
    const entries = rows.filter(({ neighbor, route, contribution }) => {
      if (contribution) return true;
      if (
        scope !== "declared_grants" ||
        neighbor.subject.kind !== "record" ||
        !("mechanism" in route) ||
        route.mechanism.kind !== "declared_grant"
      )
        return true;
      const key = neighbor.subject.record_key;
      const siblings = declarations.get(key) ?? [];
      siblings.push(route);
      declarations.set(key, siblings);
      return siblings.length === 1;
    });
    const incomingDeclarations =
      group.kind === "granted_by" &&
      entries.length > 0 &&
      rows.every(({ route }) => route.kind === "declared_grant");
    const spells =
      direction === "outgoing" && group.outcome === "spellcasting" ? spellOffers : [];
    const { changes, others, slotSchedule, preparedOnly } =
      direction === "outgoing" && group.outcome === "spellcasting"
        ? spellChanges(
            entries,
            spells,
            context.parent?.label,
            context.onReference,
            !partial,
          )
        : { changes: null, others: entries };
    const populated = !!(
      spells.length ||
      changes ||
      others.length ||
      notes?.length ||
      grants?.length ||
      group.casting
    );
    const origin =
      group.kind === "contributes_to"
        ? "input"
        : direction === "incoming"
          ? "target"
          : "provider";
    const status = index === sections.length - 1 && (
      <ProgressionReadStatus
        error={query.error}
        retry={retry}
        onReload={context.onReload}
        reloadLabel={context.reloadLabel}
        pending={query.hasNextPage && !query.isPlaceholderData}
      />
    );
    if (!populated && group.outcome === "spellcasting") {
      // A stream with only reference instructions can still fail on a later page.
      return {
        ...group,
        key: group.key + "/status",
        standalone: true,
        navigable: false,
        body: query.error || query.hasNextPage ? status : null,
      };
    }
    const count =
      origin === "target"
        ? new Set(entries.map(({ neighbor }) => JSON.stringify(neighbor.subject))).size
        : new Set(
            entries.map(
              ({ contribution, route }) => contribution?.decision_id ?? route.id,
            ),
          ).size;
    return {
      ...group,
      title,
      stream: pagesKey,
      compact: true,
      navigable: populated,
      body: (
        <>
          {(entries.some(({ contribution }) => !!contribution) ||
            incomingDeclarations ||
            group.kind === "providers" ||
            group.kind === "companion_sources" ||
            group.kind === "skill_choices") && (
            <ProgressionListCount section={key} count={count} partial={partial} />
          )}
          {notes?.map((text) => (
            <p key={text}>{text}</p>
          ))}
          {spells.length > 0 && (
            <SpellProgression
              changes={changes}
              slotSchedule={slotSchedule}
              preparedOnly={preparedOnly}
              links={spells}
              generation={context.generation}
              schedule={group.casting}
            />
          )}
          {!spells.length && changes}
          <ProgressionOutcomes
            starting={"starting" in group && group.starting === true}
            partial={partial}
            origin={origin}
            qualification={({ neighbor, route }) =>
              "mechanism" in route && (
                <AccessQualifications
                  key={route.id}
                  occurrences={[route]}
                  ordinaryRead={neighbor.navigation}
                  incoming={direction === "incoming"}
                  context={{ ...context, path: [...context.path, direction, route.id] }}
                />
              )
            }
            schedules={{
              isOpen: (id) => context.expandedBranches.includes(id),
              setOpen: context.setBranchExpanded,
            }}
            grants={grants ?? []}
            links={others}
            renderRow={({ neighbor, route }) => {
              const caption = captionFor(neighbor);
              const siblings =
                neighbor.subject.kind === "record" &&
                "mechanism" in route &&
                route.mechanism.kind === "declared_grant"
                  ? declarations.get(neighbor.subject.record_key)
                  : undefined;
              const multiple = siblings && siblings.length > 1;
              const comparison =
                group.kind === "providers" && siblings
                  ? providerComparison(siblings, context.parent?.level)
                  : "mechanism" in route && route.award?.receipt.spell
                    ? providerComparison(siblings ?? [route])
                    : undefined;
              const rowKey = `${JSON.stringify(neighbor.subject)}:${route.id}`;
              const routeFact =
                "mechanism" in route ? routeLevelFact(route) : undefined;
              const targetIsNeighbor = direction === "outgoing" && "mechanism" in route;
              const neighborLevel =
                targetIsNeighbor && routeFact ? undefined : neighbor.level;
              const facts = progressionLevelFacts(route, {
                printed:
                  targetIsNeighbor && neighborLevel === route.printed_level
                    ? null
                    : undefined,
              });
              const layout = presentation(route)?.layout;
              if (layout?.kind === "schedule") facts.unshift(layout.stage);
              else if (routeFact) facts.unshift(routeFact);
              else if (
                "level" in route &&
                route.level != null &&
                route.level !== neighborLevel
              )
                facts.unshift(`Level ${route.level}`);
              facts.push(
                ...relationshipNotes(route, group.optionInstructions).filter(
                  (note) => !notes?.includes(note),
                ),
              );
              const rowContext = {
                ...context,
                path: [...context.path, direction, rowKey],
              };
              const read = neighbor.navigation;
              const metadata =
                scope !== "outcomes" &&
                route.label !== title &&
                route.kind !== "declared_grant" &&
                route.kind !== "companion_choice" &&
                !(
                  route.kind === "effect" && route.outcome.effect.kind === "proficiency"
                )
                  ? route.label
                  : undefined;
              return (
                <li key={rowKey} className="record-progression__relation">
                  <ProgressionRelationshipIdentity
                    title={
                      <ProgressionSubjectLink
                        subject={neighbor.subject}
                        visitScope={neighbor.visit_scope}
                        label={neighbor.label}
                        accessibleLabel={
                          caption?.disambiguates
                            ? neighbor.label + " · " + caption.text
                            : undefined
                        }
                      >
                        {neighbor.label}
                      </ProgressionSubjectLink>
                    }
                    comparison={comparison}
                    level={neighborLevel}
                    optionCount={
                      direction === "outgoing" && comparesOptions(route)
                        ? neighbor.option_count
                        : undefined
                    }
                    facts={[
                      ...(caption ? [caption.text] : []),
                      ...(multiple || comparison ? [] : facts),
                    ]}
                    metadata={multiple ? undefined : metadata}
                    actions={
                      read && (
                        <ProgressionRecordLink
                          navigation={read}
                          context={rowContext}
                          iconLabel={`Read ${neighbor.label}${caption?.disambiguates ? " · " + caption.text : ""}`}
                        />
                      )
                    }
                  >
                    <SpellPoolLink route={route} />
                    <Qualifications notes={neighbor.qualifications} />
                    {!(direction === "outgoing" && comparesOptions(route)) && (
                      <ListLinks links={neighbor.facts} />
                    )}
                    <AccessQualifications
                      occurrences={siblings ?? ("mechanism" in route ? [route] : [])}
                      ordinaryRead={read}
                      incoming={direction === "incoming"}
                      context={rowContext}
                    />
                  </ProgressionRelationshipIdentity>
                </li>
              );
            }}
          />
          {!spells.length && group.casting && (
            <ProgressionCasting
              identity={JSON.stringify([
                context.generation,
                group.casting.feature.record_key,
              ])}
              schedule={group.casting}
              onReference={context.onReference}
            />
          )}
          {status}
        </>
      ),
    };
  });
}
