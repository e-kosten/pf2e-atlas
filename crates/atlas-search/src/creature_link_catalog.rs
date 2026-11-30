use atlas_domain::RecordKey;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CreatureLinkRecord {
    pub key: RecordKey,
    pub name: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CreatureCopyDeclaration {
    pub canonical: CreatureLinkRecord,
    pub copies: Vec<CreatureLinkRecord>,
    pub remaster: bool,
    pub source_note: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CreatureAdaptation {
    pub adapted: CreatureLinkRecord,
    pub template: CreatureLinkRecord,
    pub source_note: String,
}
