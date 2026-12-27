//! The schedule lives on Additional Lore. Each provider supplies only the
//! subject, the source that establishes it and any independent extra choice.
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub restricted: Option<IncreaseRestriction>,
    pub inherit: Option<Inheritance>,
    pub alternative: Option<Alternative>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Inheritance {
    pub clause: String,
    pub via: Source,
    #[serde(default)]
    pub topics: Vec<String>,
    #[serde(default)]
    pub either: bool,
    pub extra: Option<Extra>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Extra {
    pub when: String,
    pub recipient: String,
    pub object: String,
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Written,
    Grant,
    Schedule,
    Background,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Alternative {
    pub clause: String,
    pub name: String,
    pub restriction: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct IncreaseRestriction {
    pub name: String,
    pub clause: String,
}
