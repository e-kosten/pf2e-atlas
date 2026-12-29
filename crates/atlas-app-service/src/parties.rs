use crate::{AppServiceError, AppServiceResult, AtlasAppService};
use atlas_app_model::{
    CreatePartyRequest, DeletePartyRequest, PartyEdit, PartyIndexView, PartyMemberInput,
    PartyMemberView, PartyMutationView, PartyView,
};

impl AtlasAppService {
    pub fn party_directory(&self) -> AppServiceResult<atlas_app_model::PartyDirectoryView> {
        self.with_state(|session| {
            let parties = session
                .local_state()?
                .parties()
                .directory()?
                .into_iter()
                .map(|p| atlas_app_model::PartySummaryView {
                    party_key: p.party_key,
                    name: p.name,
                    revision: p.revision,
                    member_count: p.member_count,
                })
                .collect();
            Ok(atlas_app_model::PartyDirectoryView { parties })
        })
    }
    pub fn parties(&self) -> AppServiceResult<PartyIndexView> {
        self.with_state(|session| {
            Ok(PartyIndexView {
                parties: session
                    .local_state()?
                    .parties()
                    .list()?
                    .into_iter()
                    .map(party_view)
                    .collect(),
            })
        })
    }
    pub fn create_party(&self, request: CreatePartyRequest) -> AppServiceResult<PartyView> {
        self.with_write(|session| {
            let state = session.local_state()?;
            let members = member_inputs(&state.characters(), request.members)?;
            Ok(party_view(state.parties().create(&request.name, &members)?))
        })
    }
    /// Browser edits carry the rest of the reviewed roster. CLI edits guard only
    /// explicitly named characters, with membership checked in this transaction.
    pub fn edit_party(
        &self,
        key: &str,
        revision: i64,
        edit: PartyEdit,
        reviewed: Option<Vec<PartyMemberInput>>,
    ) -> AppServiceResult<PartyView> {
        self.with_write(|session| {
            let state = session.local_state()?;
            let parties = state.parties();
            if matches!(edit, PartyEdit::Rename { .. })
                && reviewed.as_ref().is_some_and(|v| !v.is_empty())
            {
                return Err(AppServiceError::invalid_request(
                    "Renaming a party does not edit its members.",
                ));
            }
            if let PartyEdit::Rename { name } = edit {
                return Ok(party_view(parties.rename(key, revision, &name)?));
            }
            let current = parties.get_at_revision(key, revision)?;
            let mut guards: std::collections::HashMap<_, _> = current
                .members
                .iter()
                .map(|m| (m.character_key.as_str(), m.revision))
                .collect();
            let mut check = |character: &str, expected: i64| -> AppServiceResult<()> {
                let actual = guards.remove(character).ok_or_else(|| {
                    AppServiceError::invalid_request("Choose distinct characters from this party.")
                })?;
                if actual != expected {
                    return Err(atlas_local_state::LocalStateError::CharacterConflict.into());
                }
                Ok(())
            };
            match &edit {
                PartyEdit::Reorder { members } => {
                    for member in members {
                        check(&member.character_key, member.expected_character_revision)?;
                    }
                }
                PartyEdit::SetLevels { updates } => {
                    for item in updates {
                        check(&item.character_key, item.expected_character_revision)?;
                    }
                }
                _ => {}
            }
            if let Some(others) = reviewed {
                for member in others {
                    check(&member.character_key, member.expected_character_revision)?;
                }
                if !guards.is_empty() {
                    return Err(AppServiceError::invalid_request(
                        "Review the current party members before saving.",
                    ));
                }
            }
            let saved = match edit {
                PartyEdit::Rename { .. } => unreachable!(),
                PartyEdit::Append { members } => {
                    let inputs = member_inputs(&state.characters(), members)?;
                    parties.append_members(key, revision, &inputs)?;
                    parties.get(key)?
                }
                PartyEdit::Remove { character_keys } => {
                    parties.remove_members(key, revision, &character_keys)?
                }
                PartyEdit::Reorder { members } => {
                    let inputs = members
                        .into_iter()
                        .map(|m| atlas_local_state::PartyMemberInput {
                            character_key: m.character_key,
                        })
                        .collect::<Vec<_>>();
                    parties.reorder_members(key, revision, &inputs)?
                }
                PartyEdit::SetLevels { updates } => {
                    if updates.is_empty() {
                        return Err(AppServiceError::invalid_request(
                            "Choose at least one character whose level should change.",
                        ));
                    }
                    for item in updates {
                        state.characters().update_metadata(
                            &item.character_key,
                            item.expected_character_revision,
                            None,
                            Some(item.level),
                        )?;
                    }
                    parties.bump(key, revision)?;
                    parties.get(key)?
                }
            };
            Ok(party_view(saved))
        })
    }
    pub fn delete_party(
        &self,
        key: &str,
        request: DeletePartyRequest,
    ) -> AppServiceResult<PartyMutationView> {
        self.with_write(|session| {
            session
                .local_state()?
                .parties()
                .delete(key, request.expected_revision)?;
            Ok(PartyMutationView {
                party_key: key.into(),
            })
        })
    }
}
fn member_inputs(
    characters: &atlas_local_state::CharactersRead<'_>,
    members: Vec<atlas_app_model::PartyMemberInput>,
) -> AppServiceResult<Vec<atlas_local_state::PartyMemberInput>> {
    members
        .into_iter()
        .map(|m| {
            let character =
                characters.get_at_revision(&m.character_key, m.expected_character_revision)?;
            Ok(atlas_local_state::PartyMemberInput {
                character_key: character.character_key,
            })
        })
        .collect()
}
pub(crate) fn party_view(party: atlas_local_state::Party) -> PartyView {
    PartyView {
        party_key: party.party_key,
        name: party.name,
        revision: party.revision,
        members: party
            .members
            .into_iter()
            .map(|m| PartyMemberView {
                character_key: m.character_key,
                name: m.name,
                level: m.level,
                character_revision: m.revision,
                imported: m.imported,
            })
            .collect(),
    }
}
