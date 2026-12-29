import { characterKeys, invalidateSavedReads } from "../../shared/queries/savedQueries";
import { useReferenceQueryRetirement } from "../../shared/queries/useReferenceQueryRetirement";
import { refreshOpenEncounter } from "../encounters/encounterQueries";
import { Button, ConfigProvider, Select, Space, Typography } from "antd";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Fragment, useId, useRef, useState } from "react";
import { getEncounterPcReference, setEncounterPcReference } from "../../api/atlasApi";
import type { EncounterPcAssociation } from "../../generated/atlas";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { useSavedWritesPaused } from "../../shared/feedback/SavedWritesPaused";
import { referenceQueryMeta } from "../../shared/queries/referenceQueries";
import { LoadingStatus } from "../../shared/ui/LoadingStatus";
import { EntityActionsMenu } from "../../shared/ui/actions/EntityActionsMenu";
import { AtlasDrawer } from "../../shared/ui/overlays/AtlasDrawer";
import { useCharacters, useSavedAbilityLink } from "./characterQueries";
import type { EncounterSheetHp } from "../../shared/characters/CharacterStatus";
import { CharacterSheet } from "../../shared/characters/CharacterSheet";
import {
  CharacterRuleLinksModal,
  hasImportedRuleLinks,
  reviewRuleLinksLabel,
  type RuleLinksModalHandle,
} from "./CharacterRuleLinksModal";

type EncounterLocation = {
  encounterKey: string;
  participantKey: string;
  revision: number;
};

const getPopupContainer = (trigger?: HTMLElement) =>
  trigger?.closest<HTMLElement>(".pc-character-drawer-root") ?? document.body;
export function PcCharacterDrawer({
  location,
  encounterHp,
  name,
  opener,
  onClose,
}: {
  location: EncounterLocation;
  encounterHp: EncounterSheetHp;
  name: string;
  opener?: HTMLElement | null;
  onClose?: () => void;
}) {
  const client = useQueryClient();
  const titleId = useId();
  const actions = useRef<HTMLButtonElement>(null);
  const association = useRef<HTMLButtonElement>(null);
  const ruleLinks = useRef<RuleLinksModalHandle>(null);
  const paused = useSavedWritesPaused();
  const [closing, setClosing] = useState(false);
  const [editingAssociation, setEditingAssociation] = useState(false);
  const [memberKey, setMemberKey] = useState<string>();
  const queryKey = [
    ...characterKeys.pc,
    "encounter",
    location.encounterKey,
    location.participantKey,
    location.revision,
  ];
  const reference = useQuery({
    queryKey,
    queryFn: async ({ signal }) =>
      (
        await getEncounterPcReference(
          location.encounterKey,
          location.participantKey,
          signal,
        )
      ).reference ?? null,
    retry: false,
    meta: referenceQueryMeta,
  });
  useReferenceQueryRetirement(queryKey);
  const doc = reference.data;
  const characters = useCharacters(editingAssociation);
  const save = useSavedAbilityLink(doc);
  const attach = useMutation({
    retry: false,
    mutationFn: ({
      encounter,
      association,
    }: {
      encounter: EncounterLocation;
      association: EncounterPcAssociation;
    }) =>
      setEncounterPcReference(encounter.encounterKey, encounter.participantKey, {
        expected_encounter_revision: encounter.revision,
        association,
      }),
    onSettled: async (_receipt, _error, { encounter }) => {
      ruleLinks.current?.retire();
      await Promise.all([
        invalidateSavedReads(
          client,
          ({ queryKey }) =>
            queryKey[0] === "pc-reference" &&
            queryKey[2] === encounter.encounterKey &&
            queryKey[3] === encounter.participantKey,
        ),
        refreshOpenEncounter(client, encounter.encounterKey),
      ]);
      setEditingAssociation(false);
    },
  });

  const saving = save.isPending || attach.isPending;
  const busy = saving || reference.isError || reference.isFetching;
  const associationOptions = characters.data?.characters.map((character) => ({
    value: character.character_key,
    label: [
      character.name,
      character.level !== undefined && `Level ${character.level}`,
      ...character.parties.map((party) => party.name),
    ]
      .filter(Boolean)
      .join(" · "),
  }));
  function associationControls(openDetails?: (opener: HTMLElement) => void) {
    return (
      <div className="pc-character-drawer__association">
        {reference.isPending && <LoadingStatus label="Loading PC reference…" />}
        {doc !== undefined && (
          <Space wrap>
            {doc?.level !== undefined && (
              <Typography.Text type="secondary">Level {doc.level}</Typography.Text>
            )}
            <Button
              ref={association}
              disabled={paused || busy}
              onClick={() => {
                setMemberKey(doc?.character_key);
                setEditingAssociation(!editingAssociation);
              }}
            >
              {doc ? "Change character" : "Attach to character"}
            </Button>
            {doc && (
              <Button
                disabled={paused || busy}
                onClick={() =>
                  attach.mutate({
                    encounter: location,
                    association: { kind: "detach" },
                  })
                }
              >
                Detach
              </Button>
            )}
            {(hasImportedRuleLinks(doc) || openDetails) && (
              <EntityActionsMenu
                label="Character actions"
                trigger={actions}
                items={[
                  ...(hasImportedRuleLinks(doc)
                    ? [{ key: "rule-links", label: reviewRuleLinksLabel }]
                    : []),
                  ...(openDetails
                    ? [{ key: "details", label: "Additional import details" }]
                    : []),
                ]}
                disabled={busy}
                onAction={(key, opener) => {
                  if (key === "details") openDetails?.(opener);
                  else ruleLinks.current?.review(opener);
                }}
              />
            )}
          </Space>
        )}
        {editingAssociation && (
          <>
            {characters.error && (
              <ErrorNotice error={characters.error} title="Could not load characters" />
            )}
            <Space wrap>
              <Select
                aria-label="Character"
                placeholder="Choose a character"
                options={associationOptions}
                value={memberKey}
                onChange={setMemberKey}
                loading={characters.isPending}
                style={{ minWidth: "14rem" }}
              />
              <Button
                type="primary"
                disabled={paused || !memberKey || busy}
                onClick={() => {
                  if (memberKey)
                    attach.mutate({
                      encounter: location,
                      association: { kind: "attach", character_key: memberKey },
                    });
                }}
              >
                Attach
              </Button>
            </Space>
          </>
        )}
      </div>
    );
  }

  return (
    <AtlasDrawer
      open={!closing}
      aria-labelledby={titleId}
      onClose={() => {
        ruleLinks.current?.retire();
        setClosing(true);
      }}
      closable={!saving}
      keyboard={!saving}
      mask={{ closable: !busy }}
      afterOpenChange={(open) => {
        if (!open) {
          onClose?.();
          opener?.focus({ preventScroll: true });
        }
      }}
      size="min(1080px, 100vw)"
      title={
        <span id={titleId} className="pc-character-drawer__title">
          {doc?.name ?? name}
        </span>
      }
      focusable={{ focusTriggerAfterClose: false }}
      classNames={{ root: "pc-character-drawer-root" }}
      styles={{
        root: { overflow: "hidden", pointerEvents: "auto" },
        body: {
          display: "flex",
          flexDirection: "column",
          gap: 12,
          minHeight: 0,
          overflowY: "auto",
        },
      }}
      drawerRender={(content) => (
        <ConfigProvider getPopupContainer={getPopupContainer}>{content}</ConfigProvider>
      )}
    >
      {reference.error && (
        <ErrorNotice
          error={reference.error}
          title="Could not load PC reference"
          action={<Button onClick={() => void reference.refetch()}>Retry</Button>}
        />
      )}
      {attach.error && (
        <ErrorNotice error={attach.error} title="Could not update character link" />
      )}
      {!doc && associationControls()}
      {doc && (
        <Fragment key={doc.character_key}>
          <CharacterSheet
            saved={doc}
            renderHeader={associationControls}
            fallbackFocus={association}
            encounterHp={encounterHp}
            refreshCharacter={async () =>
              (await reference.refetch()).data?.character_revision
            }
            active={!closing}
            onRuleTarget={(target) => ruleLinks.current?.find(target)}
          />
          <CharacterRuleLinksModal
            ref={ruleLinks}
            fallbackFocus={actions}
            active={!closing}
            revision={doc.character_revision}
            doc={doc}
            link={save}
            blocked={
              paused || attach.isPending || reference.isError || reference.isFetching
            }
          />
        </Fragment>
      )}
    </AtlasDrawer>
  );
}
