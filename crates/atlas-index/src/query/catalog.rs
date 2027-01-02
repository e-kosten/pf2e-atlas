use super::prerequisites::PrerequisiteKind;
use atlas_domain::query::{
    ATTRIBUTE_PREREQUISITES, CASTING_PREREQUISITE_SPELL, CASTING_PREREQUISITES,
    COMPANION_PREREQUISITE_CATEGORY, COMPANION_PREREQUISITES, PROFICIENCY_GRANTS,
    PROGRESSION_EFFECT_CONTRIBUTOR, PROGRESSION_EFFECT_TARGET, PROGRESSION_EFFECTS,
    QueryChoiceGroup, QueryValueDiscovery, SKILL_PREREQUISITES,
};
use atlas_domain::root_kind::{JOURNAL_PACK_PREFIX, ROOT_KINDS};
use atlas_domain::{QueryCapability, QueryFieldDefinition, QueryFieldType, QueryLimits};
use atlas_foundry_model::generated::*;
use serde::de::{self, DeserializeOwned};
use std::{fmt, sync::OnceLock};

pub const QUERY_CAPABILITY_VERSION: u32 = 29;
const ACTORS: &[&str] = &[
    "npc",
    "hazard",
    "character",
    "army",
    "vehicle",
    "loot",
    "familiar",
    "party",
];
const ACTOR_LEVELS: &[&str] = &["npc", "hazard", "character", "army", "vehicle", "loot"];
const IWR: &[&str] = &["npc", "hazard", "character", "army", "vehicle"];
const PHYSICAL: &[&str] = &[
    "ammo",
    "armor",
    "backpack",
    "book",
    "consumable",
    "equipment",
    "shield",
    "treasure",
    "weapon",
];
const ITEMS: &[&str] = &[
    "action",
    "affliction",
    "ancestry",
    "ammo",
    "armor",
    "background",
    "book",
    "campaignFeature",
    "class",
    "condition",
    "consumable",
    "backpack",
    "deity",
    "effect",
    "equipment",
    "feat",
    "heritage",
    "kit",
    "lore",
    "melee",
    "shield",
    "spell",
    "spellcastingEntry",
    "treasure",
    "weapon",
];
const ITEM_TRAITS: &[&str] = &[
    "action",
    "affliction",
    "ancestry",
    "ammo",
    "armor",
    "background",
    "book",
    "campaignFeature",
    "condition",
    "consumable",
    "backpack",
    "effect",
    "equipment",
    "feat",
    "heritage",
    "kit",
    "melee",
    "shield",
    "spell",
    "treasure",
    "weapon",
];
const ITEM_RARITY: &[&str] = &[
    "ancestry",
    "ammo",
    "armor",
    "background",
    "book",
    "class",
    "consumable",
    "backpack",
    "equipment",
    "feat",
    "heritage",
    "shield",
    "spell",
    "treasure",
    "weapon",
];

/// Immediate embedded source members. Membership is an executable catalog contract,
/// independent of parent kind filters and never recursive or reference traversal.
struct EmbeddedCollection {
    path: &'static str,
    members: &'static [&'static str],
    label: &'static str,
}
const EMBEDDED_COLLECTIONS: &[EmbeddedCollection] = &[
    EmbeddedCollection {
        path: "embedded.spells",
        members: &["spell"],
        label: "Spells",
    },
    EmbeddedCollection {
        path: "embedded.equipment",
        members: PHYSICAL,
        label: "Equipment",
    },
    EmbeddedCollection {
        path: "embedded.abilities",
        members: &["action"],
        label: "Abilities",
    },
    EmbeddedCollection {
        path: "embedded.afflictions",
        members: &["affliction"],
        label: "Afflictions",
    },
    EmbeddedCollection {
        path: "embedded.ancestries",
        members: &["ancestry"],
        label: "Ancestries",
    },
    EmbeddedCollection {
        path: "embedded.backgrounds",
        members: &["background"],
        label: "Backgrounds",
    },
    EmbeddedCollection {
        path: "embedded.campaign_features",
        members: &["campaignFeature"],
        label: "Campaign Features",
    },
    EmbeddedCollection {
        path: "embedded.classes",
        members: &["class"],
        label: "Classes",
    },
    EmbeddedCollection {
        path: "embedded.conditions",
        members: &["condition"],
        label: "Conditions",
    },
    EmbeddedCollection {
        path: "embedded.deities",
        members: &["deity"],
        label: "Deities",
    },
    EmbeddedCollection {
        path: "embedded.effects",
        members: &["effect"],
        label: "Effects",
    },
    EmbeddedCollection {
        path: "embedded.feats",
        members: &["feat"],
        label: "Feats",
    },
    EmbeddedCollection {
        path: "embedded.heritages",
        members: &["heritage"],
        label: "Heritages",
    },
    EmbeddedCollection {
        path: "embedded.kits",
        members: &["kit"],
        label: "Kits",
    },
    EmbeddedCollection {
        path: "embedded.lore",
        members: &["lore"],
        label: "Lore",
    },
    EmbeddedCollection {
        path: "embedded.strikes",
        members: &["melee"],
        label: "Strikes",
    },
    EmbeddedCollection {
        path: "embedded.spellcasting_entries",
        members: &["spellcastingEntry"],
        label: "Spellcasting Entries",
    },
];
pub(super) fn embedded_label(path: &str) -> Option<&'static str> {
    EMBEDDED_COLLECTIONS
        .iter()
        .find(|c| c.path == path)
        .map(|c| c.label)
}
pub(super) fn is_embedded_scope(scope: Option<&str>) -> bool {
    scope.is_some_and(|s| EMBEDDED_COLLECTIONS.iter().any(|c| c.path == s))
}

/// The generated Deserialize implementation supplies its declared variants via
/// Serde's public Error interface. No corpus vocabulary or manual enum copy.
#[derive(Debug)]
struct EnumChoices(Vec<String>);
impl fmt::Display for EnumChoices {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "generated enum metadata probe")
    }
}
impl std::error::Error for EnumChoices {}
impl de::Error for EnumChoices {
    fn custom<T: fmt::Display>(_: T) -> Self {
        Self(Vec::new())
    }
    fn unknown_variant(_: &str, variants: &'static [&'static str]) -> Self {
        Self(variants.iter().map(|s| (*s).to_owned()).collect())
    }
}
fn choices<T: DeserializeOwned>() -> Result<Vec<String>, String> {
    match T::deserialize(de::value::StrDeserializer::<EnumChoices>::new("\0")) {
        Err(EnumChoices(values)) if !values.is_empty() => Ok(values),
        _ => Err(format!(
            "catalog requires a generated closed string enum; {} did not provide variants",
            std::any::type_name::<T>()
        )),
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Binding {
    RootKind,
    Common {
        column: &'static str,
        known: bool,
    },
    Family {
        table: &'static str,
        column: &'static str,
        physical_child: bool,
    },
    Set {
        parent: Box<Binding>,
        table: &'static str,
        owner: &'static str,
        kind: Option<&'static str>,
    },
    Collection {
        parent: Box<Binding>,
        table: &'static str,
        owner: &'static str,
        kind: Option<&'static str>,
    },
    Embedded {
        members: &'static [&'static str],
    },
    UnitPriceGp,
    EmbeddedKind {
        members: &'static [&'static str],
    },
    Member {
        column: &'static str,
    },
    ProficiencyGrants,
    ProgressionEffects,
    OutcomeMember {
        column: &'static str,
    },
    Prerequisites(PrerequisiteKind),
    PrerequisiteMember {
        column: &'static str,
    },
    Traits,
    Cantrip,
    LevelOrRank,
    HasDescription,
    HasPrerequisites,
    HasDependents,
    HasProgression,
    Duration {
        unit: &'static str,
    },
    SpellDuration {
        unit: &'static str,
        maximum: bool,
    },
    SpellCastActions,
    SpellDefenses {
        saves_only: bool,
    },
    SpellEffect {
        kind: &'static str,
    },
    SpellDamageTypes,
}
#[derive(Debug, Clone)]
pub(crate) struct Descriptor {
    pub definition: QueryFieldDefinition,
    pub binding: Binding,
}
impl Descriptor {
    pub(super) fn supports_rank_bounds(&self) -> bool {
        matches!(
            self.binding,
            Binding::PrerequisiteMember { column: "rank" }
                | Binding::OutcomeMember { column: "rank" }
        )
    }
}
fn field(
    path: &str,
    ty: QueryFieldType,
    families: &[&str],
    binding: Binding,
    enum_choices: Vec<String>,
    unit: Option<&str>,
) -> Descriptor {
    let operators = match ty {
        QueryFieldType::String => vec!["eq", "neq", "in"],
        QueryFieldType::Number => vec!["eq", "neq", "lt", "lte", "gt", "gte", "between"],
        QueryFieldType::Boolean => vec!["eq", "neq"],
        QueryFieldType::Set => vec!["includes", "includes_any", "includes_all", "excludes_any"],
        QueryFieldType::Collection => vec!["exists"],
    }
    .into_iter()
    .chain(["state"])
    .map(str::to_owned)
    .collect();
    Descriptor {
        definition: QueryFieldDefinition {
            id: path.to_owned(),
            path: path.to_owned(),
            scope: None,
            field_type: ty,
            label: std::string::String::new(),
            family_types: families.iter().map(|f| (*f).to_owned()).collect(),
            units: unit.map(str::to_owned),
            basis: match path {
                atlas_domain::query::RECORD_KEY => "exact, case-sensitive pack:id of a standalone record",
                "kind" => "select a standalone group, exact kind, or journal_pack/<pack-id>; discover journal packs with atlas filters values --field kind",
                "has_prerequisites" => "at least one listed prerequisite clause, including unresolved clauses",
                "has_progression" => "record participates in a verified progression relationship",
                "has_dependents" => "at least one resolved incoming prerequisite link",
                "has_description" => "nonempty prepared description on the record itself, or readable journal page text; uses the artifact content audience",
                "level_or_rank" => "authored spell rank and rank state for spells; authored record level and level state for other applicable families; no fallback from unavailable rank",
                "physical.unit_price_gp" => "authored coin value divided by authored per; denomination omissions=0, per omission=1; converted from copper to gp",
                "physical.bulk" => "authored normal Bulk; 0 negligible, 0.1 Light; no encumbrance or per-individual adjustment",
                "shield.broken_threshold" => "half positive authored maximum HP, rounded down; no rune preparation; zero maximum is not applicable",
                "weapon.damage.die_faces" => "authored base damage die faces; an empty die is not applicable",
                "spell.casting_form" => "upstream trim/lowercase glyph lookup; unmatched authored time is other",
                "spell.cast_actions" => "listed base and override casting costs for non-ritual spells",
                "spell.focus" => "authored focus OR cantrip with known-empty traditions",
                "spell.ritual" => "typed ritual object true; explicit null false; omission unavailable",
                "heritage.versatile" => "typed ancestry object false; explicit null true; omission unavailable",
                "defenses.immunities" | "defenses.weaknesses" | "defenses.resistances" => "authored collection; omission-only empty default inside known system/attributes",
                p if p.starts_with("effect.duration.") => "authored duration in the selected fixed unit; other known units not applicable",
                "background.restricted_attribute_boosts" => "attributes offered by authored fixed or limited-choice boost slots",
                "background.has_free_attribute_boost" => "a standard authored boost slot listing all six attributes",
                "background.skill_training" => "starting skills granted directly or available through a verified training choice",
                PROGRESSION_EFFECTS => "verified non-proficiency changes. Target, contributor, operation, selection, duration, timing, earliest level and explicit stage level refer to the same outcome. Negation means no matching indexed outcome",
                PROFICIENCY_GRANTS => "verified possible proficiency outcomes, including choices and temporary benefits. Negation means no matching indexed outcome",
                SKILL_PREREQUISITES => "modeled named skill and unrestricted skill prerequisites, including alternatives",
                ATTRIBUTE_PREREQUISITES => "modeled attribute modifier requirements, including alternatives",
                CASTING_PREREQUISITES => "modeled authored casting requirements, including alternatives",
                COMPANION_PREREQUISITES => "modeled authored companion requirements, including alternatives",
                "ancestry.default_boosts" => "named choices in authored default restricted boost slots",
                "ancestry.default_flaws" => "named choices in authored default attribute flaw slots",
                "class.key_attributes" => "attributes named on the base class",
                "deity.sanctification.requirement" => "authored optional or required sanctification, or none for explicit null",
                "hazard.disable_skills" => "canonical skills in audience-visible check tags in the Disable field",
                "spell.cast_range" => "explicit authored casting distance in feet, including touch-or-distance alternatives",
                "spell.touch_range" => "explicit authored touch range, including touch-or-distance alternatives",
                "spell.recorded_defenses" | "spell.saving_throws" => "Foundry defense fields and non-ritual Attack spell AC default",
                "spell.deals_damage" | "spell.heals_hp" | "spell.damage_types" => "effective damage and healing entries at base rank, including authored casting forms",
                "spell.duration.kind" => "normalized authored base duration",
                p if p.starts_with("spell.maximum_duration.") => "explicit base duration cap; calendar units compare within the authored unit",
                p if p.starts_with("spell.duration.") => "fixed base duration; calendar units compare within the authored unit",
                _ => "authored source; known values only",
            }.to_owned(),
            value_discovery: match ty {
                QueryFieldType::Number => QueryValueDiscovery::NumericStatistics,
                QueryFieldType::Boolean => QueryValueDiscovery::BooleanCounts,
                QueryFieldType::Collection => QueryValueDiscovery::CollectionStates,
                _ if enum_choices.is_empty() => QueryValueDiscovery::OpenValues,
                _ => QueryValueDiscovery::ClosedChoices,
            },
            choices: enum_choices,
            choice_groups: Vec::new(),
            operators,
            examples: vec![format!("availability[\"{path}\"] == \"value\"")],
        },
        binding,
    }
}
fn common(column: &'static str) -> Binding {
    Binding::Common {
        column,
        known: false,
    }
}
fn family(table: &'static str, column: &'static str) -> Binding {
    Binding::Family {
        table,
        column,
        physical_child: false,
    }
}
fn set(
    parent: Binding,
    table: &'static str,
    owner: &'static str,
    kind: Option<&'static str>,
) -> Binding {
    Binding::Set {
        parent: Box::new(parent),
        table,
        owner,
        kind,
    }
}
fn collection(
    parent: Binding,
    table: &'static str,
    owner: &'static str,
    kind: Option<&'static str>,
) -> Binding {
    Binding::Collection {
        parent: Box::new(parent),
        table,
        owner,
        kind,
    }
}

fn build() -> Result<Vec<Descriptor>, String> {
    use QueryFieldType::*;
    let mut fields = Vec::new();
    for (path, col) in [
        (atlas_domain::query::RECORD_KEY, "key"),
        ("source.pack.id", "pack_id"),
        ("source.pack.label", "pack_label"),
        ("source.document_kind", "document_kind"),
    ] {
        fields.push(field(
            path,
            String,
            &[],
            Binding::Common {
                column: col,
                known: true,
            },
            if path == "source.document_kind" {
                ["Actor", "Item", "JournalEntry", "RollTable"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect()
            } else {
                Vec::new()
            },
            None,
        ));
    }
    let mut source_types = ITEMS.to_vec();
    source_types.extend_from_slice(ACTORS);
    fields.push(field(
        "source.type",
        String,
        &[],
        common("source_type"),
        source_types.into_iter().map(str::to_owned).collect(),
        None,
    ));
    fields.push(field(
        "kind",
        String,
        &[],
        Binding::RootKind,
        atlas_domain::root_kind::ROOT_KINDS
            .iter()
            .map(|choice| choice.id.to_owned())
            .collect(),
        None,
    ));
    fields.push(field(
        "has_description",
        Boolean,
        &[],
        Binding::HasDescription,
        Vec::new(),
        None,
    ));
    for (path, binding) in [
        ("has_prerequisites", Binding::HasPrerequisites),
        ("has_dependents", Binding::HasDependents),
        ("has_progression", Binding::HasProgression),
    ] {
        fields.push(field(path, Boolean, &[], binding, Vec::new(), None));
    }
    let mut traits = ITEM_TRAITS.to_vec();
    traits.extend(["npc", "hazard", "army", "vehicle"]);
    let mut rarity = ITEM_RARITY.to_vec();
    rarity.extend(["npc", "hazard", "army", "vehicle"]);
    let mut publication = ITEMS.to_vec();
    publication.extend(["npc", "hazard", "vehicle"]);
    fields.push(field(
        "traits",
        Set,
        &traits,
        Binding::Traits,
        Vec::new(),
        None,
    ));
    fields.push(field(
        "rarity",
        String,
        &rarity,
        common("rarity"),
        choices::<ItemTraitsItemTraitRarity>()?,
        None,
    ));
    fields.push(field(
        "publication.title",
        String,
        &publication,
        common("publication_title"),
        Vec::new(),
        None,
    ));
    fields.push(field(
        "publication.remaster",
        Boolean,
        &publication,
        common("publication_remaster"),
        Vec::new(),
        None,
    ));
    let mut levels = PHYSICAL.to_vec();
    levels.extend(["feat", "campaignFeature", "effect", "affliction"]);
    levels.extend_from_slice(ACTOR_LEVELS);
    let mut common_levels = levels.clone();
    common_levels.push("spell");
    fields.push(field(
        "level_or_rank",
        Number,
        &common_levels,
        Binding::LevelOrRank,
        Vec::new(),
        Some("level / rank"),
    ));
    fields.push(field(
        "level",
        Number,
        &levels,
        common("level"),
        Vec::new(),
        Some("level"),
    ));
    for (path, families) in [
        ("body.size", &["npc", "hazard", "vehicle"][..]),
        ("physical.size", PHYSICAL),
        ("ancestry.default_size", &["ancestry"][..]),
    ] {
        fields.push(field(
            path,
            String,
            families,
            common("size"),
            choices::<PhysicalSystemSourceSize>()?,
            None,
        ));
    }
    for (path, column, families, unit) in [
        ("defenses.ac", "armor_class", &["npc", "hazard"][..], None),
        (
            "defenses.hp.maximum",
            "hp_maximum",
            &["npc", "hazard"][..],
            Some("hit points"),
        ),
        (
            "defenses.saves.fortitude",
            "fortitude",
            &["npc", "hazard"][..],
            None,
        ),
        (
            "defenses.saves.reflex",
            "reflex",
            &["npc", "hazard"][..],
            None,
        ),
        ("defenses.saves.will", "will", &["npc", "hazard"][..], None),
        ("perception", "perception", &["npc"][..], None),
        ("movement.land", "land_speed", &["npc"][..], Some("feet")),
        ("hazard.hardness", "hardness", &["hazard"][..], None),
        ("hazard.stealth", "stealth", &["hazard"][..], None),
    ] {
        fields.push(field(
            path,
            Number,
            families,
            family("actor_projection", column),
            Vec::new(),
            unit,
        ));
    }
    for (key, column) in crate::projections::ABILITY_FIELDS {
        fields.push(field(
            &format!("abilities.{key}.modifier"),
            Number,
            &["npc", "character"],
            family("actor_projection", column),
            Vec::new(),
            None,
        ));
    }
    for (key, modifier, rank) in crate::projections::SKILL_FIELDS {
        fields.push(field(
            &format!("skills.{key}.modifier"),
            Number,
            &["npc"],
            family("actor_projection", modifier),
            Vec::new(),
            None,
        ));
        fields.push(field(
            &format!("skills.{key}.rank"),
            Number,
            &["character"],
            family("actor_projection", rank),
            Vec::new(),
            Some("proficiency rank"),
        ));
    }
    fields.push(field(
        "hazard.complexity",
        Boolean,
        &["hazard"],
        family("actor_projection", "complexity"),
        Vec::new(),
        None,
    ));
    fields.push(field(
        "languages",
        Set,
        &["npc", "character"],
        set(
            family("actor_projection", "languages"),
            "actor_languages",
            "record_id",
            None,
        ),
        choices::<Language>()?,
        None,
    ));
    fields.push(field(
        "actions",
        Set,
        &["npc"],
        set(
            family(super::actions::PARENT, "items"),
            super::actions::MEMBERS,
            "record_id",
            None,
        ),
        Vec::new(),
        None,
    ));
    for (path, col, table, owner, families, kind) in [
        (
            "movement.speeds",
            "speeds",
            "actor_speeds",
            "record_id",
            &["npc"][..],
            None,
        ),
        (
            "senses",
            "senses",
            "actor_senses",
            "record_id",
            &["npc"][..],
            None,
        ),
        (
            "defenses.immunities",
            "immunities",
            "actor_iwr_entries",
            "record_id",
            IWR,
            Some("immunity"),
        ),
        (
            "defenses.weaknesses",
            "weaknesses",
            "actor_iwr_entries",
            "record_id",
            IWR,
            Some("weakness"),
        ),
        (
            "defenses.resistances",
            "resistances",
            "actor_iwr_entries",
            "record_id",
            IWR,
            Some("resistance"),
        ),
    ] {
        fields.push(field(
            path,
            Collection,
            families,
            collection(family("actor_projection", col), table, owner, kind),
            Vec::new(),
            None,
        ));
    }
    fields.push(field(
        "background.restricted_attribute_boosts",
        Set,
        &["background"],
        set(
            family("background_projection", "restricted_boosts"),
            "background_restricted_boosts",
            "background_id",
            None,
        ),
        choices::<PhysicalSystemSourceApexAttribute>()?,
        None,
    ));
    fields.push(field(
        "background.has_free_attribute_boost",
        Boolean,
        &["background"],
        family("background_projection", "has_free_boost"),
        Vec::new(),
        None,
    ));
    fields.push(field(
        "background.skill_training",
        Set,
        &["background"],
        set(
            family("background_projection", "skill_training"),
            "background_skill_training",
            "background_id",
            None,
        ),
        choices::<SkillSlug>()?,
        None,
    ));
    fields.push(field(
        "ancestry.vision",
        String,
        &["ancestry"],
        family("ancestry_projection", "vision"),
        choices::<AncestryVision>()?,
        None,
    ));
    fields.push(field(
        "ancestry.land_speed",
        Number,
        &["ancestry"],
        family("ancestry_projection", "land_speed"),
        Vec::new(),
        Some("feet"),
    ));
    fields.push(field(
        "ancestry.starting_hp",
        Number,
        &["ancestry"],
        family("ancestry_projection", "starting_hp"),
        Vec::new(),
        Some("hit points"),
    ));
    fields.push(field(
        "ancestry.default_boosts",
        Set,
        &["ancestry"],
        set(
            family("ancestry_projection", "default_boosts"),
            "ancestry_default_boosts",
            "ancestry_id",
            None,
        ),
        choices::<PhysicalSystemSourceApexAttribute>()?,
        None,
    ));
    fields.push(field(
        "ancestry.default_flaws",
        Set,
        &["ancestry"],
        set(
            family("ancestry_projection", "default_flaws"),
            "ancestry_default_flaws",
            "ancestry_id",
            None,
        ),
        choices::<PhysicalSystemSourceApexAttribute>()?,
        None,
    ));
    fields.push(field(
        "class.key_attributes",
        Set,
        &["class"],
        set(
            family("class_projection", "key_attributes"),
            "class_key_attributes",
            "class_id",
            None,
        ),
        choices::<PhysicalSystemSourceApexAttribute>()?,
        None,
    ));
    for (path, column, _) in crate::projections::CLASS_PROFICIENCIES {
        fields.push(field(
            path,
            String,
            &["class"],
            family("class_projection", column),
            atlas_record::source_record::PROFICIENCY_RANKS
                .into_iter()
                .map(str::to_owned)
                .collect(),
            None,
        ));
    }
    fields.push(field(
        "deity.category",
        String,
        &["deity"],
        family("deity_projection", "category"),
        choices::<DeityCategory>()?,
        None,
    ));
    fields.push(field(
        "deity.favored_weapons",
        Set,
        &["deity"],
        set(
            family("deity_projection", "favored_weapons"),
            "deity_favored_weapons",
            "deity_id",
            None,
        ),
        choices::<WeaponSystemSourceBaseItem>()?,
        None,
    ));
    fields.push(field(
        "deity.divine_skills",
        Set,
        &["deity"],
        set(
            family("deity_projection", "divine_skills"),
            "deity_divine_skills",
            "deity_id",
            None,
        ),
        choices::<SkillSlug>()?,
        None,
    ));
    fields.push(field(
        "deity.sanctification.requirement",
        String,
        &["deity"],
        family("deity_projection", "sanctification_requirement"),
        ["optional", "required", "none"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        None,
    ));
    fields.push(field(
        "deity.sanctification.options",
        Set,
        &["deity"],
        set(
            family("deity_projection", "sanctification_options"),
            "deity_sanctification_options",
            "deity_id",
            None,
        ),
        choices::<Sanctification>()?,
        None,
    ));
    fields.push(field(
        "hazard.disable_skills",
        Set,
        &["hazard"],
        set(
            family("actor_projection", "disable_skills"),
            "hazard_disable_skills",
            "record_id",
            None,
        ),
        choices::<SkillSlug>()?,
        None,
    ));
    let mut item_fields = Vec::new();
    for (path, col, ty, values, unit) in [
        ("spell.rank", "rank", Number, Vec::new(), Some("rank")),
        ("spell.focus", "focus", Boolean, Vec::new(), None),
        ("spell.ritual", "ritual", Boolean, Vec::new(), None),
        (
            "spell.casting_time",
            "casting_time",
            String,
            Vec::new(),
            None,
        ),
        (
            "spell.casting_form",
            "casting_form",
            String,
            [
                "free",
                "reaction",
                "one_action",
                "two_actions",
                "three_actions",
                "one_or_two",
                "one_to_three",
                "two_or_three",
                "two_rounds",
                "other",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
            None,
        ),
        (
            "spell.defense.save",
            "save",
            String,
            choices::<SpellDefenseSourceSaveStatistic>()?,
            None,
        ),
        (
            "spell.defense.basic",
            "basic_save",
            Boolean,
            Vec::new(),
            None,
        ),
        (
            "spell.defense.passive",
            "passive_defense",
            String,
            choices::<SpellDefenseSourcePassiveStatistic>()?,
            None,
        ),
        (
            "spell.area.type",
            "area_type",
            String,
            choices::<SpellAreaType>()?,
            None,
        ),
        (
            "spell.area.size",
            "area_size",
            Number,
            Vec::new(),
            Some("feet"),
        ),
        (
            "spell.cast_range",
            "cast_range",
            Number,
            Vec::new(),
            Some("feet"),
        ),
        (
            "spell.touch_range",
            "touch_range",
            Boolean,
            Vec::new(),
            None,
        ),
        ("spell.sustained", "sustained", Boolean, Vec::new(), None),
        (
            "spell.duration_text",
            "duration_text",
            String,
            Vec::new(),
            None,
        ),
    ] {
        item_fields.push(field(
            path,
            ty,
            &["spell"],
            family("spell_projection", col),
            values,
            unit,
        ));
    }
    item_fields.push(field(
        "spell.cantrip",
        Boolean,
        &["spell"],
        Binding::Cantrip,
        Vec::new(),
        None,
    ));
    item_fields.push(field(
        "spell.traditions",
        Set,
        &["spell"],
        set(
            family("spell_projection", "traditions"),
            "spell_traditions",
            "spell_id",
            None,
        ),
        choices::<PatchSpellOverlayOverrideSystemTraitsTraditionsEntry>()?,
        None,
    ));
    for (path, col, ty, families, values, unit) in [
        (
            "physical.unit_price_gp",
            "price_per_item_cp",
            Number,
            PHYSICAL,
            Vec::new(),
            Some("gp"),
        ),
        (
            "physical.bulk",
            "bulk",
            Number,
            PHYSICAL,
            Vec::new(),
            Some("authored bulk"),
        ),
        (
            "physical.base_type",
            "base_type",
            String,
            PHYSICAL,
            Vec::new(),
            None,
        ),
        (
            "physical.usage",
            "usage",
            String,
            &[
                "ammo",
                "backpack",
                "book",
                "consumable",
                "equipment",
                "weapon",
            ][..],
            Vec::new(),
            None,
        ),
        (
            "consumable.damage.kind",
            "consumable_damage_kind",
            String,
            &["consumable"][..],
            choices::<DamageKind>()?,
            None,
        ),
        (
            "consumable.damage.type",
            "consumable_damage_type",
            String,
            &["consumable"][..],
            choices::<ModularConfigDamageType>()?,
            None,
        ),
        (
            "consumable.category",
            "consumable_category",
            String,
            &["consumable"][..],
            choices::<ConsumableSystemSourceCategory>()?,
            None,
        ),
    ] {
        item_fields.push(field(
            path,
            ty,
            families,
            family("physical_projection", col),
            values,
            unit,
        ));
    }
    for (path, table, col, families, ty, values, unit) in [
        (
            "weapon.category",
            "weapon_projection",
            "category",
            &["weapon"][..],
            String,
            choices::<WeaponSystemSourceCategory>()?,
            None,
        ),
        (
            "weapon.group",
            "weapon_projection",
            "weapon_group",
            &["weapon"][..],
            String,
            choices::<WeaponSystemSourceGroup>()?,
            None,
        ),
        (
            "weapon.damage.type",
            "weapon_projection",
            "damage_type",
            &["weapon"][..],
            String,
            choices::<ModularConfigDamageType>()?,
            None,
        ),
        (
            "weapon.range.increment",
            "weapon_projection",
            "range",
            &["weapon"][..],
            Number,
            Vec::new(),
            Some("feet"),
        ),
        (
            "weapon.reload",
            "weapon_projection",
            "reload",
            &["weapon"][..],
            String,
            choices::<WeaponSystemSourceReloadValue>()?,
            None,
        ),
        (
            "weapon.damage.dice",
            "weapon_projection",
            "damage_dice",
            &["weapon"][..],
            Number,
            Vec::new(),
            None,
        ),
        (
            "weapon.damage.die_faces",
            "weapon_projection",
            "damage_die_faces",
            &["weapon"][..],
            Number,
            Vec::new(),
            None,
        ),
        (
            "armor.group",
            "armor_projection",
            "armor_group",
            &["armor"][..],
            String,
            choices::<ArmorSystemSourceGroup>()?,
            None,
        ),
        (
            "armor.strength",
            "armor_projection",
            "strength",
            &["armor"][..],
            Number,
            Vec::new(),
            None,
        ),
        (
            "armor.check_penalty",
            "armor_projection",
            "check_penalty",
            &["armor"][..],
            Number,
            Vec::new(),
            None,
        ),
        (
            "armor.speed_penalty",
            "armor_projection",
            "speed_penalty",
            &["armor"][..],
            Number,
            Vec::new(),
            Some("feet"),
        ),
        (
            "shield.ac_bonus",
            "shield_projection",
            "ac_bonus",
            &["shield"][..],
            Number,
            Vec::new(),
            None,
        ),
        (
            "shield.broken_threshold",
            "shield_projection",
            "broken_threshold",
            &["shield"][..],
            Number,
            Vec::new(),
            Some("hit points"),
        ),
        (
            "armor.category",
            "armor_projection",
            "category",
            &["armor"][..],
            String,
            choices::<ArmorSystemSourceCategory>()?,
            None,
        ),
        (
            "armor.ac_bonus",
            "armor_projection",
            "ac_bonus",
            &["armor"][..],
            Number,
            Vec::new(),
            None,
        ),
        (
            "armor.dex_cap",
            "armor_projection",
            "dex_cap",
            &["armor"][..],
            Number,
            Vec::new(),
            None,
        ),
        (
            "shield.hardness",
            "shield_projection",
            "hardness",
            &["shield"][..],
            Number,
            Vec::new(),
            None,
        ),
        (
            "shield.hp.maximum",
            "shield_projection",
            "hp_maximum",
            &["shield"][..],
            Number,
            Vec::new(),
            Some("hit points"),
        ),
    ] {
        item_fields.push(field(
            path,
            ty,
            families,
            Binding::Family {
                table,
                column: col,
                physical_child: true,
            },
            values,
            unit,
        ));
    }
    for (path, table, col, families, ty, values) in [
        (
            "action.type",
            "ability_projection",
            "action_type",
            &["action", "feat", "campaignFeature"][..],
            String,
            choices::<AbilitySystemSourceActionTypeSourceFromSchemaValue>()?,
        ),
        (
            "action.count",
            "ability_projection",
            "action_count",
            &["action", "feat", "campaignFeature"][..],
            Number,
            Vec::new(),
        ),
        (
            "action.category",
            "ability_projection",
            "category",
            &["action"][..],
            String,
            choices::<AbilitySystemSourceCategory>()?,
        ),
        (
            "feat.category",
            "ability_projection",
            "category",
            &["feat"][..],
            String,
            choices::<FeatSystemSourceCategory>()?,
        ),
        (
            "campaign_feature.category",
            "ability_projection",
            "category",
            &["campaignFeature"][..],
            String,
            choices::<CampaignFeatureSystemSourceCategory>()?,
        ),
        (
            "heritage.ancestry.slug",
            "heritage_projection",
            "ancestry_slug",
            &["heritage"][..],
            String,
            Vec::new(),
        ),
        (
            "heritage.ancestry.uuid",
            "heritage_projection",
            "ancestry_uuid",
            &["heritage"][..],
            String,
            Vec::new(),
        ),
        (
            "heritage.versatile",
            "heritage_projection",
            "versatile",
            &["heritage"][..],
            Boolean,
            Vec::new(),
        ),
        (
            "effect.duration.unit",
            "effect_projection",
            "duration_unit",
            &["effect"][..],
            String,
            choices::<SourceFromSchemaDurationDataSchemaUnit>()?,
        ),
        (
            "condition.is_valued",
            "condition_projection",
            "is_valued",
            &["condition"][..],
            Boolean,
            Vec::new(),
        ),
    ] {
        item_fields.push(field(path, ty, families, family(table, col), values, None));
    }
    for unit in ["rounds", "minutes", "hours", "days"] {
        item_fields.push(field(
            &format!("effect.duration.{unit}"),
            Number,
            &["effect"],
            Binding::Duration { unit },
            Vec::new(),
            Some(unit),
        ));
    }
    for (path, col, table, kind, values) in [
        (
            "deity.domains.primary",
            "primary_domains",
            "deity_domains",
            Some("primary"),
            choices::<DeitySystemSourceDomainsAlternateEntry>()?,
        ),
        (
            "deity.domains.alternate",
            "alternate_domains",
            "deity_domains",
            Some("alternate"),
            choices::<DeitySystemSourceDomainsAlternateEntry>()?,
        ),
        (
            "deity.fonts",
            "fonts",
            "deity_fonts",
            None,
            choices::<DivineFontsAlternative2Entry1>()?
                .into_iter()
                .chain(choices::<DivineFontsAlternative2Entry2>()?)
                .collect(),
        ),
    ] {
        item_fields.push(field(
            path,
            Set,
            &["deity"],
            set(family("deity_projection", col), table, "deity_id", kind),
            values,
            None,
        ));
    }
    // The same maintained descriptors instantiate root and immediate Item scope.
    let mut child_items: Vec<_> = fields
        .iter()
        .filter(|d| {
            matches!(
                d.definition.path.as_str(),
                "source.type"
                    | "traits"
                    | "rarity"
                    | "publication.title"
                    | "publication.remaster"
                    | "level"
                    | "kind"
                    | "physical.size"
                    | "ancestry.default_size"
            )
        })
        .cloned()
        .collect();
    child_items.extend(item_fields.clone());
    fields.extend(item_fields);
    use atlas_record::spell_filters::{CastAction, CastDefense, DurationKind};
    fields.push(field(
        "spell.cast_actions",
        Set,
        &["spell"],
        Binding::SpellCastActions,
        CastAction::VALUES
            .iter()
            .map(|action| action.as_str().to_owned())
            .collect(),
        None,
    ));
    for (path, binding, values) in [
        (
            "spell.recorded_defenses",
            Binding::SpellDefenses { saves_only: false },
            CastDefense::VALUES.to_vec(),
        ),
        (
            "spell.saving_throws",
            Binding::SpellDefenses { saves_only: true },
            CastDefense::SAVE_VALUES.to_vec(),
        ),
        ("spell.damage_types", Binding::SpellDamageTypes, Vec::new()),
    ] {
        let values = if matches!(binding, Binding::SpellDamageTypes) {
            choices::<ModularConfigDamageType>()?
        } else {
            values.into_iter().map(str::to_owned).collect()
        };
        fields.push(field(path, Set, &["spell"], binding, values, None));
    }
    for (path, kind) in [
        ("spell.deals_damage", "damage"),
        ("spell.heals_hp", "healing"),
    ] {
        fields.push(field(
            path,
            Boolean,
            &["spell"],
            Binding::SpellEffect { kind },
            Vec::new(),
            None,
        ));
    }
    fields.push(field(
        "spell.duration.kind",
        String,
        &["spell"],
        family("spell_projection", "duration_kind"),
        DurationKind::VALUES
            .iter()
            .map(|value| (*value).to_owned())
            .collect(),
        None,
    ));
    for unit in [
        "rounds", "minutes", "hours", "days", "weeks", "months", "years",
    ] {
        for (prefix, maximum) in [("spell.duration", false), ("spell.maximum_duration", true)] {
            fields.push(field(
                &format!("{prefix}.{unit}"),
                Number,
                &["spell"],
                Binding::SpellDuration { unit, maximum },
                Vec::new(),
                Some(unit),
            ));
        }
    }

    fields.push(field(
        "spell.damage",
        Collection,
        &["spell"],
        collection(
            family("spell_projection", "damage"),
            "spell_damage_entries",
            "spell_id",
            None,
        ),
        Vec::new(),
        None,
    ));
    for d in fields.iter_mut().chain(child_items.iter_mut()) {
        if d.definition.path == "physical.unit_price_gp" {
            d.binding = Binding::UnitPriceGp;
        }
    }
    for collection in EMBEDDED_COLLECTIONS {
        fields.push(field(
            collection.path,
            Collection,
            ACTORS,
            Binding::Embedded {
                members: collection.members,
            },
            Vec::new(),
            None,
        ));
        for mut descriptor in child_items.iter().cloned() {
            let unrestricted = descriptor.definition.family_types.is_empty();
            descriptor
                .definition
                .family_types
                .retain(|f| collection.members.contains(&f.as_str()));
            if !unrestricted && descriptor.definition.family_types.is_empty() {
                continue;
            }
            if unrestricted {
                descriptor.definition.family_types =
                    collection.members.iter().map(|f| (*f).to_owned()).collect();
            }
            if descriptor.definition.path == "kind" {
                descriptor.definition.basis = "immediate embedded source family".into();
                descriptor.binding = Binding::EmbeddedKind {
                    members: collection.members,
                };
                descriptor.definition.choices = collection
                    .members
                    .iter()
                    .filter_map(|m| atlas_record::source_record::source_family_record_kind(m))
                    .map(|k| k.as_str().to_owned())
                    .collect();
                descriptor.definition.choices.sort();
                descriptor.definition.choices.dedup();
            }
            if descriptor.definition.path == "source.type" {
                descriptor.definition.choices =
                    collection.members.iter().map(|s| (*s).to_owned()).collect();
            }
            descriptor.definition.scope = Some(collection.path.to_owned());
            descriptor.definition.id =
                format!("{}[].{}", collection.path, descriptor.definition.path);
            fields.push(descriptor);
        }
    }
    for (scope, binding) in [
        (PROFICIENCY_GRANTS, Binding::ProficiencyGrants),
        (PROGRESSION_EFFECTS, Binding::ProgressionEffects),
    ] {
        fields.push(field(
            scope,
            Collection,
            &["feat", "background", "class", "heritage", "ancestry"],
            binding,
            Vec::new(),
            None,
        ));
    }
    for (scope, kind) in [
        (SKILL_PREREQUISITES, PrerequisiteKind::Skill),
        (ATTRIBUTE_PREREQUISITES, PrerequisiteKind::Attribute),
        (CASTING_PREREQUISITES, PrerequisiteKind::Casting),
        (COMPANION_PREREQUISITES, PrerequisiteKind::Companion),
    ] {
        fields.push(field(
            scope,
            Collection,
            &["feat"],
            Binding::Prerequisites(kind),
            Vec::new(),
            None,
        ));
    }
    for (scope, path, ty, values) in [
        (PROFICIENCY_GRANTS, "subject", String, Vec::new()),
        (
            PROFICIENCY_GRANTS,
            "rank",
            String,
            choices::<atlas_record::progression::ProficiencyRank>()?,
        ),
        (
            PROFICIENCY_GRANTS,
            "selection",
            String,
            choices::<atlas_domain::OutcomeSelection>()?,
        ),
        (
            PROFICIENCY_GRANTS,
            "duration",
            String,
            choices::<atlas_domain::OutcomeDuration>()?,
        ),
        (PROFICIENCY_GRANTS, "level", Number, Vec::new()),
        (
            PROFICIENCY_GRANTS,
            "timing",
            String,
            choices::<atlas_domain::OutcomeTrigger>()?,
        ),
        (PROFICIENCY_GRANTS, "earliest_level", Number, Vec::new()),
        (PROGRESSION_EFFECTS, "target", String, Vec::new()),
        (PROGRESSION_EFFECTS, "contributor", String, Vec::new()),
        (
            PROGRESSION_EFFECTS,
            "spell_benefit",
            String,
            atlas_domain::SpellChange::NAMES
                .iter()
                .copied()
                .map(str::to_owned)
                .collect(),
        ),
        (
            PROGRESSION_EFFECTS,
            "operation",
            String,
            crate::progression_outcomes::EFFECT_OPERATIONS
                .iter()
                .copied()
                .map(str::to_owned)
                .collect(),
        ),
        (
            PROGRESSION_EFFECTS,
            "selection",
            String,
            choices::<atlas_domain::OutcomeSelection>()?,
        ),
        (
            PROGRESSION_EFFECTS,
            "duration",
            String,
            choices::<atlas_domain::OutcomeDuration>()?,
        ),
        (PROGRESSION_EFFECTS, "level", Number, Vec::new()),
        (
            PROGRESSION_EFFECTS,
            "timing",
            String,
            choices::<atlas_domain::OutcomeTrigger>()?,
        ),
        (PROGRESSION_EFFECTS, "earliest_level", Number, Vec::new()),
        (
            SKILL_PREREQUISITES,
            "skill",
            String,
            atlas_record::progression::STANDARD_SKILLS
                .iter()
                .map(|name| name.to_ascii_lowercase())
                .collect(),
        ),
        (
            SKILL_PREREQUISITES,
            "rank",
            String,
            choices::<atlas_record::progression::ProficiencyRank>()?,
        ),
        (
            ATTRIBUTE_PREREQUISITES,
            "attribute",
            String,
            choices::<atlas_record::progression::Attribute>()?,
        ),
        (ATTRIBUTE_PREREQUISITES, "minimum", Number, Vec::new()),
        (
            CASTING_PREREQUISITES,
            "requirement",
            String,
            [
                "focus_pool",
                "spell_slots",
                "spells",
                "focus_spells",
                "spellcasting_class_feature",
                "named_spell",
                "qualified",
            ]
            .map(str::to_owned)
            .into(),
        ),
        (CASTING_PREREQUISITES, "spell", String, Vec::new()),
        (
            CASTING_PREREQUISITES,
            "access",
            String,
            ["in_repertoire", "from_spell_slot", "granted"]
                .map(str::to_owned)
                .into(),
        ),
        (CASTING_PREREQUISITES, "spell_slots", Boolean, Vec::new()),
        (
            COMPANION_PREREQUISITES,
            "category",
            String,
            [
                "animal_companion",
                "familiar",
                "construct_companion",
                "eidolon",
                "pet",
            ]
            .map(str::to_owned)
            .into(),
        ),
    ] {
        let mut descriptor = field(
            path,
            ty,
            &[],
            if matches!(scope, PROFICIENCY_GRANTS | PROGRESSION_EFFECTS) {
                Binding::OutcomeMember {
                    column: if path == "target" { "subject" } else { path },
                }
            } else {
                Binding::PrerequisiteMember { column: path }
            },
            values,
            None,
        );
        if descriptor.supports_rank_bounds() {
            descriptor
                .definition
                .operators
                .extend(["gte".into(), "lte".into()]);
        }
        descriptor.definition.scope = Some(scope.to_owned());
        descriptor.definition.id = format!("{scope}[].{path}");
        fields.push(descriptor);
    }
    for (scope, path, ty, values, unit) in [
        (
            "movement.speeds",
            "type",
            String,
            choices::<LabeledSpeedType>()?,
            None,
        ),
        ("movement.speeds", "feet", Number, Vec::new(), Some("feet")),
        (
            "senses",
            "type",
            String,
            choices::<SenseConstructorParamsType>()?,
            None,
        ),
        (
            "senses",
            "acuity",
            String,
            choices::<FeatSystemSourceSubfeaturesSourceFromSchemaSensesPartialBloodsenseSourceFromSchemaAcuity>()?,
            None,
        ),
        ("senses", "range", Number, Vec::new(), Some("feet")),
        (
            "defenses.immunities",
            "type",
            String,
            choices::<ActorAttributesSourceImmunitiesEntryImmunitySourceType>()?,
            None,
        ),
        (
            "defenses.weaknesses",
            "type",
            String,
            choices::<WeaknessSourceType>()?,
            None,
        ),
        ("defenses.weaknesses", "value", Number, Vec::new(), None),
        (
            "defenses.resistances",
            "type",
            String,
            choices::<ResistanceSourceType>()?,
            None,
        ),
        ("defenses.resistances", "value", Number, Vec::new(), None),
        (
            "spell.damage",
            "type",
            String,
            choices::<ModularConfigDamageType>()?,
            None,
        ),
    ] {
        let mut d = field(
            path,
            ty,
            &[],
            Binding::Member {
                column: match path {
                    "type" => "type",
                    "acuity" => "acuity",
                    "range" => "range",
                    _ => "value",
                },
            },
            values,
            unit,
        );
        d.definition.scope = Some(scope.to_owned());
        d.definition.id = format!("{scope}[].{path}");
        fields.push(d);
    }
    let mut kinds = field(
        "kinds",
        Set,
        &[],
        set(
            Binding::Member { column: "kinds" },
            "spell_damage_kinds",
            "entry_id",
            None,
        ),
        choices::<DamageKind>()?,
        None,
    );
    kinds.definition.scope = Some("spell.damage".to_owned());
    kinds.definition.id = "spell.damage[].kinds".to_owned();
    fields.push(kinds);
    for descriptor in &mut fields {
        let d = &mut descriptor.definition;
        if matches!(descriptor.binding, Binding::RootKind) {
            d.value_discovery = QueryValueDiscovery::OpenValues;
            d.choice_groups = ROOT_KINDS
                .iter()
                .filter(|kind| kind.parent.is_none())
                .filter_map(|group| {
                    let children = ROOT_KINDS
                        .iter()
                        .filter(|kind| kind.parent == Some(group.id))
                        .map(|kind| kind.id.to_owned())
                        .collect::<Vec<_>>();
                    let dynamic_child_prefix =
                        (group.id == "journal").then(|| JOURNAL_PACK_PREFIX.to_owned());
                    (!children.is_empty() || dynamic_child_prefix.is_some()).then(|| {
                        QueryChoiceGroup {
                            id: group.id.to_owned(),
                            children,
                            dynamic_child_prefix,
                        }
                    })
                })
                .collect();
        }
        d.label = super::labels::field_label(&d.path, d.scope.as_deref())?.to_owned();
        let prefix = if d.scope.is_some() { "entry." } else { "" };
        let field = format!("{prefix}{}", d.path);
        let sample = d
            .choices
            .first()
            .map(std::string::String::as_str)
            .unwrap_or(match d.id.as_str() {
                "proficiency_grants[].subject" => "deception",
                PROGRESSION_EFFECT_TARGET => "darkvision",
                PROGRESSION_EFFECT_CONTRIBUTOR => "classfeatures:8dAm3ULUqaK4N5a7",
                atlas_domain::query::RECORD_KEY | CASTING_PREREQUISITE_SPELL => {
                    "spells-srd:9WGeBwIIbbUuWKq0"
                }
                _ => "example",
            });
        let quoted = serde_json::Value::String(sample.to_owned()).to_string();
        let available = format!("{prefix}availability[\"{}\"] == \"value\"", d.path);
        let example = match d.field_type {
            Number => format!("{field} >= 0"),
            Boolean => format!("{field} == true"),
            String if d.id == COMPANION_PREREQUISITE_CATEGORY => {
                format!("{available} && {field} == {quoted}")
            }
            String => format!("{field} == {quoted}"),
            Set => format!("{quoted} in {field}"),
            Collection => format!("{field}.exists(entry, true)"),
        };
        d.examples = vec![example, available]
            .into_iter()
            .map(|e| match &d.scope {
                Some(scope) => format!("{scope}.exists(entry, {e})"),
                None => e,
            })
            .collect();
    }
    Ok(fields)
}
pub(crate) fn descriptors() -> Result<&'static [Descriptor], atlas_domain::QueryError> {
    static FIELDS: OnceLock<Result<Vec<Descriptor>, String>> = OnceLock::new();
    FIELDS
        .get_or_init(build)
        .as_ref()
        .map(|v| v.as_slice())
        .map_err(|e| super::validation::error("catalog_initialization", e, None))
}
pub(crate) fn descriptor(
    scope: Option<&str>,
    field: &str,
) -> Result<Option<&'static Descriptor>, atlas_domain::QueryError> {
    Ok(descriptors()?
        .iter()
        .find(|d| d.definition.scope.as_deref() == scope && d.definition.path == field))
}
#[cfg(test)]
thread_local! {pub(crate) static DESCRIPTOR_EXPORTS:std::cell::Cell<usize> = const {std::cell::Cell::new(0)};}

/// Borrow executable fields without materializing a discovery export.
pub fn field_definitions()
-> Result<impl Iterator<Item = &'static QueryFieldDefinition>, atlas_domain::QueryError> {
    Ok(descriptors()?
        .iter()
        .map(|descriptor| &descriptor.definition))
}

#[derive(Debug, Clone, Copy)]
pub enum ActorFilterMetric {
    AbilityModifier(&'static str),
    SkillModifier(&'static str),
    SkillRank(&'static str),
}

/// Group the fields by the same projection bindings used to build this catalog.
/// These hints never participate in query compilation or the catalog fingerprint.
pub fn actor_filter_metrics() -> Result<
    &'static std::collections::BTreeMap<&'static str, ActorFilterMetric>,
    atlas_domain::QueryError,
> {
    use ActorFilterMetric::*;
    static METRICS: OnceLock<std::collections::BTreeMap<&str, ActorFilterMetric>> = OnceLock::new();
    let descriptors = descriptors()?;
    Ok(METRICS.get_or_init(|| {
        let columns =
            crate::projections::ABILITY_FIELDS
                .iter()
                .map(|&(key, column)| (column, AbilityModifier(key)))
                .chain(crate::projections::SKILL_FIELDS.iter().flat_map(
                    |&(key, modifier, rank)| {
                        [(modifier, SkillModifier(key)), (rank, SkillRank(key))]
                    },
                ))
                .collect::<std::collections::BTreeMap<_, _>>();
        descriptors
            .iter()
            .filter_map(|descriptor| {
                if descriptor.definition.scope.is_none()
                    && let Binding::Family {
                        table: "actor_projection",
                        column,
                        ..
                    } = descriptor.binding
                {
                    return columns
                        .get(column)
                        .map(|metric| (descriptor.definition.id.as_str(), *metric));
                }
                None
            })
            .collect()
    }))
}

pub fn query_capabilities() -> Result<QueryCapability, atlas_domain::QueryError> {
    #[cfg(test)]
    DESCRIPTOR_EXPORTS.with(|count| count.set(count.get() + 1));
    Ok(QueryCapability {
        version: QUERY_CAPABILITY_VERSION,
        fields: descriptors()?
            .iter()
            .map(|d| d.definition.clone())
            .collect(),
        limits: QueryLimits::default(),
    })
}
#[cfg(test)]
mod metadata_tests {
    #[test]
    fn a_non_enum_metadata_probe_fails_explicitly() {
        assert!(
            super::choices::<String>()
                .unwrap_err()
                .contains("did not provide variants")
        );
        assert_eq!(
            super::choices::<atlas_foundry_model::generated::WeaponSystemSourceCategory>().unwrap(),
            ["advanced", "martial", "simple", "unarmed"]
        );
    }
}
