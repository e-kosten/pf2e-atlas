use super::reference::{
    MAX_PC_ABILITIES, MAX_PC_ABILITY_LABEL, PcAbility, PcAbilityKind, PcReference,
};
use crate::{LocalStateError, LocalStateResult};
use atlas_domain::normalize_record_name;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::value::RawValue;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};

const MAX_PATHBUILDER_EXPORT_BYTES: usize = 512 * 1024;

/// The original accepted JSON. Its fields may include private player data.
#[derive(Serialize)]
#[serde(transparent)]
pub struct PathbuilderSource {
    json: String,
    #[serde(skip)]
    authored: PathbuilderCharacter,
}

/// A current import or an older shape accepted exclusively for receipt recovery.
pub enum PathbuilderImport {
    Current(PathbuilderSource),
    Legacy(PathbuilderCharacter),
}

impl PathbuilderImport {
    pub fn new(json: &str) -> LocalStateResult<Self> {
        let envelope = read_envelope(json)?;
        let current = envelope.is_current(json);
        let authored = envelope.authored()?;
        Ok(if current {
            Self::Current(PathbuilderSource {
                json: json.to_owned(),
                authored,
            })
        } else {
            Self::Legacy(authored)
        })
    }

    pub fn authored(&self) -> &PathbuilderCharacter {
        match self {
            Self::Current(source) => source.authored(),
            Self::Legacy(authored) => authored,
        }
    }

    pub fn current(&self) -> Option<&PathbuilderSource> {
        match self {
            Self::Current(source) => Some(source),
            Self::Legacy(_) => None,
        }
    }

    pub fn into_source(self) -> LocalStateResult<PathbuilderSource> {
        match self {
            Self::Current(source) => Ok(source),
            Self::Legacy(_) => Err(invalid_export()),
        }
    }
}

#[derive(Deserialize)]
struct Envelope<'a> {
    success: bool,
    #[serde(borrow)]
    build: &'a RawValue,
}

impl Envelope<'_> {
    fn is_current(&self, json: &str) -> bool {
        json.trim_start().starts_with('{') && self.build.get().starts_with('{')
    }

    fn authored(&self) -> LocalStateResult<PathbuilderCharacter> {
        let build = serde_json::from_str(self.build.get()).map_err(|_| invalid_export())?;
        authored_reference(self.success, build)
    }
}

fn invalid_export() -> LocalStateError {
    LocalStateError::InvalidParty("Paste a complete Pathbuilder character JSON export.")
}

fn read_envelope(json: &str) -> LocalStateResult<Envelope<'_>> {
    check_size(json)?;
    serde_json::from_str(json).map_err(|_| invalid_export())
}

impl PathbuilderSource {
    pub fn new(json: String) -> LocalStateResult<Self> {
        let authored = Self::preview(&json)?;
        Ok(Self { json, authored })
    }

    pub fn json(&self) -> &str {
        &self.json
    }

    pub fn authored(&self) -> &PathbuilderCharacter {
        &self.authored
    }

    /// Read the authored reference from a current, object-shaped export.
    pub fn preview(json: &str) -> LocalStateResult<PathbuilderCharacter> {
        let envelope = read_envelope(json)?;
        if !envelope.is_current(json) {
            return Err(invalid_export());
        }
        envelope.authored()
    }

    pub(crate) fn verify_reference(&self, reference: &PcReference) -> LocalStateResult<()> {
        let actual = &reference.abilities;
        let expected = &self.authored.reference.abilities;
        if actual.len() != expected.len()
            || actual.iter().zip(expected).any(|(a, e)| {
                a.key != e.key || a.kind != e.kind || a.label != e.label || a.choice != e.choice
            })
        {
            return Err(LocalStateError::InvalidParty(
                "Saved Pathbuilder export and rule reference do not match.",
            ));
        }
        Ok(())
    }
}

impl std::fmt::Debug for PathbuilderSource {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PathbuilderSource")
            .finish_non_exhaustive()
    }
}

impl<'de> Deserialize<'de> for PathbuilderSource {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug)]
pub struct PathbuilderCharacter {
    pub name: String,
    pub level: i64,
    pub reference: PcReference,
}

pub struct PathbuilderFeat {
    pub name: String,
    pub choice: Option<String>,
    pub category: String,
    level: serde_json::Number,
}

impl PathbuilderFeat {
    pub const REQUIRED_FIELDS: usize = 4;

    pub fn from_row(row: &[Box<RawValue>]) -> LocalStateResult<Self> {
        let malformed =
            || LocalStateError::InvalidParty("A feat in the Pathbuilder export is incomplete.");
        let [name, choice, category, level, ..] = row else {
            return Err(malformed());
        };
        let name = serde_json::from_str(name.get()).map_err(|_| malformed())?;
        let category = serde_json::from_str(category.get()).map_err(|_| malformed())?;
        let level = serde_json::from_str(level.get()).map_err(|_| malformed())?;
        let choice = serde_json::from_str(choice.get()).map_err(|_| {
            LocalStateError::InvalidParty("A feat option in the Pathbuilder export is invalid.")
        })?;
        Ok(Self {
            name,
            choice,
            category,
            level,
        })
    }

    pub fn kind(&self) -> PcAbilityKind {
        if self.category == "Heritage" {
            PcAbilityKind::Heritage
        } else {
            PcAbilityKind::Feat
        }
    }

    pub fn acquired_level(&self) -> Option<i64> {
        self.level.as_i64()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Build {
    name: String,
    level: i64,
    feats: Vec<Vec<Box<RawValue>>>,
    specials: Vec<String>,
    spell_casters: Vec<Caster>,
    #[serde(default)]
    focus: BTreeMap<String, BTreeMap<String, Focus>>,
}

#[derive(Deserialize)]
struct Caster {
    spells: Vec<SpellRank>,
    #[serde(default)]
    prepared: Vec<SpellRank>,
}

#[derive(Deserialize)]
struct SpellRank {
    list: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Focus {
    #[serde(default)]
    focus_cantrips: Vec<String>,
    #[serde(default)]
    focus_spells: Vec<String>,
}

fn check_size(source: &str) -> LocalStateResult<()> {
    if source.len() > MAX_PATHBUILDER_EXPORT_BYTES {
        return Err(LocalStateError::InvalidParty(
            "The Pathbuilder export is too large.",
        ));
    }
    Ok(())
}

fn authored_reference(success: bool, build: Build) -> LocalStateResult<PathbuilderCharacter> {
    let name = build.name.trim();
    if !success || name.is_empty() || name.chars().count() > 255 || !(1..=20).contains(&build.level)
    {
        return Err(LocalStateError::InvalidParty(
            "The export must contain a character name and a level from 1 to 20.",
        ));
    }
    let mut abilities = Abilities::default();
    for row in &build.feats {
        let feat = PathbuilderFeat::from_row(row)?;
        abilities.push(feat.kind(), &feat.name, feat.choice.as_deref())?;
    }
    for label in &build.specials {
        abilities.push(PcAbilityKind::Special, label, None)?;
    }
    for caster in &build.spell_casters {
        for rank in caster.spells.iter().chain(&caster.prepared) {
            for spell in &rank.list {
                abilities.push(PcAbilityKind::Spell, spell, None)?;
            }
        }
    }
    for focus in build.focus.values().flat_map(BTreeMap::values) {
        for spell in focus.focus_cantrips.iter().chain(&focus.focus_spells) {
            abilities.push(PcAbilityKind::FocusSpell, spell, None)?;
        }
    }
    Ok(PathbuilderCharacter {
        name: name.into(),
        level: build.level,
        reference: PcReference {
            abilities: abilities.items,
        },
    })
}

#[derive(Default)]
struct Abilities {
    items: Vec<PcAbility>,
    keys: HashSet<String>,
}

impl Abilities {
    fn push(
        &mut self,
        kind: PcAbilityKind,
        label: &str,
        choice: Option<&str>,
    ) -> LocalStateResult<()> {
        let label = label.trim();
        let choice = choice.map(str::trim).filter(|value| !value.is_empty());
        if label.is_empty() || label.eq_ignore_ascii_case("not selected") || label == "undefined" {
            return Ok(());
        }
        if label.chars().count() > MAX_PC_ABILITY_LABEL
            || choice.is_some_and(|value| value.chars().count() > MAX_PC_ABILITY_LABEL)
        {
            return Err(LocalStateError::InvalidParty(
                "An ability name or option in the Pathbuilder export is too long.",
            ));
        }
        let parts = [
            kind.as_str().to_owned(),
            normalize_record_name(label),
            choice.map(normalize_record_name).unwrap_or_default(),
        ];
        let mut digest = Sha256::new();
        for part in parts {
            digest.update((part.len() as u64).to_be_bytes());
            digest.update(part);
        }
        let key = format!("{:x}", digest.finalize());
        if self.keys.insert(key.clone()) {
            if self.items.len() == MAX_PC_ABILITIES {
                return Err(LocalStateError::InvalidParty(
                    "The Pathbuilder export contains too many abilities.",
                ));
            }
            self.items.push(PcAbility {
                key,
                label: label.into(),
                choice: choice.map(str::to_owned),
                kind,
                automatic: None,
                ambiguous: false,
                manual: None,
            });
        }
        Ok(())
    }
}
