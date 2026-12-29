import { useRouter } from "@tanstack/react-router";
import { retainsContextualDraft } from "../../app/desktopTabHistory";
import { literalInputProps } from "../../shared/ui/forms/literalInputProps";
import { isUnconfirmedMutation } from "../../api/apiError";
import { Button, Input, Space, Typography } from "antd";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useId, useRef, useState, type Ref } from "react";
import {
  getParty,
  getPreviewImportDetails,
  previewPathbuilderPc,
  savePathbuilderPc,
} from "../../api/atlasApi";
import type {
  PcReferenceView,
  PathbuilderPreviewView,
  PartyView,
  ImportChangesView,
} from "../../generated/atlas";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { useSavedWritesPaused } from "../../shared/feedback/SavedWritesPaused";
import { AtlasModal } from "../../shared/ui/overlays/AtlasModal";
import { refreshCharacters } from "./characterQueries";
import { CharacterSheet } from "../../shared/characters/CharacterSheet";
import { characterSectionLabels } from "../../shared/characters/CharacterSheetParts";
import {
  CharacterRuleLinksModal,
  reviewRuleLinksLabel,
  type AbilityLinkChange,
  type RuleLinksModalHandle,
} from "./CharacterRuleLinksModal";

type ImportReview = {
  view: PathbuilderPreviewView;
  json: string;
  party?: PartyView;
};

export function PathbuilderImport({
  party,
  character,
  contentRef,
  onClose,
  onSaved,
}: {
  party?: PartyView;
  character?: PcReferenceView;
  contentRef?: Ref<HTMLDivElement>;
  onClose: () => void;
  onSaved?: (key?: string) => void;
}) {
  const router = useRouter();
  const textareaId = useId();
  const [text, setText] = useState("");
  const [reviewing, setReviewing] = useState(false);
  const [review, setReview] = useState<{ data?: ImportReview; error?: Error }>({});
  const [closing, setClosing] = useState(false);
  const [ruleLinks, setRuleLinks] = useState<Record<string, string>>({});
  const [linksExpired, setLinksExpired] = useState(false);
  const reviewedGeneration = useRef<string>(undefined);
  const reviewVersion = useRef(0);
  const ruleLinksDialog = useRef<RuleLinksModalHandle>(null);
  const reviewLinksAction = useRef<HTMLButtonElement>(null);
  function closeImport() {
    reviewVersion.current += 1;
    ruleLinksDialog.current?.retire();
    setClosing(true);
  }
  const chooseLink = useMutation({
    mutationFn: async ({ abilityKey, selection, recordTitle }: AbilityLinkChange) => {
      const current = review.data;
      if (selection.kind !== "manual" || !recordTitle || !current) return;
      if (selection.expected_artifact_generation !== current.view.artifact_generation) {
        throw new Error(
          "Reference data changed. Review the character again before linking.",
        );
      }
      const version = reviewVersion.current;
      const next = { ...ruleLinks, [abilityKey]: selection.record_key };
      const view = await previewPathbuilderPc(current.json, character?.character_key, {
        rule_links: next,
        expected_artifact_generation: current.view.artifact_generation,
        expected_character_revision: current.view.character_revision,
      });
      if (version === reviewVersion.current) {
        setRuleLinks(next);
        setReview({ data: { ...current, view } });
      }
    },
  });
  const paused = useSavedWritesPaused();
  const client = useQueryClient();
  const preview = useMutation({
    mutationFn: async (json: string): Promise<ImportReview> => {
      reviewVersion.current += 1;
      const original = await previewPathbuilderPc(json, character?.character_key);
      const previous = review.data?.view;
      const sameReview =
        previous &&
        review.data?.json === json &&
        original.artifact_generation === previous.artifact_generation &&
        original.character_revision === previous.character_revision;
      const view =
        sameReview && Object.keys(ruleLinks).length
          ? await previewPathbuilderPc(json, character?.character_key, {
              rule_links: ruleLinks,
              expected_artifact_generation: original.artifact_generation,
              expected_character_revision: original.character_revision,
            })
          : original;
      const target = party ? await getParty(party.party_key) : undefined;
      return { view, json, party: target };
    },
    onSuccess: (next) => {
      const { view } = next;
      const generationChanged = reviewedGeneration.current !== view.artifact_generation;
      const revisionChanged =
        review.data?.view.character_revision !== view.character_revision;
      if (generationChanged || revisionChanged) {
        ruleLinksDialog.current?.retire();
        if (Object.keys(ruleLinks).length) setLinksExpired(true);
        setRuleLinks({});
      }
      reviewedGeneration.current = view.artifact_generation;
      chooseLink.reset();
      save.reset();
      setReview({ data: next });
      setReviewing(true);
    },
    onError: (error) => setReview((current) => ({ ...current, error })),
    retry: false,
  });
  const save = useMutation({
    retry: false,
    mutationFn: savePathbuilderPc,
    onError: () => void refreshCharacters(client, character?.character_key),
    onSuccess: async (saved) => {
      await refreshCharacters(client, saved.character_key);
      if (!saved.available) return;
      closeImport();
      onSaved?.(saved.character_key);
    },
  });
  const uncertain = Boolean(save.error && isUnconfirmedMutation(save.error));
  const canReview = Boolean(save.error && !isUnconfirmedMutation(save.error));
  const busy = preview.isPending || save.isPending || chooseLink.isPending;
  const canReviewLink = !busy && !uncertain;
  function commit() {
    if (uncertain && save.variables) {
      save.mutate(save.variables);
      return;
    }
    const reviewed = review.data;
    if (!reviewed) return;
    const fields = {
      json: text,
      expected_artifact_generation: reviewed.view.artifact_generation,
      rule_links: Object.keys(ruleLinks).length ? ruleLinks : undefined,
    };
    save.mutate({
      ...fields,
      request_id: crypto.randomUUID(),
      character_key: character?.character_key,
      expected_character_revision: reviewed.view.character_revision,
      party: reviewed.party && {
        party_key: reviewed.party.party_key,
        expected_revision: reviewed.party.revision,
      },
    });
  }
  const draft = review.data?.view;
  const sections = draft?.sections ?? [];
  const abilities = sections.flatMap((section) => section.abilities);
  const linked = abilities.filter(
    (ability) => ability.record_key && ability.record_title,
  ).length;
  const retainedManualCount = abilities.filter(
    (ability) => ability.manual && !ruleLinks[ability.ability_key],
  ).length;
  const commitLabel = character
    ? "Update character"
    : party
      ? "Add to party"
      : "Add character";
  return (
    <AtlasModal
      open={!closing}
      title={character ? "New import from Pathbuilder" : "Import from Pathbuilder"}
      width={reviewing ? 1060 : undefined}
      layout={reviewing ? "browse" : "form"}
      onCancel={closeImport}
      confirmDiscard={{
        when: () => Boolean(text.trim()),
        onDiscard: closeImport,
        retainsDraft: (from, to) =>
          reviewing &&
          !closing &&
          !busy &&
          retainsContextualDraft(
            router.history,
            from,
            to,
            (source, target) =>
              ruleLinksDialog.current?.retainsDraft(source, target) ?? false,
          ),
      }}
      afterClose={onClose}
      focusable={contentRef ? { focusTriggerAfterClose: false } : undefined}
      confirmLoading={busy}
      cancelButtonProps={{ disabled: busy }}
      closable={!busy}
      keyboard={!busy}
      mask={{ closable: !busy }}
      footer={(_, { CancelBtn }) =>
        reviewing ? (
          <Space wrap>
            <CancelBtn />
            <Button
              disabled={busy || uncertain}
              onClick={() => {
                ruleLinksDialog.current?.retire();
                setReviewing(false);
                save.reset();
              }}
            >
              Edit import
            </Button>
            <Button
              type="primary"
              loading={save.isPending}
              disabled={paused || busy || canReview || Boolean(review.error)}
              onClick={commit}
            >
              {uncertain ? "Retry to confirm" : commitLabel}
            </Button>
          </Space>
        ) : (
          <Space wrap>
            <CancelBtn />
            <Button
              type="primary"
              disabled={!text.trim() || busy}
              loading={preview.isPending ? { delay: 500 } : false}
              onClick={() => {
                save.reset();
                preview.mutate(text);
              }}
            >
              Continue
            </Button>
          </Space>
        )
      }
    >
      <div
        ref={contentRef}
        className={
          reviewing ? "character-import character-import--review" : "character-import"
        }
      >
        {!reviewing && (
          <div>
            {character && (
              <p>This import updates {character.name}’s saved build and abilities.</p>
            )}
            <label htmlFor={textareaId}>Pathbuilder JSON</label>
            <Input.TextArea
              {...literalInputProps}
              id={textareaId}
              className="character-import__json"
              value={text}
              rows={16}
              spellCheck={false}
              disabled={busy}
              onChange={(event) => {
                setText(event.target.value);
                setRuleLinks({});
                setReview({});
                setLinksExpired(false);
                reviewedGeneration.current = undefined;
                preview.reset();
                save.reset();
              }}
            />
          </div>
        )}
        {review.error ? (
          <ErrorNotice
            error={review.error}
            title="Could not review character"
            description={reviewing ? "The previous review is still shown." : undefined}
            action={
              reviewing ? (
                <Button
                  disabled={busy}
                  loading={preview.isPending ? { delay: 500 } : false}
                  onClick={() => preview.mutate(text)}
                >
                  Retry review
                </Button>
              ) : undefined
            }
          />
        ) : (
          save.error && (
            <ErrorNotice
              error={save.error}
              title="Could not save character"
              action={
                canReview ? (
                  <Button
                    loading={preview.isPending ? { delay: 500 } : false}
                    disabled={preview.isPending}
                    onClick={() => preview.mutate(text)}
                  >
                    Review latest changes
                  </Button>
                ) : undefined
              }
            />
          )
        )}
        {save.data && !save.data.available && (
          <p role="status">
            The character created by this request was deleted. Close this import to
            start a new one.
          </p>
        )}
        {reviewing && draft && (
          <section className="character-import-review" aria-label="Import review">
            <Typography.Title level={4}>
              {draft.name} · Level {draft.level}
            </Typography.Title>
            {character &&
              (draft.previous_name !== draft.name ||
                draft.previous_level !== draft.level) && (
                <p>
                  Current character {draft.previous_name ?? character.name}
                  {draft.previous_level !== undefined &&
                    ` · Level ${draft.previous_level}`}
                </p>
              )}
            {draft.changes && (
              <p>
                {draft.changes.sections.length > 0
                  ? `Changes in ${draft.changes.sections.length} sections. See Import summary for details.`
                  : draft.changes.had_sheet
                    ? draft.changes.additional_fields_changed.length > 0
                      ? "Additional import details changed. See Import summary for details."
                      : "No changes in the exported build."
                    : "This import adds the first saved character sheet."}
                {draft.changes.removed_corrections.length > 0 &&
                  ` ${draft.changes.removed_corrections.length} saved ${draft.changes.removed_corrections.length === 1 ? "link" : "links"} will be removed.`}
              </p>
            )}
            {retainedManualCount > 0 && (
              <p>
                {retainedManualCount} saved{" "}
                {retainedManualCount === 1 ? "link retained" : "links retained"}
              </p>
            )}
            <p>
              <span aria-live="polite">
                {linked} linked · {abilities.length - linked} unlinked
              </span>
              {abilities.length > 0 && (
                <Button
                  ref={reviewLinksAction}
                  type="link"
                  onClick={(event) =>
                    ruleLinksDialog.current?.review(event.currentTarget)
                  }
                >
                  {reviewRuleLinksLabel}
                </Button>
              )}
            </p>
            {linksExpired && (
              <p role="status">
                The character or Atlas rules changed. Choose your draft links again.
              </p>
            )}
            <CharacterSheet
              key={`${draft.artifact_generation}-${draft.character_revision ?? "new"}`}
              generation={draft.artifact_generation}
              onRuleTarget={(target) => ruleLinksDialog.current?.find(target)}
              sheet={draft.sheet}
              active={!closing}
              abilitySections={sections}
              priorDetailsChanged={Boolean(
                draft.changes?.additional_fields_changed.length,
              )}
              draftDetails={(signal) =>
                getPreviewImportDetails(
                  {
                    json: review.data!.json,
                    character_key: character?.character_key,
                    expected_character_revision: draft.character_revision,
                  },
                  signal,
                )
              }
              reviewSummary={
                <ImportSummary changes={draft.changes} sheet={draft.sheet} />
              }
            />
            <CharacterRuleLinksModal
              ref={ruleLinksDialog}
              fallbackFocus={reviewLinksAction}
              generation={draft.artifact_generation}
              active={!closing}
              onReviewImport={canReviewLink ? () => preview.mutate(text) : undefined}
              doc={{ imported: true, sections }}
              link={chooseLink}
              linkErrorAction={
                <Button
                  loading={preview.isPending ? { delay: 500 } : false}
                  disabled={!canReviewLink}
                  onClick={() => preview.mutate(text)}
                >
                  Review latest changes
                </Button>
              }
              blocked={busy || uncertain || canReview || Boolean(review.error)}
              review
            />
          </section>
        )}
      </div>
    </AtlasModal>
  );
}

function ImportSummary({
  changes,
  sheet,
}: {
  changes?: ImportChangesView;
  sheet: PathbuilderPreviewView["sheet"];
}) {
  return (
    <div className="character-import-summary">
      {changes ? (
        <>
          {!changes.had_sheet && (
            <p>
              This character has no previous sheet to compare. The import adds the first
              saved snapshot.
            </p>
          )}
          {changes.had_sheet &&
            changes.sections.length === 0 &&
            changes.additional_fields_changed.length === 0 && (
              <p>No changes in the exported build.</p>
            )}
          {changes.sections.map((section) => (
            <section key={section.label}>
              <h3>{section.label}</h3>
              {(
                [
                  ["Added", section.added],
                  ["Changed", section.changed],
                  ["Removed", section.removed],
                ] as const
              ).map(
                ([label, items]) =>
                  items.length > 0 && (
                    <details key={label}>
                      <summary>
                        {label} ({items.length})
                      </summary>
                      <ul>
                        {items.map((item, index) => (
                          <li key={`${item}-${index}`}>{item}</li>
                        ))}
                      </ul>
                    </details>
                  ),
              )}
            </section>
          ))}
          {changes.removed_corrections.length > 0 && (
            <section>
              <h3>Corrected links to be removed</h3>
              <ul>
                {changes.removed_corrections.map((label, index) => (
                  <li key={`${label}-${index}`}>{label}</li>
                ))}
              </ul>
            </section>
          )}
          {changes.additional_fields_changed.length > 0 && (
            <details>
              <summary>
                Changed additional details ({changes.additional_fields_changed.length})
              </summary>
              <p>Open Additional import details to review the affected values.</p>
              <ul>
                {changes.additional_fields_changed.map((field) => (
                  <li key={field}>{field}</li>
                ))}
              </ul>
            </details>
          )}
        </>
      ) : (
        <ul>
          {sheet.sections
            .filter((section) => section.groups.length > 0)
            .map((section) => {
              let entries = 0;
              for (const group of section.groups) {
                entries += group.rows.length;
                for (const rank of group.spell_ranks ?? []) {
                  for (const spell of [...rank.known, ...rank.prepared]) {
                    entries += spell.count;
                  }
                }
              }
              return (
                <li key={section.kind}>
                  {characterSectionLabels[section.kind]} {entries}{" "}
                  {entries === 1 ? "entry" : "entries"}
                </li>
              );
            })}
        </ul>
      )}
    </div>
  );
}
