//! Main Search chooses quick controls from the committed Kind scope and catalog.
use atlas_app_model::{
    FilterEditorFieldView, FilterEditorView, SearchFilterToolbarView, SearchQuickFieldView,
};
use atlas_domain::{
    QueryCompare, QueryExpression, QueryFieldType, QueryLiteral, QueryPredicate,
    root_kind::{self, ROOT_KINDS},
};
use std::collections::{BTreeMap, BTreeSet};

const PRICE: &str = "physical.unit_price_gp";
const BULK: &str = "physical.bulk";
const RANK: &str = "spell.rank";
const LEVEL: &str = "level";
const LEVEL_OR_RANK: &str = "level_or_rank";
const RARITY: &str = "rarity";
const TRAITS: &str = "traits";
const TRADITION: &str = "spell.traditions";
const CAST_ACTIONS: &str = "spell.cast_actions";
const EXACT_CASTING_FORM: &str = "spell.casting_form";
const SPELL_DEFENSE: &str = "spell.recorded_defenses";
const CAST_TIME: &str = "spell.casting_time";

fn specialists(kind: &str) -> &'static [&'static str] {
    match kind {
        "action" => &["action.type", "action.category"],
        "ammunition" | "treasure" => &[PRICE],
        "ancestry" => &["ancestry.default_boosts", "ancestry.vision"],
        "ancestry_feat" | "bonus_feat" | "class_feat" | "skill_feat" => &["action.type"],
        "armor" => &["armor.category", "armor.ac_bonus", PRICE],
        "army_war_action" => &["action.count"],
        "background" => &[
            "background.restricted_attribute_boosts",
            "background.skill_training",
        ],
        "character" => &["languages"],
        "class" => &["class.key_attributes"],
        "consumable" => &["consumable.category", PRICE, "physical.usage"],
        "container" => &[PRICE, BULK],
        "deity" => &["deity.domains.primary", "deity.favored_weapons"],
        "effect" => &["effect.duration.unit"],
        "general_equipment" => &[PRICE, "physical.usage", BULK],
        "hazard" => &["hazard.complexity", "hazard.disable_skills"],
        "heritage" => &["heritage.ancestry.slug", "heritage.versatile"],
        "ritual" => &[CAST_TIME],
        "shield" => &["shield.hardness", "shield.broken_threshold", PRICE],
        "cantrip" | "focus_spell" | "spell" => &[TRADITION, CAST_ACTIONS, SPELL_DEFENSE],
        "vehicle" => &["body.size"],
        "weapon" => &[
            "weapon.category",
            "weapon.damage.type",
            "weapon.group",
            PRICE,
        ],
        _ => &[],
    }
}

fn common_recommended(kind: &str, field: &str) -> bool {
    match field {
        RARITY => !matches!(
            kind,
            "ancestry_feature" | "bonus_feat" | "deity_curse" | "treasure"
        ),
        TRAITS => !matches!(
            kind,
            "army"
                | "background"
                | "condition"
                | "deity_curse"
                | "effect"
                | "kit"
                | "kingdom_feature"
                | "society_boon"
                | "treasure"
        ),
        _ => false,
    }
}

fn quick_view(field: &FilterEditorFieldView) -> SearchQuickFieldView {
    let label = match field.definition.id.as_str() {
        PRICE => "Unit price (gp)",
        RANK => "Rank",
        TRADITION => "Tradition",
        CAST_ACTIONS => "Cast actions",
        CAST_TIME => "Casting time",
        "background.restricted_attribute_boosts" => "Restricted boost",
        "background.skill_training" => "Starting skill",
        "ancestry.default_boosts" => "Default boosts",
        "ancestry.vision" => "Vision",
        "action.category" | "armor.category" | "consumable.category" | "weapon.category" => {
            "Category"
        }
        "armor.ac_bonus" => "AC bonus",
        "class.key_attributes" => "Key attribute",
        "deity.domains.primary" => "Primary domain",
        "hazard.complexity" => "Complex",
        "hazard.disable_skills" => "Disable skill",
        "heritage.versatile" => "Versatile",
        "physical.usage" => "Usage",
        "weapon.damage.type" => "Damage type",
        "weapon.group" => "Group",
        _ => &field.label,
    };
    SearchQuickFieldView {
        field_id: field.definition.id.clone(),
        label: label.into(),
    }
}

fn family(kind: &str) -> Option<&'static str> {
    ROOT_KINDS
        .iter()
        .find(|choice| choice.id == kind)?
        .source_family
}

fn covers(field: &FilterEditorFieldView, kind: &str) -> bool {
    let usable = match field.definition.id.as_str() {
        TRADITION | CAST_ACTIONS | SPELL_DEFENSE => {
            matches!(kind, "cantrip" | "focus_spell" | "spell")
        }
        CAST_TIME => kind == "ritual",
        LEVEL => !matches!(kind, "army_war_action" | "kingdom_activity"),
        _ => true,
    };
    usable
        && field.definition.scope.is_none()
        && (field.definition.family_types.is_empty()
            || family(kind).is_some_and(|family| {
                field
                    .definition
                    .family_types
                    .iter()
                    .any(|allowed| allowed == family)
            }))
}

fn mentions_root_kind(predicate: &QueryPredicate) -> bool {
    match &predicate.expression {
        QueryExpression::AllOf { children } | QueryExpression::AnyOf { children } => {
            children.iter().any(mentions_root_kind)
        }
        QueryExpression::Not { predicate } => mentions_root_kind(predicate),
        QueryExpression::Compare { field, .. }
        | QueryExpression::In { field, .. }
        | QueryExpression::SetMatch { field, .. }
        | QueryExpression::StateMatch { field, .. } => field == "kind",
        _ => false,
    }
}

fn conjuncts<'a>(predicate: &'a QueryPredicate, leaves: &mut Vec<&'a QueryPredicate>) {
    if let QueryExpression::AllOf { children } = &predicate.expression {
        for child in children {
            conjuncts(child, leaves);
        }
    } else {
        leaves.push(predicate);
    }
}

fn positive_kind_values(predicate: &QueryPredicate) -> Option<Vec<&str>> {
    match &predicate.expression {
        QueryExpression::Compare {
            field,
            op: QueryCompare::Eq,
            value: QueryLiteral::String(value),
        } if field == "kind" => Some(vec![value]),
        QueryExpression::In { field, values } if field == "kind" => values
            .iter()
            .map(|value| match value {
                QueryLiteral::String(value) => Some(value.as_str()),
                _ => None,
            })
            .collect(),
        _ => None,
    }
}

fn selector_includes(selector: &str, atom: &str) -> bool {
    selector == atom || root_kind::parent(atom) == Some(selector)
}

struct KindScope<'a> {
    atoms: Vec<&'a str>,
    named_parent: Option<&'a str>,
    kind_filter: QueryPredicate,
    has_refinements: bool,
    explicit_journals: bool,
}

fn kind_scope<'a>(filter: &'a QueryPredicate, journal_packs: &[&'a str]) -> Option<KindScope<'a>> {
    let mut leaves = Vec::new();
    conjuncts(filter, &mut leaves);
    let mut include = None;
    let mut exclude = Vec::new();
    let mut kind_leaves = Vec::new();
    let mut has_refinements = false;
    for leaf in leaves {
        if !mentions_root_kind(leaf) {
            has_refinements = true;
            continue;
        }
        if let Some(values) = positive_kind_values(leaf) {
            if include.replace(values).is_some() {
                return None;
            }
        } else {
            let values = match &leaf.expression {
                QueryExpression::Not { predicate } => positive_kind_values(predicate)?,
                QueryExpression::Compare {
                    field,
                    op: QueryCompare::Neq,
                    value: QueryLiteral::String(value),
                } if field == "kind" => vec![value.as_str()],
                _ => return None,
            };
            exclude.extend(values);
        }
        kind_leaves.push(leaf.clone());
    }

    let include = include?;
    let explicit_journals = !include.is_empty()
        && include
            .iter()
            .all(|id| *id == "journal" || root_kind::journal_pack(id).is_some());
    let has_all_journals = include.contains(&"journal");
    let atoms: Vec<&str> = ROOT_KINDS
        .iter()
        .filter(|choice| {
            choice.source_family.is_some()
                || choice.id == "roll_table"
                || (choice.id == "journal" && journal_packs.is_empty())
        })
        .map(|choice| choice.id)
        .chain(
            include
                .iter()
                .copied()
                .filter(|id| !has_all_journals && root_kind::journal_pack(id).is_some()),
        )
        .chain(journal_packs.iter().copied().filter(|_| has_all_journals))
        .filter(|atom| include.iter().any(|id| selector_includes(id, atom)))
        .filter(|atom| {
            !exclude.iter().any(|id| {
                selector_includes(id, atom)
                    || (*atom == "kingdom_and_warfare"
                        && root_kind::is_campaign_feature_selector(id))
            })
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    // An explicitly named parent can recommend a control that serves most of
    // its content. Independently selected kinds always require full coverage.
    let named_parent = include.into_iter().find(|id| {
        matches!(
            *id,
            "all_equipment" | "all_spells" | "character_advancement" | "kingdom_and_warfare"
        ) && atoms.len() > 1
            && atoms.iter().all(|atom| selector_includes(id, atom))
    });
    let kind_filter = if !has_refinements {
        filter.clone()
    } else if kind_leaves.len() == 1 {
        kind_leaves.pop()?
    } else {
        QueryPredicate::new(QueryExpression::AllOf {
            children: kind_leaves,
        })
    };
    Some(KindScope {
        atoms,
        named_parent,
        kind_filter,
        has_refinements,
        explicit_journals,
    })
}

pub(crate) fn journal_page_search(
    enabled: bool,
    filter: Option<&QueryPredicate>,
) -> atlas_search::JournalPageSearch {
    if !enabled {
        atlas_search::JournalPageSearch::Disabled
    } else if filter.is_some_and(journal_only_kind_scope) {
        atlas_search::JournalPageSearch::JournalOnly
    } else {
        atlas_search::JournalPageSearch::General
    }
}

fn journal_only_kind_scope(filter: &QueryPredicate) -> bool {
    kind_scope(filter, &[]).is_some_and(|scope| scope.explicit_journals && !scope.atoms.is_empty())
}

fn quick_specialists(
    scope: &KindScope<'_>,
    fields: &BTreeMap<&str, &FilterEditorFieldView>,
) -> Vec<&'static str> {
    let named_fields: &[&str] = match scope.named_parent {
        Some("all_equipment") => &[PRICE, BULK],
        Some("all_spells") => &[TRADITION, CAST_ACTIONS, SPELL_DEFENSE],
        _ => &[],
    };
    if !named_fields.is_empty() {
        return named_fields
            .iter()
            .copied()
            .filter(|id| {
                fields
                    .get(id)
                    .is_some_and(|field| scope.atoms.iter().any(|kind| covers(field, kind)))
            })
            .collect();
    }

    // Preserve shortlists for a single kind. For a mixed equipment scope,
    // also nominate shared physical controls before applying the coverage gate.
    let mut scores = BTreeMap::<&str, (usize, usize)>::new();
    for kind in &scope.atoms {
        let primary = specialists(kind);
        let shared = [PRICE, BULK].into_iter().filter(|id| {
            scope.atoms.len() > 1
                && !primary.contains(id)
                && fields.get(id).is_some_and(|field| covers(field, kind))
        });
        for (priority, id) in primary.iter().copied().chain(shared).enumerate() {
            if fields
                .get(id)
                .is_some_and(|field| scope.atoms.iter().all(|kind| covers(field, kind)))
            {
                let (mentions, best) = scores.entry(id).or_insert((0, priority));
                *mentions += 1;
                *best = (*best).min(priority);
            }
        }
    }

    let mut ranked: Vec<_> = scores.into_iter().collect();
    ranked.sort_by(|(a, (count_a, priority_a)), (b, (count_b, priority_b))| {
        count_b
            .cmp(count_a)
            .then(priority_a.cmp(priority_b))
            .then((*a != PRICE).cmp(&(*b != PRICE)))
            .then(a.cmp(b))
    });
    let limit = match scope.atoms.as_slice() {
        atoms
            if atoms
                .iter()
                .all(|kind| matches!(*kind, "spell" | "cantrip" | "focus_spell")) =>
        {
            3
        }
        ["weapon"] => 4,
        ["armor" | "consumable" | "general_equipment" | "shield"] => 3,
        _ => 2,
    };
    ranked.into_iter().take(limit).map(|(id, _)| id).collect()
}

fn active_field(predicate: &QueryPredicate, id: &str) -> bool {
    match &predicate.expression {
        QueryExpression::AllOf { children } | QueryExpression::AnyOf { children } => {
            children.iter().any(|child| active_field(child, id))
        }
        QueryExpression::Not { predicate } => active_field(predicate, id),
        QueryExpression::Compare { field, .. }
        | QueryExpression::In { field, .. }
        | QueryExpression::SetMatch { field, .. }
        | QueryExpression::StateMatch { field, .. } => field == id,
        _ => false,
    }
}

pub(crate) fn resolve(
    editor: &FilterEditorView,
    filter: Option<&QueryPredicate>,
) -> SearchFilterToolbarView {
    let fields: BTreeMap<_, _> = editor
        .groups
        .iter()
        .flat_map(|group| &group.fields)
        .filter(|field| {
            field.definition.scope.is_none()
                && field.definition.field_type != QueryFieldType::Collection
        })
        .map(|field| (field.definition.id.as_str(), field))
        .collect();

    let journal_packs: Vec<_> = fields
        .get("kind")
        .into_iter()
        .flat_map(|field| &field.choices)
        .filter_map(|choice| match &choice.value {
            QueryLiteral::String(id) if root_kind::journal_pack(id).is_some() => Some(id.as_str()),
            _ => None,
        })
        .collect();
    let scope = filter
        .and_then(|filter| kind_scope(filter, &journal_packs))
        .filter(|scope| !scope.atoms.is_empty());
    let numeric = scope.as_ref().and_then(|scope| {
        let can_show = |id| {
            fields
                .get(id)
                .is_some_and(|field| scope.atoms.iter().any(|kind| covers(field, kind)))
        };
        let (scoped_field, label) = match (can_show(LEVEL), can_show(RANK)) {
            (true, true) => (LEVEL_OR_RANK, fields.get(LEVEL_OR_RANK)?.label.as_str()),
            (true, false) => (LEVEL, "Level"),
            (false, true) => (RANK, "Rank"),
            (false, false) => return None,
        };
        // New ranges use one predicate across Kind changes. An existing exact
        // field can still use the quick editor in its original scope.
        let id = if filter.is_some_and(|filter| {
            active_field(filter, scoped_field) && !active_field(filter, LEVEL_OR_RANK)
        }) {
            scoped_field
        } else {
            LEVEL_OR_RANK
        };
        Some((id, label))
    });
    let toolbar_ids: Vec<_> = if let Some(scope) = scope.as_ref() {
        ["kind"]
            .into_iter()
            .chain(numeric.map(|(id, _)| id))
            .chain([RARITY, TRAITS].into_iter().filter(|id| {
                fields.get(id).is_some_and(|field| {
                    let parent_recommends = scope.named_parent == Some("character_advancement")
                        || (scope.named_parent == Some("kingdom_and_warfare") && *id == TRAITS);
                    let recommends = |kind: &&str| {
                        covers(field, kind) && (parent_recommends || common_recommended(kind, id))
                    };
                    if scope.named_parent == Some("all_equipment") {
                        scope.atoms.iter().any(recommends)
                    } else {
                        scope.atoms.iter().all(recommends)
                    }
                })
            }))
            .chain(quick_specialists(scope, &fields))
            .collect()
    } else {
        editor.common_field_ids.iter().map(String::as_str).collect()
    };

    let toolbar_fields = toolbar_ids
        .iter()
        .filter_map(|id| {
            let mut view = quick_view(fields.get(id)?);
            if let Some((numeric_id, label)) = numeric
                && *id == numeric_id
            {
                view.label = label.into();
            }
            Some(view)
        })
        .collect();
    let retained_fields = [
        LEVEL,
        RANK,
        LEVEL_OR_RANK,
        RARITY,
        TRAITS,
        PRICE,
        BULK,
        EXACT_CASTING_FORM,
    ]
    .into_iter()
    .chain(
        ROOT_KINDS
            .iter()
            .flat_map(|choice| specialists(choice.id).iter().copied()),
    )
    .collect::<BTreeSet<_>>()
    .into_iter()
    .filter(|id| !toolbar_ids.contains(id) && filter.is_some_and(|filter| active_field(filter, id)))
    .filter_map(|id| fields.get(id).map(|field| quick_view(field)))
    .collect();
    let has_refinements = scope.as_ref().is_some_and(|scope| scope.has_refinements);
    let table_kind = scope
        .as_ref()
        .and_then(|scope| crate::search_table::table_kind_for_scope(&scope.atoms));
    SearchFilterToolbarView {
        table_kind,
        fields: toolbar_fields,
        retained_fields,
        kind_scope: scope.map(|scope| scope.kind_filter),
        has_refinements,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn an_exact_casting_form_from_a_link_remains_visible_beside_cast_actions() {
        let toolbar = view(json!({
            "kind": "all_of",
            "children": [
                {"kind":"in","field":"kind","values":["all_spells"]},
                {"kind":"in","field":EXACT_CASTING_FORM,"values":["one_or_two"]}
            ]
        }));
        assert!(
            toolbar
                .fields
                .iter()
                .any(|field| field.field_id == CAST_ACTIONS)
        );
        assert!(toolbar.retained_fields.iter().any(|field| {
            field.field_id == EXACT_CASTING_FORM && field.label == "Exact casting form"
        }));
    }

    fn view(filter: Value) -> SearchFilterToolbarView {
        let filter = serde_json::from_value(filter).unwrap();
        let editor = crate::discovery::filter_editor_view(
            atlas_search::discover_filter_fields().unwrap(),
            "fixture".into(),
            vec![],
        )
        .unwrap();
        resolve(&editor, Some(&filter))
    }

    fn kind(values: &[&str]) -> Value {
        json!({"kind":"in","field":"kind","values":values})
    }

    fn ids(toolbar: &SearchFilterToolbarView) -> Vec<&str> {
        toolbar
            .fields
            .iter()
            .map(|field| field.field_id.as_str())
            .collect()
    }

    fn field_order(toolbar: &SearchFilterToolbarView) -> Vec<&str> {
        toolbar
            .fields
            .iter()
            .map(|field| match field.field_id.as_str() {
                LEVEL_OR_RANK => field.label.as_str(),
                id => id,
            })
            .collect()
    }

    #[test]
    fn range_keeps_the_common_field_as_kind_changes() {
        for (selection, label) in [
            (&[][..], Some("Level / Rank")),
            (&["creature"][..], Some("Level")),
            (&["all_spells"][..], Some("Rank")),
            (&["creature", "all_spells"][..], Some("Level / Rank")),
            (&["background"][..], None),
        ] {
            let range = json!({"kind":"compare","field":LEVEL_OR_RANK,"op":"gte","value":3});
            let filter = if selection.is_empty() {
                range
            } else {
                json!({"kind":"all_of","children":[kind(selection),range]})
            };
            let toolbar = view(filter);
            let numeric = toolbar
                .fields
                .iter()
                .find(|field| matches!(field.field_id.as_str(), LEVEL | RANK | LEVEL_OR_RANK));
            assert_eq!(
                numeric.map(|field| (field.field_id.as_str(), field.label.as_str())),
                label.map(|label| (LEVEL_OR_RANK, label)),
                "{selection:?}",
            );
            assert_eq!(
                toolbar
                    .retained_fields
                    .iter()
                    .any(|field| field.field_id == LEVEL_OR_RANK),
                label.is_none(),
                "{selection:?}",
            );
        }
    }

    #[test]
    fn existing_exact_ranges_stay_editable_in_the_matching_scope() {
        for (selection, id, label) in [("creature", LEVEL, "Level"), ("all_spells", RANK, "Rank")] {
            let scope = kind(&[selection]);
            let exact = json!({"kind":"compare","field":id,"op":"gte","value":3});
            let toolbar = view(json!({"kind":"all_of","children":[scope,exact]}));
            let numeric = &toolbar.fields[1];
            assert_eq!(
                (numeric.field_id.as_str(), numeric.label.as_str()),
                (id, label)
            );
            assert!(toolbar.retained_fields.is_empty());

            let toolbar = view(exact.clone());
            assert!(ids(&toolbar).contains(&LEVEL_OR_RANK));
            assert_eq!(toolbar.retained_fields[0].field_id, id);

            let common = json!({"kind":"compare","field":LEVEL_OR_RANK,"op":"lte","value":4});
            let toolbar = view(json!({"kind":"all_of","children":[scope,exact,common]}));
            assert_eq!(toolbar.fields[1].field_id, LEVEL_OR_RANK);
            assert_eq!(toolbar.retained_fields[0].field_id, id);
        }
    }

    #[test]
    fn comparison_tables_follow_the_complete_committed_kind_scope() {
        use atlas_app_model::SearchTableKind::*;
        for (filter, expected) in [
            (kind(&["all_spells"]), Some(Spells)),
            (kind(&["all_equipment"]), Some(Equipment)),
            (kind(&["background"]), Some(Backgrounds)),
            (kind(&["all_spells", "background"]), None),
            (kind(&["weapon", "shield"]), Some(Equipment)),
            (kind(&["all_spells", "journal"]), None),
            (
                json!({"kind":"any_of","children":[kind(&["spell"]),kind(&["focus_spell"])]}),
                None,
            ),
            (
                json!({"kind":"all_of","children":[kind(&["all_spells"]),
                    {"kind":"not","predicate":kind(&["spell","cantrip","focus_spell"])}
                ]}),
                Some(Spells),
            ),
            (
                json!({"kind":"all_of","children":[kind(&["all_spells"]),
                    {"kind":"not","predicate":kind(&["all_spells"])}
                ]}),
                None,
            ),
        ] {
            assert_eq!(view(filter).table_kind, expected);
        }
    }

    #[test]
    fn applied_prerequisites_are_advanced_in_every_kind_scope() {
        use atlas_domain::query::{
            ATTRIBUTE_PREREQUISITES, CASTING_PREREQUISITES, COMPANION_PREREQUISITES,
            SKILL_PREREQUISITES,
        };

        for kinds in [
            &["character_advancement"][..],
            &["class_feat", "skill_feat"],
            &["skill_feat", "background"],
        ] {
            let toolbar = view(json!({"kind":"all_of","children":[
                kind(kinds),
                {"kind":"exists","collection":SKILL_PREREQUISITES,"scope_id":"skill_scope",
                 "predicate":{"kind":"compare","field":"skill","op":"eq","value":"acrobatics"}},
                {"kind":"exists","collection":ATTRIBUTE_PREREQUISITES,"scope_id":"attribute_scope",
                 "predicate":{"kind":"compare","field":"minimum","op":"lte","value":2}},
                {"kind":"exists","collection":CASTING_PREREQUISITES,"scope_id":"casting_scope",
                 "predicate":{"kind":"compare","field":"spell_slots","op":"eq","value":true}},
                {"kind":"exists","collection":COMPANION_PREREQUISITES,"scope_id":"companion_scope",
                 "predicate":{"kind":"boolean_constant","value":true}}
            ]}));
            let quick_ids = ids(&toolbar);
            for id in [
                SKILL_PREREQUISITES,
                ATTRIBUTE_PREREQUISITES,
                CASTING_PREREQUISITES,
                COMPANION_PREREQUISITES,
            ] {
                assert!(!quick_ids.contains(&id));
                assert!(
                    !toolbar
                        .retained_fields
                        .iter()
                        .any(|field| field.field_id == id)
                );
            }
        }
    }

    #[test]
    fn mixed_selections_require_coverage_or_an_explicit_named_group() {
        let equipment = [
            "ammunition",
            "armor",
            "consumable",
            "container",
            "general_equipment",
            "kit",
            "shield",
            "treasure",
            "weapon",
        ];
        let spell_kinds = ["cantrip", "focus_spell", "spell", "ritual"];
        for (selection, expected) in [
            (
                &["armor", "weapon"][..],
                vec!["kind", "Level", RARITY, TRAITS, PRICE, BULK],
            ),
            (
                &["weapon", "armor"],
                vec!["kind", "Level", RARITY, TRAITS, PRICE, BULK],
            ),
            (&["weapon", "armor", "kit"], vec!["kind", "Level"]),
            (&equipment[..], vec!["kind", "Level"]),
            (
                &["all_equipment", "armor"],
                vec!["kind", "Level", RARITY, TRAITS, PRICE, BULK],
            ),
            (&["all_equipment", "background"], vec!["kind", "Level"]),
            (&spell_kinds[..], vec!["kind", "Rank", RARITY, TRAITS]),
            (&["spell", "ritual"], vec!["kind", "Rank", RARITY, TRAITS]),
            (
                &["cantrip", "focus_spell", "spell"],
                vec![
                    "kind",
                    "Rank",
                    RARITY,
                    TRAITS,
                    TRADITION,
                    CAST_ACTIONS,
                    SPELL_DEFENSE,
                ],
            ),
            (&["cantrip", "ritual"], vec!["kind", "Rank", RARITY, TRAITS]),
            (&["spell", "background"], vec!["kind", "Rank", RARITY]),
        ] {
            assert_eq!(
                field_order(&view(kind(selection))),
                expected,
                "{selection:?}"
            );
        }
    }

    #[test]
    fn named_equipment_group_uses_the_remaining_children() {
        let without = |values: &[&str]| {
            view(json!({"kind":"all_of","children":[
                kind(&["all_equipment"]), {"kind":"not","predicate":kind(values)}
            ]}))
        };
        assert_eq!(
            field_order(&without(&["kit"])),
            ["kind", "Level", RARITY, TRAITS, PRICE, BULK]
        );
        assert_eq!(
            field_order(&without(&[
                "ammunition",
                "armor",
                "consumable",
                "container",
                "general_equipment",
                "shield",
                "weapon"
            ])),
            ["kind", "Level", PRICE, BULK]
        );
    }

    #[test]
    fn retains_exact_numeric_criteria_and_returns_only_kind_for_clear() {
        let selection = kind(&["spell", "general_feat"]);
        let toolbar = view(json!({"kind":"all_of","children":[selection,
            {"kind":"compare","field":"spell.rank","op":"eq","value":2}]}));
        assert!(ids(&toolbar).contains(&LEVEL_OR_RANK));
        assert_eq!(toolbar.retained_fields[0].field_id, RANK);
        assert_eq!(toolbar.retained_fields[0].label, "Rank");
        assert!(toolbar.has_refinements);
        assert_eq!(serde_json::to_value(toolbar.kind_scope).unwrap(), selection);
    }

    #[test]
    fn distinguishes_calendar_activities_and_unknown_group_only_roots() {
        assert_eq!(
            ids(&view(kind(&["kingdom_activity"]))),
            vec!["kind", TRAITS]
        );
        let without = |id| {
            json!({"kind":"all_of","children":[
            kind(&["kingdom_and_warfare"]),{"kind":"not","predicate":kind(&[id])}]})
        };
        let army_excluded: QueryPredicate = serde_json::from_value(without("army")).unwrap();
        let tactic_excluded: QueryPredicate =
            serde_json::from_value(without("army_tactic")).unwrap();
        assert!(
            kind_scope(&army_excluded, &[])
                .unwrap()
                .atoms
                .contains(&"kingdom_and_warfare")
        );
        assert!(
            !kind_scope(&tactic_excluded, &[])
                .unwrap()
                .atoms
                .contains(&"kingdom_and_warfare")
        );
    }

    #[test]
    fn only_ordinary_root_kind_conjunctions_adapt() {
        let toolbar =
            view(json!({"kind":"any_of","children":[kind(&["spell"]),kind(&["background"])]}));
        assert_eq!(
            field_order(&toolbar),
            vec!["kind", "Level / Rank", RARITY, TRAITS]
        );
        assert!(toolbar.kind_scope.is_none());

        let exclusion = json!({"kind":"all_of","children":[kind(&["all_spells"]),
            {"kind":"not","predicate":kind(&["spell"])}]});
        let toolbar = view(exclusion.clone());
        assert_eq!(
            field_order(&toolbar),
            vec![
                "kind",
                "Rank",
                RARITY,
                TRAITS,
                TRADITION,
                CAST_ACTIONS,
                SPELL_DEFENSE
            ]
        );
        assert_eq!(serde_json::to_value(toolbar.kind_scope).unwrap(), exclusion);
        assert!(!toolbar.has_refinements);
        let only_rituals = view(json!({"kind":"all_of","children":[kind(&["all_spells"]),
            {"kind":"not","predicate":kind(&["spell", "cantrip", "focus_spell"])}]}));
        assert_eq!(
            field_order(&only_rituals),
            vec!["kind", "Rank", RARITY, TRAITS, CAST_TIME]
        );
        let empty = view(json!({"kind":"all_of","children":[kind(&["spell"]),
            {"kind":"not","predicate":kind(&["all_spells"])}]}));
        assert!(empty.kind_scope.is_none());
        assert_eq!(
            field_order(&empty),
            vec!["kind", "Level / Rank", RARITY, TRAITS]
        );
    }

    #[test]
    fn all_journal_packs_can_be_excluded_without_counting_search_results() {
        let filter = serde_json::from_value(json!({"kind":"all_of","children":[
            kind(&["all_equipment", "journal"]),
            {"kind":"not","predicate":kind(&["journal_pack/journals", "journal_pack/criticaldeck"])}
        ]}))
        .unwrap();
        let toolbar = kind_scope(
            &filter,
            &["journal_pack/journals", "journal_pack/criticaldeck"],
        )
        .unwrap();
        assert_eq!(toolbar.named_parent, Some("all_equipment"));
    }

    #[test]
    fn every_public_kind_has_its_approved_ordered_toolbar() {
        let expected: &[(&str, &[&str])] = &[
            ("action", &[TRAITS, "action.type", "action.category"]),
            ("affliction", &["Level", TRAITS]),
            ("all_deities", &["Level"]),
            ("all_equipment", &["Level", RARITY, TRAITS, PRICE, BULK]),
            (
                "all_spells",
                &[
                    "Rank",
                    RARITY,
                    TRAITS,
                    TRADITION,
                    CAST_ACTIONS,
                    SPELL_DEFENSE,
                ],
            ),
            ("ammunition", &["Level", RARITY, TRAITS, PRICE]),
            (
                "ancestry",
                &[RARITY, TRAITS, "ancestry.default_boosts", "ancestry.vision"],
            ),
            ("ancestry_feat", &["Level", RARITY, TRAITS, "action.type"]),
            ("ancestry_feature", &["Level", TRAITS]),
            (
                "armor",
                &[
                    "Level",
                    RARITY,
                    TRAITS,
                    "armor.category",
                    "armor.ac_bonus",
                    PRICE,
                ],
            ),
            ("army", &["Level", RARITY]),
            ("army_tactic", &["Level", TRAITS]),
            ("army_war_action", &[TRAITS, "action.count"]),
            (
                "background",
                &[
                    RARITY,
                    "background.restricted_attribute_boosts",
                    "background.skill_training",
                ],
            ),
            ("bonus_feat", &["Level", TRAITS, "action.type"]),
            (
                "cantrip",
                &[
                    "Rank",
                    RARITY,
                    TRAITS,
                    TRADITION,
                    CAST_ACTIONS,
                    SPELL_DEFENSE,
                ],
            ),
            (
                "focus_spell",
                &[
                    "Rank",
                    RARITY,
                    TRAITS,
                    TRADITION,
                    CAST_ACTIONS,
                    SPELL_DEFENSE,
                ],
            ),
            ("character", &["Level", "languages"]),
            (
                "character_advancement",
                &["Level", RARITY, TRAITS, "action.type"],
            ),
            ("character_creation", &[RARITY]),
            ("class", &[RARITY, "class.key_attributes"]),
            ("class_feat", &["Level", RARITY, TRAITS, "action.type"]),
            ("class_feature", &["Level", RARITY, TRAITS]),
            ("condition", &[]),
            (
                "consumable",
                &[
                    "Level",
                    RARITY,
                    TRAITS,
                    "consumable.category",
                    PRICE,
                    "physical.usage",
                ],
            ),
            ("container", &["Level", RARITY, TRAITS, PRICE, BULK]),
            ("creature", &["Level", RARITY, TRAITS]),
            ("deity", &["deity.domains.primary", "deity.favored_weapons"]),
            ("deity_boon", &["Level", RARITY, TRAITS]),
            ("deity_curse", &["Level"]),
            ("effect", &["Level", "effect.duration.unit"]),
            ("familiar", &[]),
            (
                "general_equipment",
                &["Level", RARITY, TRAITS, PRICE, "physical.usage", BULK],
            ),
            ("general_feat", &["Level", RARITY, TRAITS]),
            (
                "hazard",
                &[
                    "Level",
                    RARITY,
                    TRAITS,
                    "hazard.complexity",
                    "hazard.disable_skills",
                ],
            ),
            (
                "heritage",
                &[
                    RARITY,
                    TRAITS,
                    "heritage.ancestry.slug",
                    "heritage.versatile",
                ],
            ),
            ("journal", &[]),
            ("kingdom_activity", &[TRAITS]),
            ("kingdom_and_warfare", &["Level", TRAITS]),
            ("kingdom_feat", &["Level", TRAITS]),
            ("kingdom_feature", &["Level"]),
            ("kit", &[]),
            ("mythic_calling", &["Level", RARITY, TRAITS]),
            ("ritual", &["Rank", RARITY, TRAITS, CAST_TIME]),
            ("roll_table", &[]),
            (
                "shield",
                &[
                    "Level",
                    RARITY,
                    TRAITS,
                    "shield.hardness",
                    "shield.broken_threshold",
                    PRICE,
                ],
            ),
            ("skill_feat", &["Level", RARITY, TRAITS, "action.type"]),
            ("society_boon", &["Level", RARITY]),
            (
                "spell",
                &[
                    "Rank",
                    RARITY,
                    TRAITS,
                    TRADITION,
                    CAST_ACTIONS,
                    SPELL_DEFENSE,
                ],
            ),
            ("treasure", &["Level", PRICE]),
            ("vehicle", &["Level", RARITY, TRAITS, "body.size"]),
            (
                "weapon",
                &[
                    "Level",
                    RARITY,
                    TRAITS,
                    "weapon.category",
                    "weapon.damage.type",
                    "weapon.group",
                    PRICE,
                ],
            ),
        ];
        assert_eq!(
            expected.iter().map(|(id, _)| *id).collect::<BTreeSet<_>>(),
            ROOT_KINDS.iter().map(|choice| choice.id).collect(),
        );
        for (id, fields) in expected {
            let expected = std::iter::once("kind")
                .chain(fields.iter().copied())
                .collect::<Vec<_>>();
            assert_eq!(field_order(&view(kind(&[id]))), expected, "{id}");
        }
        for pack in ["journal_pack/journals", "journal_pack/criticaldeck"] {
            assert_eq!(field_order(&view(kind(&[pack]))), ["kind"], "{pack}");
        }
    }
}
