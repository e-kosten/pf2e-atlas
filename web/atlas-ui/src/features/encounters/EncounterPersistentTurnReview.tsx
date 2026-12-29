import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { Button, Spin } from "antd";
import type {
  ApplyPersistentDamageRequest,
  EncounterParticipantView,
  PersistentDamageResultView,
  PersistentRecoveryResultView,
  RecoverPersistentDamageRequest,
} from "../../generated/atlas";
import { EncounterPersistentDamageBatch } from "./EncounterPersistentDamageBatch";
import { conditionDurationLabel } from "./conditionDurationLabel";
import { usePersistentReview } from "./usePersistentReview";
export function EncounterPersistentTurnReview({
  encounterRef,
  participant,
  participants = [],
  encounterRevision,
  boundaryKey = null,
  generation,
  disabled,
  pending,
  onApply,
  onRecover,
}: {
  encounterRef: string;
  participant: EncounterParticipantView;
  participants?: EncounterParticipantView[];
  encounterRevision: number;
  boundaryKey?: string | null;
  generation: string | null;
  disabled: boolean;
  pending: boolean;
  onApply: (
    request: Omit<ApplyPersistentDamageRequest, "request_id">,
  ) => Promise<PersistentDamageResultView>;
  onRecover: (
    request: Omit<RecoverPersistentDamageRequest, "request_id">,
  ) => Promise<PersistentRecoveryResultView>;
}) {
  const query = usePersistentReview(
    encounterRef,
    participant.participant_key,
    encounterRevision,
    boundaryKey,
    generation,
  );
  const review = query.data;
  const damageTypes = review?.damage_types ?? [];
  const blocked =
    disabled || query.isFetching || query.isPlaceholderData || !!query.error;
  return (
    <section className="encounter-turn-reminder">
      <h3>Persistent damage</h3>
      {query.error && (
        <ErrorNotice
          error={query.error}
          compact
          title="Could not load persistent damage"
          action={<Button onClick={() => void query.refetch()}>Retry</Button>}
        />
      )}
      {!review && query.isPending && <Spin delay={500} />}
      {review && (
        <>
          <EncounterPersistentDamageBatch
            key={JSON.stringify([
              encounterRef,
              participant.participant_key,
              boundaryKey,
              review.round_number.toString(),
            ])}
            encounterRef={encounterRef}
            onRecover={onRecover}
            recoveryResults={review.recovery_results}
            episodes={review.episodes}
            participant={{
              ...participant,
              persistent_damage_groups: review.damage_groups,
            }}
            boundaryKey={boundaryKey}
            encounterRevision={review.encounter_revision}
            generation={generation}
            damageApplied={review.damage_applied}
            savedResult={review.damage_result}
            resolutions={Object.fromEntries(
              review.episodes
                .filter((episode) => episode.damage_resolution)
                .map((episode) => [episode.episode_id, episode.damage_resolution]),
            )}
            damageTypes={damageTypes}
            disabled={blocked}
            pending={pending}
            onApply={onApply}
            displayGroups={participant.persistent_damage_groups}
            renderGroup={(group, damage, recovery) => {
              const type =
                damageTypes.find((type) => type.value === group.damage_type)?.label ??
                group.damage_type;
              const selected = group.sources.find(
                (source) => source.condition_id === group.selected_source_id,
              );
              return (
                <section
                  className="encounter-persistent-type"
                  aria-label={`${type} persistent damage`}
                >
                  <div className="encounter-persistent-entry">
                    <div
                      className="encounter-persistent-entry__source"
                      role="group"
                      aria-label={`${type} sources`}
                    >
                      <div className="encounter-persistent-heading">
                        <h4>{type}</h4>
                        {selected && (
                          <strong>
                            {selected.formula}
                            {selected.multiplier === "double"
                              ? " ×2"
                              : selected.multiplier === "half"
                                ? " ×½"
                                : ""}
                          </strong>
                        )}
                      </div>
                      <div className="encounter-persistent-sources">
                        {group.sources.map((source) => {
                          const condition = participant.conditions.find(
                            (c) => c.condition_id === source.condition_id,
                          );
                          const from = participants.find(
                            (p) =>
                              p.participant_key === condition?.source_participant_key,
                          )?.display_name;
                          const superseded =
                            source.condition_id !== group.selected_source_id;
                          if (
                            !superseded &&
                            !from &&
                            !condition?.duration &&
                            !condition?.note
                          )
                            return null;
                          return (
                            <div
                              key={source.condition_id.toString()}
                              className={
                                superseded
                                  ? "encounter-persistent-source--superseded"
                                  : undefined
                              }
                            >
                              {superseded && (
                                <span>
                                  {source.formula}
                                  {source.multiplier === "normal"
                                    ? ""
                                    : source.multiplier === "double"
                                      ? " ×2"
                                      : " ×½"}
                                  {superseded && (
                                    <span className="encounter-condition-meta">
                                      {" "}
                                      · Superseded
                                    </span>
                                  )}
                                </span>
                              )}
                              {(from || condition?.duration || condition?.note) && (
                                <div className="encounter-condition-meta">
                                  {[
                                    from && `From ${from}`,
                                    condition?.duration &&
                                      conditionDurationLabel(condition.duration),
                                    condition?.note,
                                  ]
                                    .filter(Boolean)
                                    .join(" · ")}
                                </div>
                              )}
                            </div>
                          );
                        })}
                      </div>
                    </div>
                    <div className="encounter-persistent-entry__damage">{damage}</div>
                  </div>
                  {recovery}
                </section>
              );
            }}
          />
        </>
      )}
    </section>
  );
}
