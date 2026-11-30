use atlas_domain::RecordKey;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Deserialize, Serialize)]
pub struct PrerequisiteMappings {
    pub mappings: BTreeMap<String, RecordKey>,
    pub scoped: BTreeMap<RecordKey, BTreeMap<String, ScopedPrerequisiteMapping>>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ScopedPrerequisiteMapping {
    pub target: RecordKey,
    pub title: String,
}
