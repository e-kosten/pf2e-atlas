use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartyMemberView {
    pub character_key: String,
    pub character_revision: i64,
    pub imported: bool,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub level: Option<i64>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartyView {
    pub party_key: String,
    pub name: String,
    pub revision: i64,
    pub members: Vec<PartyMemberView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartyDirectoryView {
    pub parties: Vec<PartySummaryView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartySummaryView {
    pub party_key: String,
    pub name: String,
    pub revision: i64,
    pub member_count: u32,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartyIndexView {
    pub parties: Vec<PartyView>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartyMemberInput {
    pub character_key: String,
    pub expected_character_revision: i64,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreatePartyRequest {
    pub name: String,
    pub members: Vec<PartyMemberInput>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdatePartyRequest {
    pub expected_revision: i64,
    pub edit: PartyEdit,
    /// Revisions of unchanged members that were part of the browser review.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reviewed: Vec<PartyMemberInput>,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PartyEdit {
    Rename {
        name: String,
    },
    Append {
        members: Vec<PartyMemberInput>,
    },
    Remove {
        character_keys: Vec<String>,
    },
    Reorder {
        members: Vec<PartyMemberInput>,
    },
    SetLevels {
        updates: Vec<crate::CharacterLevelUpdate>,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeletePartyRequest {
    pub expected_revision: i64,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartyMutationView {
    pub party_key: String,
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AddEncounterPartyRequest {
    pub request_id: String,
    pub expected_encounter_revision: i64,
    pub characters: Vec<crate::CharacterRevision>,
    pub party_key: String,
    pub expected_revision: i64,
}
