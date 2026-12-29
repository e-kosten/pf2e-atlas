import type {
  ActorPresentationView,
  ActorActivityView,
  ActorAbilityGroupView,
} from "../../generated/atlas";
import { Alert } from "antd";
import { useRef, useEffect } from "react";
import type { RecordReferenceHandler } from "./PreparedContent";
import {
  ActorActivity,
  CastingRoster,
  type CastingAnnotations,
} from "./ActorReference";
import {
  EmbeddedAbilityReading,
  type EmbeddedReadingContext,
} from "./EmbeddedAbilityReading";
import { FactRow, factText } from "./presentationFacts";
import { activityAnchor, landOnActivity } from "./embeddedNavigation";
export function hasCastingActivities(actor: ActorPresentationView) {
  return (
    actor.activities.value?.some(
      (activity) => activity.kind === "spell" || activity.kind === "casting_entry",
    ) || !["missing", "not_applicable"].includes(actor.ritual_difficulty_class.state)
  );
}

export function hasActorActivities(actor: ActorPresentationView, hazard = false) {
  return (
    (actor.activities.state !== "value" &&
      actor.activities.state !== "not_applicable") ||
    hasCastingActivities(actor) ||
    actor.activities.value?.some(
      ({ kind, ability_group }) =>
        kind === "strike" ||
        kind === "gear" ||
        kind === "other" ||
        (kind === "ability" &&
          (ability_group === "primary" ||
            ability_group === "supporting" ||
            ability_group === "unclassified" ||
            ability_group === (hazard ? "activation" : "reaction"))),
    )
  );
}

export function ActorActivities({
  actor,
  onReference,
  encounter = false,
  reading,
  castingAnnotations,
  activityRolls,
  essential = false,
  sectionIds,
  hazardContent,
}: {
  hazardContent?: {
    routine: React.ReactNode;
    reset: React.ReactNode;
  };
  essential?: boolean;
  sectionIds?: Partial<
    Record<
      | "strike"
      | "ability"
      | "reaction"
      | "passive"
      | "unclassified"
      | "gear"
      | "other"
      | "casting",
      string
    >
  >;
  actor: ActorPresentationView;
  onReference: RecordReferenceHandler;
  encounter?: boolean;
  reading?: EmbeddedReadingContext;
  castingAnnotations?: CastingAnnotations;
  activityRolls?: (activity: ActorActivityView) => React.ReactNode;
}) {
  const container = useRef<HTMLDivElement>(null);
  const target = reading?.landing;
  const onLandingReady = reading?.onLandingReady;
  const targetActivity = target
    ? actor.activities.value?.find(
        (activity) => activityAnchor(activity.navigation) === activityAnchor(target),
      )
    : undefined;
  useEffect(() => {
    if (!target || targetActivity?.kind === "ability") return;
    if (!targetActivity) {
      onLandingReady?.();
      return;
    }
    landOnActivity(container.current, target, onLandingReady);
  }, [target, targetActivity, onLandingReady]);
  const abilityReading = reading
    ? {
        ...reading,
        // Keep this visit's target stable through preview positioning renders.
        // EmbeddedAbilityReading normalizes it for its bounded target request.
        landing: targetActivity?.kind === "ability" ? target : undefined,
      }
    : undefined;
  const renderGroup = (
    kind: "strike" | "ability" | "gear" | "other",
    title: string,
    group?: ActorAbilityGroupView,
  ) => {
    const activities = (actor.activities.value ?? [])
      .filter(
        (activity) =>
          activity.kind === kind && (!group || activity.ability_group === group),
      )
      .sort((a, b) => a.reading_order - b.reading_order);
    if (!activities.length) return null;
    return (
      <section
        className={`actor-reference__activities actor-reference__activities--${kind}`}
        key={group ?? kind}
        id={
          sectionIds?.[
            group === "reaction"
              ? "reaction"
              : group === "supporting"
                ? "passive"
                : group === "unclassified"
                  ? "unclassified"
                  : kind
          ]
        }
        tabIndex={-1}
      >
        {kind === "ability" && (!encounter || reading) ? (
          <EmbeddedAbilityReading
            abilities={activities}
            essential={essential}
            group={group}
            title={title}
            context={
              abilityReading
                ? {
                    ...abilityReading,
                    landing:
                      targetActivity?.ability_group === group
                        ? abilityReading.landing
                        : undefined,
                    onLandingReady:
                      targetActivity?.ability_group === group
                        ? abilityReading.onLandingReady
                        : undefined,
                  }
                : undefined
            }
            onReference={onReference}
          />
        ) : (
          <>
            <h3>{title}</h3>
            {activities.map((activity) => {
              const key = activityAnchor(activity.navigation);
              const row = (
                <ActorActivity
                  key={key}
                  activity={activity}
                  rollControls={activityRolls?.(activity)}
                  onReference={onReference}
                  interactive={activity.has_reference_details}
                />
              );
              return encounter && !hazardContent && kind === "strike" ? (
                <div className="actor-reference__strike-row" key={key}>
                  {row}
                </div>
              ) : (
                row
              );
            })}
          </>
        )}
      </section>
    );
  };
  const hasPrimary = actor.activities.value?.some(
    (activity) => activity.kind === "ability" && activity.ability_group === "primary",
  );
  const hasCasting = hasCastingActivities(actor);
  if (
    !hasActorActivities(actor, Boolean(hazardContent)) &&
    !target &&
    !hazardContent?.routine &&
    !hazardContent?.reset
  ) {
    return null;
  }
  return (
    <div ref={container} className="actor-reference__mechanics">
      {target && !targetActivity && (
        <Alert
          type="info"
          title="This entry has changed"
          description="Reload the record to find its current entry."
        />
      )}
      {actor.activities.state !== "value" &&
        actor.activities.state !== "not_applicable" && (
          <FactRow label="Activities">{factText(actor.activities)}</FactRow>
        )}
      {hazardContent && (
        <>
          {renderGroup("ability", "Initial activation", "activation")}
          {hazardContent.routine}
        </>
      )}
      {renderGroup("strike", "Strikes")}
      {(hasCasting || hasPrimary) && (
        <div className="actor-reference__rule-grid">
          {hasPrimary && (
            <div className="actor-reference__actions">
              {renderGroup("ability", "Special abilities", "primary")}
            </div>
          )}
          {hasCasting && (
            <div
              className="actor-reference__casting"
              id={sectionIds?.casting}
              tabIndex={-1}
            >
              <CastingRoster
                hint={actor.runtime?.casting_hint}
                ritualDifficultyClass={actor.ritual_difficulty_class}
                annotations={castingAnnotations}
                activities={actor.activities.value ?? []}
                onReference={onReference}
              />
            </div>
          )}
        </div>
      )}
      {!hazardContent && renderGroup("ability", "Reactions", "reaction")}
      {renderGroup("ability", "Passive abilities", "supporting")}
      {renderGroup("ability", "Other abilities", "unclassified")}
      {hazardContent?.reset}
      {renderGroup("gear", "Equipment")}
      {renderGroup("other", "Other entries")}
    </div>
  );
}
