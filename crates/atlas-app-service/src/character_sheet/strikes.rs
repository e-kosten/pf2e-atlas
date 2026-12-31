use super::{fact_value, normalize::text, value};
use crate::pathbuilder_sheet::{ImportedField, ImportedWeapon};
use atlas_app_model::{ActorActivityView, SheetStrikeView};
use atlas_record::source_record::ItemSourceView;

pub(super) struct WeaponDie<'a> {
    original: Option<&'a str>,
    parsed: Option<Dice<'a>>,
}

struct Dice<'a> {
    token: &'a str,
    count: Option<u16>,
    faces: u8,
}

impl<'a> WeaponDie<'a> {
    pub(super) fn from_export(weapon: &'a ImportedWeapon) -> Self {
        let original = text(&weapon.die);
        Self {
            original,
            parsed: original.and_then(parse_dice),
        }
    }

    pub(super) fn token(&self) -> Option<&'a str> {
        self.parsed.as_ref().map(|dice| dice.token)
    }
}

pub(super) fn imported(
    weapon: &ImportedWeapon,
    die: &WeaponDie<'_>,
    definition: Option<ItemSourceView<'_>>,
    striking: Option<u8>,
    checked_type: Option<&str>,
) -> Option<SheetStrikeView> {
    let attack = value(&weapon.attack).copied();
    let bonus = value(&weapon.damage_bonus).copied();
    let kind = text(&weapon.damage_type).map(super::inventory::damage_type);
    let complete = (|| {
        let Dice { count, faces, .. } = *die.parsed.as_ref()?;
        let checked_type = checked_type?;
        let count = count.or_else(|| {
            if !can_derive_dice(weapon) {
                return None;
            }
            let definition = definition?;
            if definition.weapon_damage_dice().value()?.as_u64()? != 1
                || definition.weapon_damage_die_faces().value()?.as_u64()? != u64::from(faces)
                || crate::presentation::source_token(definition.weapon_damage_type().value()?)?
                    != checked_type
            {
                return None;
            }
            Some(u16::from(striking?) + 1)
        })?;
        let bonus = bonus?;
        let modifier = if bonus == 0 {
            String::new()
        } else {
            format!("{bonus:+}")
        };
        Some(fact_value(
            "Weapon damage",
            format!("{count}d{faces}{modifier} {checked_type}"),
        ))
    })();
    let damage = complete.map_or_else(
        || {
            [
                die.original.map(|value| fact_value("Damage die", value)),
                bonus.map(|value| fact_value("Damage bonus", format!("{value:+}"))),
                kind.map(|value| fact_value("Damage type", value)),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
        },
        |part| vec![part],
    );
    (attack.is_some() || !damage.is_empty()).then_some(SheetStrikeView { attack, damage })
}

fn can_derive_dice(weapon: &ImportedWeapon) -> bool {
    [&weapon.increased_dice, &weapon.is_inventor]
        .into_iter()
        .all(|flag| matches!(flag, ImportedField::Missing | ImportedField::Value(false)))
}

fn parse_dice(expression: &str) -> Option<Dice<'_>> {
    let (count, _) = expression.split_once('d')?;
    let token = &expression[count.len()..];
    let count = if count.is_empty() {
        None
    } else {
        Some(count.parse::<u16>().ok().filter(|&count| count > 0)?)
    };
    let faces = match token {
        "d4" => 4,
        "d6" => 6,
        "d8" => 8,
        "d10" => 10,
        "d12" => 12,
        _ => return None,
    };
    Some(Dice {
        token,
        count,
        faces,
    })
}

pub(super) fn base(item: ItemSourceView<'_>) -> Option<SheetStrikeView> {
    let dice = item.weapon_damage_dice().value()?.as_u64()?;
    let faces = item.weapon_damage_die_faces().value()?;
    if dice == 0 {
        return None;
    }
    let kind = item
        .weapon_damage_type()
        .value()
        .and_then(crate::presentation::source_token);
    let formula = format!("{dice}d{faces}");
    let damage = kind.map_or_else(|| formula.clone(), |kind| format!("{formula} {kind}"));
    Some(SheetStrikeView {
        attack: None,
        damage: vec![fact_value("Base damage", damage)],
    })
}

pub(super) fn authored(activity: &ActorActivityView) -> SheetStrikeView {
    let damage = activity
        .damage
        .value
        .iter()
        .flatten()
        .filter_map(|part| {
            let formula = part.formula.value.as_deref()?;
            let label = part.category.value.as_deref().map_or_else(
                || "Damage".to_owned(),
                |category| format!("{} damage", super::sentence_case(category)),
            );
            let typed = part.damage_type.value.as_ref().map_or_else(
                || formula.to_owned(),
                |kind| format!("{formula} {}", kind.label.to_lowercase()),
            );
            Some(fact_value(label, typed))
        })
        .collect();
    SheetStrikeView {
        attack: activity
            .attack
            .value
            .as_ref()
            .and_then(serde_json::Number::as_i64),
        damage,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_foundry_model::{SourceContext, parse_item_source_pf2e};
    use serde_json::json;

    fn imported(
        weapon: &ImportedWeapon,
        definition: Option<ItemSourceView<'_>>,
        striking: Option<u8>,
        checked_type: Option<&str>,
    ) -> Option<SheetStrikeView> {
        super::imported(
            weapon,
            &WeaponDie::from_export(weapon),
            definition,
            striking,
            checked_type,
        )
    }

    fn definition() -> atlas_foundry_model::generated::ItemSourcePF2e {
        parse_item_source_pf2e(
            SourceContext::new("character-sheet", "test weapon", "$"),
            br#"{"name":"Warhammer","type":"weapon","system":{"damage":{"dice":1,"die":"d8","damageType":"bludgeoning"}}}"#,
        )
        .unwrap()
    }

    #[test]
    fn import_damage_respects_explicit_count_and_only_derives_from_checked_base() {
        let base = definition();
        let base = Some(ItemSourceView::from(&base));
        let weapon = |die| {
            serde_json::from_value::<ImportedWeapon>(json!({
                "name":"Warhammer","attack":38,"damageType":"B","die":die,"damageBonus":13
            }))
            .unwrap()
        };
        let checked = imported(&weapon("d8"), base, Some(2), Some("bludgeoning")).unwrap();
        assert_eq!(checked.attack, Some(38));
        assert_eq!(
            checked.damage,
            [fact_value("Weapon damage", "3d8+13 bludgeoning")]
        );

        let explicit = imported(&weapon("2d8"), base, Some(2), Some("bludgeoning")).unwrap();
        assert_eq!(
            explicit.damage,
            [fact_value("Weapon damage", "2d8+13 bludgeoning")]
        );

        for (die, base, tier) in [
            ("d8", None, Some(2)),
            ("d8", base, None),
            ("d6", base, Some(2)),
        ] {
            let partial = imported(&weapon(die), base, tier, Some("bludgeoning")).unwrap();
            assert_eq!(partial.damage[0], fact_value("Damage die", die));
            assert_eq!(partial.damage[1], fact_value("Damage bonus", "+13"));
            assert_eq!(partial.damage[2], fact_value("Damage type", "Bludgeoning"));
        }
    }

    #[test]
    fn authored_weapon_base_and_known_zero_bonus_keep_their_distinct_meanings() {
        let item = definition();
        let weapon = base(ItemSourceView::from(&item)).unwrap();
        assert_eq!(weapon.attack, None);
        assert_eq!(
            weapon.damage,
            [fact_value("Base damage", "1d8 bludgeoning")]
        );

        let explicit = serde_json::from_value::<ImportedWeapon>(json!({
            "name":"Warhammer","attack":0,"damageType":"B","die":"1d8","damageBonus":0
        }))
        .unwrap();
        let strike = imported(&explicit, None, None, Some("bludgeoning")).unwrap();
        assert_eq!(strike.attack, Some(0));
        assert_eq!(
            strike.damage,
            [fact_value("Weapon damage", "1d8 bludgeoning")]
        );
    }

    #[test]
    fn ambiguous_variant_flags_allow_only_an_explicit_damage_count() {
        let item = definition();
        let base = Some(ItemSourceView::from(&item));
        for flag in ["increasedDice", "isInventor"] {
            let partial = [
                fact_value("Damage die", "d8"),
                fact_value("Damage bonus", "+13"),
                fact_value("Damage type", "Bludgeoning"),
            ];
            let derived = [fact_value("Weapon damage", "3d8+13 bludgeoning")];
            for (supplied, expected) in [
                (json!(true), partial.as_slice()),
                (json!(null), &partial),
                (json!("true"), &partial),
                (json!(false), &derived),
            ] {
                let mut source = json!({
                    "name":"Warhammer","damageType":"B","die":"d8","damageBonus":13,
                });
                source[flag] = supplied.clone();
                let weapon = serde_json::from_value(source.clone()).unwrap();
                let dice = imported(&weapon, base, Some(2), Some("bludgeoning")).unwrap();
                assert_eq!(dice.damage, expected, "{flag}={supplied}");

                source["die"] = json!("2d8");
                let weapon = serde_json::from_value(source).unwrap();
                let explicit = imported(&weapon, base, Some(2), Some("bludgeoning")).unwrap();
                assert_eq!(
                    explicit.damage,
                    [fact_value("Weapon damage", "2d8+13 bludgeoning")],
                    "{flag}={supplied}"
                );
            }
        }
    }
}
