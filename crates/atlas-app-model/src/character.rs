use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharacterPartyView {
    pub party_key: String,
    pub name: String,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharacterSummaryView {
    pub character_key: String,
    pub name: String,
    pub revision: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub level: Option<i64>,
    pub imported: bool,
    pub parties: Vec<CharacterPartyView>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharacterIndexView {
    pub characters: Vec<CharacterSummaryView>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharacterPartyTarget {
    pub party_key: String,
    pub expected_revision: i64,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreateCharacterRequest {
    pub request_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub party: Option<CharacterPartyTarget>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpdateCharacterRequest {
    pub expected_revision: i64,
    pub name: String,
    /// Omit to keep the current level, or send null to clear it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::field_edit::present_nullable"
    )]
    #[cfg_attr(feature = "openapi", schema(value_type = Option<i64>))]
    pub level: Option<Option<i64>>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeleteCharacterRequest {
    pub expected_revision: i64,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharacterMutationView {
    pub character_key: String,
    pub available: bool,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharacterRevision {
    pub character_key: String,
    pub expected_revision: i64,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CharacterLevelUpdate {
    pub character_key: String,
    pub expected_character_revision: i64,
    #[serde(deserialize_with = "Option::deserialize")]
    #[cfg_attr(feature = "openapi", schema(required))]
    pub level: Option<i64>,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddEncounterCharacterRequest {
    pub request_id: String,
    pub expected_encounter_revision: i64,
    pub source: EncounterCharacterSource,
}
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum EncounterCharacterSource {
    Existing {
        character_key: String,
        expected_character_revision: i64,
    },
    Manual {
        name: String,
        #[serde(default)]
        level: Option<i64>,
        #[serde(default)]
        max_hp: Option<i64>,
        #[serde(default)]
        initiative: Option<i64>,
    },
}

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EncounterCharacterMutationView {
    pub encounter_key: String,
    pub character_key: String,
    pub participant_key: String,
    pub available: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{from_value, json};

    #[test]
    fn encounter_character_add_accepts_only_current_source_fields() {
        let base = json!({"request_id":"join","expected_encounter_revision":0,
            "source":{"kind":"manual","name":"Scout"}});
        assert!(from_value::<AddEncounterCharacterRequest>(base.clone()).is_ok());
        let mut with_party = base.clone();
        with_party["party"] = serde_json::Value::Null;
        assert!(from_value::<AddEncounterCharacterRequest>(with_party).is_err());
        for source in [
            json!({"kind":"pathbuilder","json":"{}","expected_artifact_generation":"old"}),
            json!({"kind":"manual","name":"Scout","current_hp":9}),
            json!({"kind":"existing","character_key":"pc","expected_character_revision":0,"name":"ignored"}),
            json!({"kind":"existing","character_key":"pc"}),
        ] {
            let mut request = base.clone();
            request["source"] = source;
            assert!(from_value::<AddEncounterCharacterRequest>(request).is_err());
        }
    }
}
