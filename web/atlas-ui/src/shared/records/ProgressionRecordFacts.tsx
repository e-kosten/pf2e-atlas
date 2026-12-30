import { useDesktopTab } from "../../app/DesktopTabContext";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import type {
  ProgressionRequirementView,
  RecordDetailView,
  RecordNavigationView,
} from "../../generated/atlas";
import { AtlasLink } from "../../app/AtlasLink";
import { recordDestination } from "../../app/destinations";
import { isPrimaryActivation } from "../../app/navigation";
import { matchesReadingSelection } from "./readingUrlNavigation";
import { LoadingStatus } from "../ui/LoadingStatus";
import { ActionCost, hasActionGlyph } from "./ActionCost";
import {
  ContentFields,
  contentFieldVisible,
  isVisiblePrerequisite,
} from "./ContentFields";
import type { RecordReferenceHandler } from "./PreparedContent";
import { FactLine, FactRow, factText } from "./presentationFacts";
import { ProgressionError } from "./ProgressionError";
import { recordDetailQueryOptions } from "./recordDetailQuery";
import { ReferenceValues } from "./ReferenceHelp";
import { TraitBadge } from "./TraitBadge";
import { AccessRequirements } from "./ProgressionConnectionDetails";

type Props = {
  active?: boolean;
  generation: string;
  navigation: RecordNavigationView;
  source?: string;
  requirements?: readonly ProgressionRequirementView[];
  onReference: RecordReferenceHandler;
  onReload?: () => void;
  reloadLabel?: string;
};

// Bind the inspector to the same exact embedded selection and rank as Read.
// A compatible detail from the outer reader can already contain these facts.
export function ProgressionRecordFacts({
  navigation,
  active = true,
  generation,
  onReference,
  source,
  requirements,
  onReload,
  reloadLabel,
}: Props) {
  const client = useQueryClient();
  const options = recordDetailQueryOptions(
    navigation.record_key,
    navigation,
    generation,
  );
  const cached = () =>
    client
      .getQueryCache()
      .findAll({
        queryKey: ["record-detail", navigation.record_key],
      })
      .find(({ state }) => {
        const record = state.data as RecordDetailView | undefined;
        return (
          state.status === "success" &&
          !state.isInvalidated &&
          record?.artifact_generation === generation &&
          !record.selected_fields?.length &&
          matchesReadingSelection(navigation, record)
        );
      })?.state;
  const tab = useDesktopTab();
  const { data, isPending, error, refetch } = useQuery({
    ...options,
    enabled: active && tab?.active !== false,
    initialData: () => cached()?.data as RecordDetailView | undefined,
    staleTime: Infinity,
  });
  return (
    <div className="progression-graph__facts" data-inspector-row="record">
      {!isPending && (
        <ProgressionRecordBody
          data={data}
          source={source}
          requirements={requirements}
          onReference={onReference}
        />
      )}
      {isPending && <LoadingStatus label="Loading record…" />}
      {error && (
        <ProgressionError
          title="Unable to load record"
          error={error}
          retry={() => void refetch()}
          onReload={onReload}
          reloadLabel={reloadLabel}
        />
      )}
    </div>
  );
}

// The drawer already owns its exact detail read and reference navigation.
export function ProgressionRecordBody({
  data,
  source,
  requirements,
  onReference,
  identityInHost = false,
}: Pick<Props, "source" | "requirements" | "onReference"> & {
  data?: RecordDetailView;
  identityInHost?: boolean;
}) {
  const presentation = data?.presentation;
  const body = presentation?.body;
  const identity = presentation?.identity;
  const fields =
    presentation?.content.filter(
      (field) =>
        field.role === "prerequisite" ||
        (field.role === "description" && body?.kind !== "class"),
    ) ?? [];
  const key = body?.kind === "class" && body.value.key_attribute_choice;
  const via = key && key.navigation;
  const hasDescription = fields.some(
    (field) =>
      field.role === "description" &&
      field.body.kind === "html" &&
      contentFieldVisible(field),
  );
  const hasPrerequisites = fields.some(isVisiblePrerequisite);
  const publication = identity?.publication ?? identity?.source_title;
  return (
    <>
      {!identityInHost && !!identity?.traits.length && (
        <div className="badge-row record-reference__traits">
          {identity.traits.map((trait) => (
            <TraitBadge trait={trait} key={trait.value} />
          ))}
        </div>
      )}
      {body?.kind === "class" && (
        <>
          {(key || !!body.value.key_attributes.value?.length) && (
            <FactRow label="Key attribute">
              <ReferenceValues
                values={
                  key && key.options.length
                    ? key.options
                    : (body.value.key_attributes.value ?? [])
                }
                separator=" or "
              />
              {key && (
                <>
                  {key.options.length
                    ? " · Determined by "
                    : body.value.key_attributes.value?.length
                      ? " or an option from "
                      : "Determined by "}
                  {via ? (
                    <AtlasLink
                      {...recordDestination({
                        recordKey: via.record_key,
                        selection: via,
                      })}
                      onClick={(e) => {
                        if (!isPrimaryActivation(e)) return;
                        e.preventDefault();
                        onReference(via.record_key, e.currentTarget, via);
                      }}
                    >
                      {key.label}
                    </AtlasLink>
                  ) : (
                    key.label
                  )}
                </>
              )}
            </FactRow>
          )}
          <FactLine
            label={
              body.value.standard_hit_points ? "HP per level" : "Base HP per level"
            }
            fact={body.value.hit_points}
            format={(n) =>
              body.value.standard_hit_points
                ? n + " + Constitution modifier"
                : String(n)
            }
          />
        </>
      )}
      {body?.kind === "activity" && (
        <>
          {!(identityInHost && hasActionGlyph(body.value.action_cost)) && (
            <ActionCost fact={body.value.action_cost} label="Activation" omitPassive />
          )}
          {body.value.frequency.state !== "missing" &&
            !(hasDescription && body.value.frequency.value?.repeats_description) && (
              <FactLine
                label="Frequency"
                fact={body.value.frequency}
                format={(f) => factText(f.maximum) + " per " + factText(f.interval)}
              />
            )}
        </>
      )}
      {body?.kind === "spell" && (
        <>
          <ActionCost fact={body.value.cast} label="Cast" />
          {body.value.cost && <FactLine label="Cost" fact={body.value.cost} />}
          {body.value.requirements && (
            <FactLine label="Requirements" fact={body.value.requirements} />
          )}
          <FactLine label="Range" fact={body.value.range} />
          <FactLine label="Targets" fact={body.value.target} />
          <FactLine label="Duration" fact={body.value.duration} />
          {body.value.rank_note && <p>{body.value.rank_note}</p>}
        </>
      )}
      {!hasPrerequisites && !!requirements?.length && (
        <div>
          <strong>Prerequisites</strong>
          <AccessRequirements
            requirements={requirements}
            onReference={(e, nav) => {
              if (!isPrimaryActivation(e)) return;
              e.preventDefault();
              onReference(nav.record_key, e.currentTarget, nav);
            }}
          />
        </div>
      )}
      {presentation && (
        <ContentFields
          fields={fields}
          relationships={data?.relationships}
          progressionLinks={data?.progression?.inline_links}
          onReference={onReference}
          inlineAbility
        />
      )}
      {!identityInHost && publication && publication !== source && (
        <div className="progression-graph__meta">{publication}</div>
      )}
    </>
  );
}
