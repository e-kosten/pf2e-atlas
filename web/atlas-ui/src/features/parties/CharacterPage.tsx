import { Button } from "antd";
import { useNavigate } from "@tanstack/react-router";
import { useRef, useState } from "react";
import {
  CharacterRuleLinksModal,
  hasImportedRuleLinks,
  reviewRuleLinksLabel,
  type AbilityNavigation,
  type RuleLinksModalHandle,
} from "./CharacterRuleLinksModal";
import { charactersDestination } from "../../app/destinations";
import { restoreOverlayFocus } from "../../shared/ui/overlays/restoreOverlayFocus";
import { usePageTitle } from "../../shared/browser/usePageTitle";
import { DocumentIdentityHeader } from "../../shared/records/DocumentIdentityHeader";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { LoadingStatus } from "../../shared/ui/LoadingStatus";
import { useSavedWritesPaused } from "../../shared/feedback/SavedWritesPaused";
import { EntityActionsMenu } from "../../shared/ui/actions/EntityActionsMenu";
import { useDeleteCharacter } from "./useDeleteCharacter";
import { CharacterSheet } from "../../shared/characters/CharacterSheet";
import { CharacterEditor } from "./CharacterEditor";
import { CharacterMemberships } from "./CharactersPage";
import {
  characterQueryKey,
  useCharacter,
  useSavedAbilityLink,
} from "./characterQueries";
import { PathbuilderImport } from "./PathbuilderImport";
import type { PcReferenceView } from "../../generated/atlas";

export function CharacterPage({
  characterKey,
  navigation,
}: {
  characterKey: string;
  navigation: AbilityNavigation;
}) {
  const query = useCharacter(characterKey);
  usePageTitle(query.data?.name ?? "Character");
  return (
    <div className="directory-page character-workspace">
      <div className="character-workspace__document">
        {query.error && (
          <ErrorNotice
            title="Character could not load"
            error={query.error}
            action={<Button onClick={() => void query.refetch()}>Retry</Button>}
          />
        )}
        {query.isPending && <LoadingStatus label="Loading character…" />}
        {query.data && (
          <CharacterDocument
            key={characterKey}
            character={query.data}
            navigation={navigation}
            refreshCharacter={async () =>
              (await query.refetch()).data?.character_revision
            }
          />
        )}
        {query.data === null && <p>Character unavailable.</p>}
      </div>
    </div>
  );
}

function CharacterDocument({
  character,
  navigation,
  refreshCharacter,
}: {
  character: PcReferenceView;
  refreshCharacter: () => Promise<number | undefined>;
  navigation: AbilityNavigation;
}) {
  const actions = useRef<HTMLButtonElement>(null);
  const ruleLinks = useRef<RuleLinksModalHandle>(null);
  const importContent = useRef<HTMLDivElement>(null);
  const importSaved = useRef(false);
  const hasRules = hasImportedRuleLinks(character);
  const paused = useSavedWritesPaused();
  const link = useSavedAbilityLink(
    character,
    characterQueryKey(character.character_key),
  );
  const navigate = useNavigate();
  const deletion = useDeleteCharacter(() => navigate(charactersDestination()));
  const [edit, setEdit] = useState<{
    mode: "edit" | "import";
    baseline: PcReferenceView;
    opener: HTMLElement | null;
  }>();
  function show(mode: "edit" | "import", opener: HTMLElement | null = actions.current) {
    importSaved.current = false;
    opener?.focus({ preventScroll: true });
    setEdit({ mode, baseline: character, opener });
  }
  function closeEditor() {
    const closingDialog =
      importContent.current?.closest<HTMLElement>('[role="dialog"]');
    // The saved sheet can replace the import action after the dialog closes.
    const opener = importSaved.current ? null : edit?.opener;
    setEdit(undefined);
    restoreOverlayFocus(
      () => (opener?.isConnected ? opener : actions.current),
      closingDialog,
    );
  }
  return (
    <>
      <CharacterSheet
        renderHeader={(openDetails) => (
          <DocumentIdentityHeader
            title={character.name}
            headingLevel={1}
            classification={character.level == null ? "" : `Level ${character.level}`}
            actions={
              <EntityActionsMenu
                label="Character actions"
                trigger={actions}
                items={[
                  { key: "edit", label: "Edit name and level", disabled: paused },
                  {
                    key: "import",
                    label: "New import from Pathbuilder",
                    disabled: paused,
                  },
                  ...(hasRules
                    ? [{ key: "rule-links", label: reviewRuleLinksLabel }]
                    : []),
                  ...(openDetails
                    ? [{ key: "details", label: "Additional import details" }]
                    : []),
                  {
                    key: "delete",
                    label: "Delete character",
                    danger: true,
                    disabled: paused,
                  },
                ]}
                onAction={(key, opener) => {
                  if (key === "edit" || key === "import") {
                    show(key, opener);
                  } else if (key === "rule-links") {
                    ruleLinks.current?.review(opener);
                  } else if (key === "details") {
                    openDetails?.(opener);
                  } else {
                    deletion.confirmDelete(character, character.character_revision);
                  }
                }}
              />
            }
          >
            {character.parties.length > 0 && (
              <div className="character-secondary">
                Parties <CharacterMemberships parties={character.parties} />
              </div>
            )}
          </DocumentIdentityHeader>
        )}
        saved={character}
        onRuleTarget={(target) => ruleLinks.current?.find(target)}
        emptySheetAction={
          <Button
            type="primary"
            disabled={paused}
            onClick={(event) => show("import", event.currentTarget)}
          >
            Import from Pathbuilder
          </Button>
        }
        refreshCharacter={refreshCharacter}
      />
      <CharacterRuleLinksModal
        ref={ruleLinks}
        fallbackFocus={actions}
        navigation={navigation}
        doc={character}
        revision={character.character_revision}
        link={link}
        blocked={paused}
      />
      {deletion.dialog}
      {edit?.mode === "edit" && (
        <CharacterEditor
          character={edit.baseline}
          onClose={closeEditor}
          onSaved={closeEditor}
        />
      )}
      {edit?.mode === "import" && (
        <PathbuilderImport
          character={edit.baseline}
          contentRef={importContent}
          onClose={closeEditor}
          onSaved={() => {
            importSaved.current = true;
          }}
        />
      )}
    </>
  );
}
