import { NamedSpellChoices, namedSpellEntries } from "./NamedSpellChoices";
import { useRouter } from "@tanstack/react-router";
import { useAccessPages, useOptionPages } from "./useRecordProgressionPages";
import { useListBranches } from "./useRecordProgressionView";
import { progressionContextQuery } from "./progressionContextQueries";
import type { ProgressionTarget } from "../../app/progressionLocation";
import { useReferenceRecordNavigation } from "./ReferenceHelp";
import { ProgressionAccessRows } from "./ProgressionAccessRows";
import { recordCaptions, type RecordCaption } from "./progressionRecordIdentity";
import type { AccessGroup } from "./progressionAccessGroups";
import { ProgressionEntryEvidence } from "./ProgressionEntryEvidence";
import {
  ProgressionReadStatus,
  ProgressionListCount,
  ProgressionListSection,
} from "./ProgressionListLayout";
import { featLevelLabel, section as describeSection } from "./progressionSections";
import { ProgressionPoolLevel } from "./ProgressionLevelPicker";
import { type ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import type {
  ProgressionAccessEntryView,
  ProgressionAccessPageView,
  ProgressionAccessOccurrenceView,
  ProgressionPoolId,
  RecordNavigationView,
} from "../../generated/atlas";
import { LoadingStatus } from "../ui/LoadingStatus";
import { connectionRuleLink } from "./progressionRuleLinks";
import {
  ProgressionDisclosure,
  ProgressionProviderColumns,
} from "./ProgressionRelationship";
import {
  accessSelector,
  poolMemberLevel,
  providerComparison,
  levelGroupFacts,
  distinctPrintedLevel,
  routeLevelFact,
  progressionLevelFacts,
  routeLevel,
  accessRouteNotes,
  declarationRows,
  qualificationDetails,
  sharedSelectionLevel,
  selectionDetails,
} from "./progressionAccessPresentation";
import { scopeProgressionVisit } from "./progressionVisit";
import {
  type ProgressionContext,
  ProgressionRecordLink,
  RequirementProse,
  NO_SHOWN_PREREQUISITES,
  ProgressionReference,
} from "./ProgressionListReference";

export function AccessQualifications({
  occurrences,
  ordinaryRead,
  context,
  incoming,
  selectionNotes,
  paired,
}: {
  paired?: boolean;
  selectionNotes?: readonly string[];
  occurrences: readonly ProgressionAccessOccurrenceView[];
  ordinaryRead?: RecordNavigationView | null;
  context: ProgressionContext;
  incoming: boolean;
}) {
  const grouped = occurrences.length > 1;
  function qualificationFor(occurrence: ProgressionAccessOccurrenceView) {
    const details = qualificationDetails(
      occurrence,
      incoming ? "incoming" : "outgoing",
      ordinaryRead,
    );
    if (!details) return null;
    const { qualification, notes, source, additional, independent, covered } = details;
    const independentKey = JSON.stringify([
      ...context.path,
      "independent",
      occurrence.id,
    ]);
    return (
      <>
        {grouped && !incoming && covered && !notes.length && (
          <div className="record-progression__meta">No additional requirements</div>
        )}
        {!incoming && (
          <ProgressionEntryEvidence
            qualification={qualification}
            renderLink={(support, label, path) => (
              <ProgressionRecordLink
                navigation={support}
                occurrence={JSON.stringify([occurrence.id, path])}
                context={context}
                secondary
              >
                {label}
              </ProgressionRecordLink>
            )}
          />
        )}
        {independent.length > 0 && (
          <ProgressionDisclosure
            label="Without assuming normal entry"
            open={context.expandedBranches.includes(independentKey)}
            onOpenChange={(open) => context.setBranchExpanded(independentKey, open)}
          >
            <RequirementProse entries={independent} label="Prerequisites" />
          </ProgressionDisclosure>
        )}
        {additional.length > 0 && (
          <RequirementProse entries={additional} label="Also requires" />
        )}
        {notes.map((note, index) => (
          <div key={index} className="record-progression__meta">
            {note}
          </div>
        ))}
        {source && (
          <div className="record-progression__meta">
            <ProgressionRecordLink
              navigation={source}
              context={context}
              occurrence={occurrence.id}
              secondary
            >
              Read rule
            </ProgressionRecordLink>
          </div>
        )}
      </>
    );
  }
  if (!grouped) return occurrences.length ? qualificationFor(occurrences[0]) : null;
  return (
    <ul className="record-progression__access-offerings">
      {declarationRows(occurrences).map(({ route, count }) => {
        const level = routeLevelFact(route);
        const listing = connectionRuleLink(route)?.navigation;
        const details = selectionDetails(route, selectionNotes);
        const notes = details?.notes ?? accessRouteNotes(route);
        return (
          <li key={route.id}>
            {!paired && (
              <>
                {details?.slot ?? route.label}
                {count > 1 && ` (${count} declarations)`}
                {level && ` · ${level}`}
              </>
            )}
            {!!notes.length && (paired ? notes.join(" · ") : ` · ${notes.join(" · ")}`)}
            {listing && (
              <>
                {" · "}
                <ProgressionRecordLink
                  navigation={listing}
                  context={context}
                  occurrence={route.id}
                  secondary
                >
                  Read offer
                </ProgressionRecordLink>
              </>
            )}
            {qualificationFor(route)}
          </li>
        );
      })}
    </ul>
  );
}

export function ChoiceOptions({
  introduction,
  generation,
  owner,
  provider,
  visit,
  first,
  onReload,
  reloadLabel,
}: {
  generation: string;
  introduction?: React.ReactNode;
  owner: Exclude<ProgressionTarget, { kind: "record" }>;
  provider?: string;
  visit: string;
  first: ProgressionAccessPageView;
  onReload?: () => void;
  reloadLabel?: string;
}) {
  const router = useRouter();
  const path = useQuery(progressionContextQuery(owner, generation));
  const { branches } = useListBranches(
    scopeProgressionVisit(router, visit),
    generation,
    owner,
  );
  const onReference = useReferenceRecordNavigation();
  if (!onReference) return null;
  return (
    <DirectOptions
      owner={owner}
      provider={provider}
      first={first}
      introduction={introduction}
      tracedMember={path.data?.traced_member}
      controls={
        path.data?.levels?.length ? (
          <ProgressionPoolLevel target={owner} context={path.data} />
        ) : undefined
      }
      context={{
        ...branches,
        path: [owner.key],
        generation,
        onReference,
        onReload,
        reloadLabel,
        shownPrerequisiteKeys: NO_SHOWN_PREREQUISITES,
      }}
    />
  );
}

export function DirectOptions({
  introduction,
  owner,
  provider,
  context,
  first,
  tracedMember,
  controls,
}: {
  introduction?: React.ReactNode;
  owner: ProgressionTarget;
  controls?: ReactNode;
  tracedMember?: string;
  provider?: string;
  context: ProgressionContext;
  first: ProgressionAccessPageView;
}) {
  const { generation, onReload, reloadLabel } = context;
  const { rows, pagesKey, query, partial, retry } = useOptionPages(
    owner,
    generation,
    first,
    provider,
  );
  const captionFor = recordCaptions(rows.map((row) => ({ ...row, label: row.title })));
  const groups = new Map<number | null, ProgressionAccessEntryView[]>();
  const collection =
    owner.kind === "pool" || owner.kind === "requirement" || !!controls;
  for (const row of rows) {
    const key = collection ? poolMemberLevel(row) : null;
    const values = groups.get(key) ?? [];
    values.push(row);
    groups.set(key, values);
  }
  const levels = [...groups.keys()].sort((a, b) => (a ?? Infinity) - (b ?? Infinity));
  const body = (
    <>
      <ProgressionListCount
        section="direct_options"
        count={rows.length}
        withPicker={!!controls}
        partial={partial}
      />
      {levels.map((groupLevel) => {
        const entries = groups.get(groupLevel) ?? [];
        return (
          <div
            key={groupLevel ?? "unlisted"}
            className="record-progression__feat-level-group"
          >
            {levels.length > 1 && <h3>{featLevelLabel(groupLevel)}</h3>}
            <ul
              className="record-progression__relations"
              aria-label={
                groupLevel != null || levels.length > 1
                  ? featLevelLabel(groupLevel)
                  : undefined
              }
              data-progression-pages={pagesKey}
            >
              {entries.map((entry) => {
                const { navigation, title, level, requirements } = entry;
                const offered =
                  collection && groupLevel != null && groupLevel !== level;
                const qualified =
                  entry.routes.length > 0 &&
                  entry.routes.every((route) => !!route.qualification);
                const rowContext = {
                  ...context,
                  path: [...context.path, "direct_options", entry.id],
                };
                return (
                  <li
                    key={entry.id}
                    aria-current={
                      navigation.record_key === tracedMember ? "true" : undefined
                    }
                  >
                    <ProgressionReference
                      context={rowContext}
                      navigation={navigation}
                      label={title}
                      metadata={
                        navigation.record_key === tracedMember
                          ? "Selected member"
                          : undefined
                      }
                      level={offered || levels.length > 1 ? undefined : level}
                      facts={
                        offered
                          ? [
                              "Offered level " + groupLevel,
                              ...progressionLevelFacts(undefined, { printed: level }),
                            ]
                          : undefined
                      }
                      optionRow
                      result={entry}
                      routeNotes={
                        (collection || !entry.actions?.length) &&
                        entry.routes.length === 1
                          ? entry.routes[0].notes
                          : undefined
                      }
                      caption={captionFor({ ...entry, label: title })}
                      requirements={
                        !qualified && requirements.kind === "included"
                          ? requirements.tree
                          : undefined
                      }
                      details={
                        <>
                          {(qualified || !entry.actions?.length) && (
                            <AccessQualifications
                              occurrences={entry.routes}
                              ordinaryRead={entry.navigation}
                              incoming={false}
                              context={rowContext}
                            />
                          )}
                        </>
                      }
                    />
                  </li>
                );
              })}
            </ul>
          </div>
        );
      })}
      {!partial && !rows.length && owner.kind === "record" && (
        <p>No options are available through this path.</p>
      )}
      <ProgressionReadStatus
        error={query.error}
        retry={retry}
        onReload={onReload}
        reloadLabel={reloadLabel}
        pending={query.hasNextPage}
      />
    </>
  );
  if (owner.kind === "record") return body;
  return (
    <ProgressionListSection
      title={describeSection("direct_options").title}
      sectionKey="direct_options"
      controls={controls}
    >
      {introduction}
      {body}
    </ProgressionListSection>
  );
}

// Only lift text common to every row of one complete outgoing spell section.
// Leave the individual routes, target conditions and reading links intact.
function commonSpellTerms(entries: readonly ProgressionAccessEntryView[]) {
  if (entries.length < 2) return;
  const first = entries[0].routes[0];
  if (!first?.award?.receipt.spell) return;
  const summary = providerComparison(entries[0].routes);
  if (!summary?.notes.length) return;
  let notes = summary.notes;
  for (const { routes } of entries) {
    const route = routes[0];
    if (
      routes.length !== 1 ||
      !route.award?.receipt.spell ||
      route.award.receipt.contributor ||
      route.award.spell_group ||
      route.provider !== first.provider ||
      route.award.spell_budget !== first.award.spell_budget
    )
      return;
    const comparison = providerComparison(routes);
    if (
      !comparison ||
      comparison.role !== summary.role ||
      comparison?.timing !== summary.timing
    )
      return;
    notes = notes.filter((note) => comparison.notes.includes(note));
    if (!notes.length) return;
  }
  return { ...summary, notes };
}

function AccessEntry({
  entry,
  context,
  kind,
  multiclass,
  group,
  onFocus,
  caption,
  selectionNotes,
  selectionLevelInHeading,
  sharedSpellNotes,
}: {
  sharedSpellNotes?: readonly string[];
  selectionLevelInHeading?: number;
  selectionNotes?: readonly string[];
  group?: AccessGroup<ProgressionAccessEntryView>;
  caption?: RecordCaption;
  onFocus?: () => void;
  entry: ProgressionAccessEntryView;
  context: ProgressionContext;
  kind: "fixed_grant" | "access_pool" | "access_providers";
  multiclass?: boolean;
}) {
  // The individual actions already name each selection. Present identical
  // timing and qualifications once, keeping different conditions per path.
  const first = entry.routes[0];
  const sharedOffer =
    selectionNotes &&
    entry.routes.length > 1 &&
    entry.routes.every(
      (offer) =>
        entry.actions?.some((action) => action.witness === offer.id) &&
        selectionDetails(offer, selectionNotes)?.notes.length === 0 &&
        !connectionRuleLink(offer) &&
        routeLevelFact(offer) === routeLevelFact(first) &&
        JSON.stringify(offer.qualification) === JSON.stringify(first.qualification),
    );
  const route = entry.routes.length === 1 || sharedOffer ? first : undefined;
  const selector = multiclass ? undefined : (entry.selector ?? accessSelector(route));
  const levelFact =
    route && distinctPrintedLevel(route) != null ? routeLevelFact(route) : undefined;
  const ancestryPools =
    kind === "access_providers"
      ? [
          ...new Set(
            entry.routes.flatMap(({ mechanism }) =>
              mechanism.kind === "ancestry_feat" && mechanism.pool
                ? [`${mechanism.pool} feat pool`]
                : [],
            ),
          ),
        ]
      : [];
  const decision = route && selectionDetails(route, selectionNotes);
  const provider =
    (kind === "access_providers" && !group?.dedications && !ancestryPools.length) ||
    (kind === "fixed_grant" && route?.award?.receipt.spell)
      ? providerComparison(entry.routes, context.parent?.level)
      : undefined;
  const groupedSpell = kind === "fixed_grant" && group?.key.startsWith("spell:");
  const sharedLevel = group?.level != null || groupedSpell || !!sharedSpellNotes;
  const comparison = sharedLevel ? undefined : provider;
  const detailsNotes =
    sharedSpellNotes && provider
      ? provider.notes.filter((note) => !sharedSpellNotes.includes(note))
      : groupedSpell || comparison
        ? []
        : (decision?.notes ??
          (sharedLevel ? levelGroupFacts(route, provider) : undefined) ??
          route?.notes ??
          []);
  const rowContext = { ...context, path: [...context.path, kind, entry.id] };
  const dedication = selector && group?.dedications?.get(selector.dedication);
  const owner =
    dedication &&
    entry.context.find(
      (record) => record.navigation.record_key === selector?.dedication,
    );
  const via =
    comparison &&
    selector &&
    entry.context.find(
      (record) => record.navigation.record_key === selector.dedication,
    );
  const contexts = entry.context.filter((record) => record !== owner && record !== via);
  const incoming =
    sharedLevel && route
      ? qualificationDetails(route, "incoming", entry.navigation)
      : undefined;
  const compact =
    sharedLevel &&
    !entry.context.length &&
    !detailsNotes.length &&
    route &&
    !incoming?.notes.length &&
    !incoming?.source;
  return (
    <li
      onFocusCapture={onFocus}
      data-dedication={dedication ? true : undefined}
      data-compact={compact || undefined}
      className="record-progression__access"
    >
      {owner && dedication?.[0] === entry && (
        <h4>
          <ProgressionRecordLink context={rowContext} navigation={owner.navigation}>
            {owner.title}
          </ProgressionRecordLink>
        </h4>
      )}
      <ProgressionReference
        caption={caption}
        result={entry}
        optionRow={kind === "access_pool"}
        visibleNotes={selectionNotes}
        context={rowContext}
        label={entry.title}
        navigation={entry.navigation}
        comparison={
          comparison && {
            ...comparison,
            notes: comparison.paired ? [] : comparison.notes,
            role: via ? (
              <>
                {comparison.role} through{" "}
                <ProgressionRecordLink
                  navigation={via.navigation}
                  context={rowContext}
                  secondary
                >
                  {via.title}
                </ProgressionRecordLink>
              </>
            ) : (
              comparison.role
            ),
          }
        }
        level={
          dedication && selector
            ? selector.selector_level
            : sharedLevel || selectionLevelInHeading != null || levelFact
              ? undefined
              : multiclass ||
                  ancestryPools.length ||
                  route?.mechanism.kind === "ancestry_feat"
                ? entry.level
                : route && routeLevel(route)
        }
        facts={
          comparison
            ? []
            : [
                ...ancestryPools,
                ...(!sharedLevel && levelFact ? [levelFact] : []),
                ...progressionLevelFacts(multiclass || dedication ? undefined : route, {
                  printed:
                    sharedLevel || dedication
                      ? null
                      : !route && entry.routes.length > 1
                        ? entry.routes[0].printed_level
                        : undefined,
                  selector: dedication ? undefined : selector,
                }),
                ...(selector?.facts ?? []),
                ...(selector?.authored_notes ?? []),
              ]
        }
        metadata={
          !sharedLevel &&
          !group?.dedications &&
          (kind === "access_pool" || kind === "access_providers") &&
          !ancestryPools.length &&
          route?.mechanism.kind !== "ancestry_feat" &&
          !decision
            ? route?.label
            : undefined
        }
        details={
          <>
            <AccessQualifications
              paired={comparison?.paired}
              occurrences={sharedOffer ? [first] : entry.routes}
              ordinaryRead={entry.navigation}
              incoming={kind === "access_providers"}
              selectionNotes={selectionNotes}
              context={rowContext}
            />
            {(contexts.length > 0 || detailsNotes.length > 0) && (
              <ul className="record-progression__access-details">
                {contexts.map((record) => (
                  <li key={record.navigation.record_key}>
                    {record.role && <span>{record.role} </span>}
                    <ProgressionRecordLink
                      navigation={record.navigation}
                      context={rowContext}
                      secondary
                    >
                      {record.title}
                    </ProgressionRecordLink>
                  </li>
                ))}
                {detailsNotes.map((note, index) => (
                  <li key={index}>{note}</li>
                ))}
              </ul>
            )}
          </>
        }
      />
    </li>
  );
}

export function AccessResults({
  selection,
  context,
  pool,
  ancestryRoutes,
  selectionNotes,
  initialPage,
}: {
  selection: RecordNavigationView;
  context: ProgressionContext;
  pool?: ProgressionPoolId;
  selectionNotes?: readonly string[];
  ancestryRoutes?: boolean;
  initialPage?: ProgressionAccessPageView;
}) {
  let kind: "fixed_grant" | "access_pool" | "access_providers";
  if (pool?.kind === "access" && pool.access_pool === "fixed_grants")
    kind = "fixed_grant";
  else kind = pool ? "access_pool" : "access_providers";
  const { entries, pagesKey, query, partial, retry, loaded } = useAccessPages(
    selection,
    context,
    ancestryRoutes ? "ancestry_routes" : pool,
    initialPage,
  );
  const named = kind === "fixed_grant" ? namedSpellEntries(entries) : undefined;
  const remaining = named?.size ? entries.filter((e) => !named.has(e)) : entries;
  const commonSpell =
    kind === "fixed_grant" && !named?.size && loaded && !partial && !query.error
      ? commonSpellTerms(remaining)
      : undefined;
  const hasEntries = entries.length > 0;
  const captionFor = recordCaptions(
    entries.map((e) => ({ ...e, label: e.title })),
    context.parent,
  );
  const commonLevel =
    !partial && selectionNotes
      ? sharedSelectionLevel(
          entries.map((entry) =>
            entry.routes.length === 1 && entry.level === entry.routes[0].printed_level
              ? entry.routes[0]
              : undefined,
          ),
        )
      : undefined;
  return (
    <>
      {commonLevel != null && <h4>Level {commonLevel}</h4>}
      {(kind === "access_providers" || pool?.kind === "access") && (
        <ProgressionListCount
          section={pool?.kind === "access" ? pool.access_pool : "providers"}
          count={entries.length}
          partial={partial}
        />
      )}
      {kind === "access_providers" && !partial && (
        <ProgressionProviderColumns
          count={entries.length}
          hasTiming={() => entries.every((e) => providerComparison(e.routes)?.timing)}
        />
      )}
      {!!named?.size && (
        <NamedSpellChoices
          complete={loaded && !partial && !query.error}
          entries={[...named]}
          generation={context.generation}
          pages={pagesKey}
        />
      )}
      {commonSpell && (
        <div>
          <strong>
            {[commonSpell.role, commonSpell.timing].filter(Boolean).join(" · ")}
          </strong>
          <p>{commonSpell.notes.join(" ")}</p>
        </div>
      )}
      {remaining.length > 0 && (
        <ProgressionAccessRows
          className="record-progression__relations"
          pages={pagesKey}
          items={remaining}
          state={
            kind === "access_providers" ||
            (kind === "fixed_grant" &&
              !commonSpell &&
              remaining.some((e) => e.routes.some((r) => r.award?.spell_budget)))
              ? {
                  scope: pagesKey,
                  expanded: context.expandedBranches,
                  setExpanded: context.setBranchExpanded,
                  partial,
                }
              : undefined
          }
          rowKey={(entry) => entry.id}
          describe={(entry) => ({
            label: entry.title,
            identity: entry.identity,
            route: entry.routes.length === 1 ? entry.routes[0] : undefined,
          })}
          renderRow={(entry, onFocus, group) => (
            <AccessEntry
              key={entry.id}
              entry={entry}
              context={context}
              kind={kind}
              caption={captionFor({ ...entry, label: entry.title }, group?.mixedKinds)}
              onFocus={onFocus}
              group={group}
              selectionNotes={selectionNotes}
              selectionLevelInHeading={commonLevel}
              sharedSpellNotes={commonSpell?.notes}
              multiclass={
                pool?.kind === "access" && pool.access_pool === "multiclass_feats"
              }
            />
          )}
        />
      )}
      {pool && loaded && !partial && !hasEntries && (
        <p>No linked options in this pool.</p>
      )}
      {query.isPending && <LoadingStatus label="Loading progression…" />}
      <ProgressionReadStatus
        error={query.error}
        retry={retry}
        onReload={context.onReload}
        reloadLabel={context.reloadLabel}
        pending={query.hasNextPage && !query.isPlaceholderData}
      />
    </>
  );
}
