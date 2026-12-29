import { useDependentPages } from "./useRecordProgressionPages";
import { ProgressionWays, opensOptions } from "./ProgressionListLinks";
import { ListLinks, Qualifications, RequirementLink } from "./ProgressionListLinks";
import type { ProgressionLinkView } from "../../generated/atlas";
import { recordCaptions, type RecordCaption } from "./progressionRecordIdentity";
import { ProgressionReadStatus, ProgressionListCount } from "./ProgressionListLayout";
import { useCallback, type ReactNode } from "react";
import { AtlasLink } from "../../app/AtlasLink";
import { recordDestination } from "../../app/destinations";
import { isPrimaryActivation } from "../../app/navigation";
import type {
  ProgressionEntryView,
  ProgressionPageView,
  ProgressionGraphPageView,
  ProgressionSubjectView,
  ProgressionRequirementView,
  RecordNavigationView,
} from "../../generated/atlas";
import { LoadingStatus } from "../ui/LoadingStatus";
import type { RecordReferenceHandler } from "./PreparedContent";
import {
  ProgressionReadLink,
  ProgressionRelationshipIdentity,
} from "./ProgressionRelationship";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";
import {
  conditionRows,
  flatPrerequisites,
  qualifiedRecord,
  requirementChildren,
  walkProgressionRequirements,
} from "./progressionRequirements";
import {
  attributeAndSkills,
  requirementPhrase,
} from "./progressionRequirementPresentation";

export interface ProgressionContext {
  initialPage?: ProgressionGraphPageView;
  visitScope?: string;
  parent?: Parameters<typeof recordCaptions>[1] & { level?: number | null };
  generation: string;
  path: readonly string[];
  shownPrerequisiteKeys: ReadonlySet<string>;
  expandedBranches: readonly string[];
  setBranchExpanded: (key: string, open: boolean) => void;
  rememberHandoff: (key: string) => void;
  restoreHandoff: (key: string, link: HTMLElement) => void;
  onReference: RecordReferenceHandler;
  onReload?: () => void;
  reloadLabel?: string;
}

type ProgressionEntry = ProgressionPageView["entries"][number];

type ProgressionWitness = ProgressionEntry["witnesses"][number];

export const NO_SHOWN_PREREQUISITES: ReadonlySet<string> = new Set();

export function withPrerequisites(
  context: ProgressionContext,
  selection: RecordNavigationView,
  requirements: ProgressionRequirementView[],
): ProgressionContext {
  const shownPrerequisiteKeys = new Set(context.shownPrerequisiteKeys);
  shownPrerequisiteKeys.add(`record:${selection.record_key}`);
  for (const requirement of flatPrerequisites(requirements) ?? []) {
    const key = prerequisiteKey(requirement);
    if (key !== undefined) shownPrerequisiteKeys.add(key);
  }
  return { ...context, shownPrerequisiteKeys };
}

// A reverse edge can mention a record without requiring the record itself.
// Only promote one unambiguous typed witness. Multiple mentions stay together
// in the complete authored expression.
function referencedCondition(entry: ProgressionEntryView, recordKey: string) {
  if (entry.witnesses.length !== 1) return;
  const [witness] = entry.witnesses;
  for (const node of walkProgressionRequirements(entry.requirements)) {
    if (
      node.path === witness.path &&
      node.subject_key &&
      node.navigation?.record_key === recordKey
    ) {
      return {
        key: node.subject_key,
        destination: node.destination,
        label: node.label + (node.link_suffix ?? ""),
        path:
          !witness.alternative && flatPrerequisites(entry.requirements)
            ? node.path
            : undefined,
      };
    }
  }
}

export function ProgressionResults({
  selection,
  context,
  initialPage,
}: {
  selection: RecordNavigationView;
  context: ProgressionContext;
  initialPage?: ProgressionPageView;
}) {
  const { entries, pagesKey, query, partial, retry } = useDependentPages(
    selection,
    context,
    initialPage,
  );
  const captionFor = recordCaptions(
    entries.map((e) => ({ ...e, label: e.title })),
    context.parent,
  );
  return (
    <>
      <ProgressionListCount
        section="required_by"
        count={entries.length}
        partial={partial}
      />
      {entries.length > 0 && (
        <ul className="record-progression__relations" data-progression-pages={pagesKey}>
          {conditionRows(
            entries.map((entry) => ({
              entry,
              condition: referencedCondition(entry, selection.record_key),
            })),
            ({ condition }) =>
              condition &&
              JSON.stringify([condition.key, condition.destination?.visit_scope]),
          ).map(({ row: { entry, condition }, first }) => (
            <li key={entry.navigation.record_key}>
              {first && condition && (
                <h4>
                  {condition.path ? (
                    <ProgressionSubjectLink
                      subject={
                        condition.destination?.subject ?? {
                          kind: "requirement",
                          key: condition.key,
                        }
                      }
                      visitScope={condition.destination?.visit_scope}
                      label={condition.label}
                    >
                      {condition.label}
                    </ProgressionSubjectLink>
                  ) : (
                    condition.label
                  )}
                </h4>
              )}
              <ProgressionReference
                context={{
                  ...context,
                  path: [...context.path, "required_by", entry.navigation.record_key],
                }}
                label={entry.title}
                result={entry}
                navigation={entry.navigation}
                caption={captionFor({ ...entry, label: entry.title })}
                requirements={entry.requirements}
                witnesses={entry.witnesses}
                condensableMatch={entry.condensable_match ?? condition?.path}
                level={entry.level}
              />
            </li>
          ))}
        </ul>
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

function prerequisiteKey(item: ProgressionRequirementView) {
  if (item.destination) return;
  if (item.subject_key) return item.subject_key;
  if (item.body.kind === "record" && !qualifiedRecord(item))
    return `record:${item.body.record_key}`;
}

function alsoRequires(
  requirements: ProgressionRequirementView[],
  condensableMatch: string | undefined,
  shownPrerequisiteKeys: ReadonlySet<string>,
) {
  if (condensableMatch === undefined) return;
  return flatPrerequisites(requirements)?.filter((leaf) => {
    const key = prerequisiteKey(leaf);
    return (
      leaf.path !== condensableMatch &&
      (key === undefined || !shownPrerequisiteKeys.has(key))
    );
  });
}

export function RequirementList({
  entries,
  context,
}: {
  entries: ProgressionRequirementView[];
  context: ProgressionContext;
}) {
  const captionFor = recordCaptions(entries, context.parent);
  const compact = attributeAndSkills(entries);
  if (compact && compact.attribute.subject_key)
    return (
      <ul className="record-progression__requirements">
        <li className="record-progression__fact">
          <ProgressionSubjectLink
            subject={
              compact.attribute.destination?.subject ?? {
                kind: "requirement",
                key: compact.attribute.subject_key,
              }
            }
            visitScope={compact.attribute.destination?.visit_scope}
            label={compact.attribute.label}
          >
            {compact.attribute.label}
          </ProgressionSubjectLink>
        </li>
        <li className="record-progression__fact">
          {compact.rank} in {compact.links}
        </li>
      </ul>
    );
  return (
    <ul className="record-progression__requirements">
      {entries.map((item) => {
        const { body } = item;
        const children = requirementChildren(item);
        return (
          <li
            key={item.path}
            className={
              !item.navigation && !children.length
                ? "record-progression__fact"
                : undefined
            }
          >
            {item.navigation ? (
              <ProgressionReference
                label={item.label}
                caption={captionFor(item)}
                linkSuffix={item.link_suffix}
                navigation={item.navigation}
                subjectKey={item.subject_key}
                destination={item.destination}
                context={{
                  ...context,
                  path: [...context.path, "requirement", item.path],
                }}
              />
            ) : body.kind === "all_of" || body.kind === "any_of" ? (
              <strong>{item.label}</strong>
            ) : item.destination ? (
              <>
                <RequirementLink item={item} />
                <Qualifications notes={item.destination.qualifications} />
              </>
            ) : item.subject_key ? (
              <ProgressionSubjectLink
                subject={{ kind: "requirement", key: item.subject_key }}
                label={item.label}
              >
                {item.label}
              </ProgressionSubjectLink>
            ) : (
              <span>{item.label}</span>
            )}
            {children.length > 0 && (
              <RequirementList entries={children} context={context} />
            )}
          </li>
        );
      })}
    </ul>
  );
}

export function RequirementProse({
  entries,
  label,
}: {
  entries: ProgressionRequirementView[];
  label: string;
}) {
  return (
    <div className="record-progression__meta">
      <strong>{label}</strong>{" "}
      {requirementPhrase(entries, (item) => (
        <RequirementLink item={item} />
      ))}
    </div>
  );
}

function useProgressionHandoffFocus(
  key: string,
  restore: ProgressionContext["restoreHandoff"],
) {
  return useCallback(
    (link: HTMLElement | null) => {
      if (link) restore(key, link);
    },
    [key, restore],
  );
}

export function ProgressionRecordLink({
  navigation,
  context,
  occurrence = navigation.record_key,
  children,
  secondary = false,
  iconLabel,
}: {
  navigation: RecordNavigationView;
  context: ProgressionContext;
  occurrence?: string;
  children?: ReactNode;
  secondary?: boolean;
  iconLabel?: string;
}) {
  const linkKey = JSON.stringify([...context.path, "reference", occurrence]);
  const focusOnReturn = useProgressionHandoffFocus(linkKey, context.restoreHandoff);
  const destination = recordDestination({
    recordKey: navigation.record_key,
    selection: navigation,
  });
  function openReference(event: React.MouseEvent<HTMLElement>) {
    if (!isPrimaryActivation(event)) return;
    event.preventDefault();
    context.onReference(
      navigation.record_key,
      event.currentTarget,
      navigation,
      undefined,
      {
        kind: "progression-list",
        linkKey,
        rememberHandoff: () => context.rememberHandoff(linkKey),
      },
    );
  }
  if (iconLabel) {
    return (
      <ProgressionReadLink
        ref={focusOnReturn}
        navigation={navigation}
        label={iconLabel}
        onClick={openReference}
      />
    );
  }
  return (
    <AtlasLink
      ref={focusOnReturn}
      {...destination}
      className={
        secondary
          ? "record-progression__title record-progression__context-link"
          : "record-progression__title"
      }
      onClick={openReference}
    >
      {children}
    </AtlasLink>
  );
}

type ReferenceProps = {
  context: ProgressionContext;
  visibleNotes?: readonly string[];
  label: string;
  caption?: RecordCaption;
  linkSuffix?: string;
  navigation: RecordNavigationView;
  subjectKey?: string;
  destination?: ProgressionLinkView;
  result?: Pick<
    ProgressionSubjectView,
    "visit_scope" | "option_count" | "qualifications" | "facts"
  > & { actions?: ProgressionLinkView[] };
  requirements?: ProgressionRequirementView[];
  witnesses?: ProgressionWitness[];
  condensableMatch?: string;
  level?: number | null;
  facts?: readonly string[];
  metadata?: ReactNode;
  comparison?: Parameters<typeof ProgressionRelationshipIdentity>[0]["comparison"];
  details?: ReactNode;
  optionRow?: boolean;
  routeNotes?: readonly string[];
};

export function ProgressionReference({
  routeNotes,
  caption,
  visibleNotes,
  context,
  label,
  linkSuffix,
  navigation,
  subjectKey,
  destination,
  result,
  requirements,
  witnesses,
  condensableMatch,
  level,
  facts,
  metadata,
  comparison,
  details,
  optionRow,
}: ReferenceProps) {
  const additional = alsoRequires(
    requirements ?? [],
    condensableMatch,
    context.shownPrerequisiteKeys,
  );
  const visibleRequirements = additional ?? requirements ?? [];
  const ways = result?.actions;
  const grouped = !!ways && ways.length > 1;
  const action = ways?.length === 1 ? ways[0] : destination;
  const alternatives =
    witnesses?.length && witnesses.every((witness) => witness.alternative);
  return (
    <>
      <div className="record-progression__relation">
        <ProgressionRelationshipIdentity
          title={
            grouped ? (
              label
            ) : (
              <ProgressionSubjectLink
                subject={
                  action?.subject ??
                  (subjectKey
                    ? { kind: "requirement", key: subjectKey }
                    : { kind: "record", record_key: navigation.record_key })
                }
                openOptions={!!ways?.length && !!action && opensOptions(action)}
                visitScope={action ? action.visit_scope : result?.visit_scope}
                label={label + (linkSuffix ?? "")}
                accessibleLabel={
                  caption?.disambiguates ? label + " · " + caption.text : undefined
                }
              >
                {label}
                {linkSuffix}
              </ProgressionSubjectLink>
            )
          }
          actions={
            <ProgressionRecordLink
              navigation={navigation}
              context={context}
              iconLabel={`Read ${label}${caption?.disambiguates ? " · " + caption.text : ""}`}
            />
          }
          level={level}
          optionCount={
            grouped
              ? undefined
              : ways?.length
                ? action?.option_count
                : result?.option_count
          }
          comparison={comparison}
          facts={caption ? [caption.text, ...(facts ?? [])] : facts}
          metadata={metadata}
        >
          {comparison && details}
          <Qualifications
            notes={[
              ...new Set([
                ...(action?.qualifications ?? []),
                ...(result?.qualifications ?? []),
                ...(routeNotes ?? []),
              ]),
            ].filter((note) => !visibleNotes?.includes(note))}
          />
          <ProgressionWays actions={ways} title={label} visibleNotes={visibleNotes} />
          {!optionRow && <ListLinks links={result?.facts} />}
          {visibleRequirements.length > 0 && (
            <RequirementProse
              entries={visibleRequirements}
              label={additional ? "Also requires" : "Prerequisites"}
            />
          )}
          {Boolean(alternatives) && (
            <div className="record-progression__meta">Alternative prerequisite</div>
          )}
        </ProgressionRelationshipIdentity>
      </div>
      {!comparison && details}
    </>
  );
}
