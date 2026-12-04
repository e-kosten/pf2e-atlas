use super::*;
use atlas_record::source_record::ActorQueryView;

pub(crate) fn authored_stealth(node: SourceNodeView<'_>) -> NumberFactView {
    number(omit_null_leaf(
        ActorQueryView { source: node }.hazard_stealth(),
    ))
}

pub(crate) fn authored_complexity(node: SourceNodeView<'_>) -> FactView<bool> {
    fact(ActorQueryView { source: node }.hazard_complexity())
}

pub(crate) fn detection_dc(stealth: &NumberFactView) -> NumberFactView {
    let add_ten = |value: i64| value.checked_add(10);
    let mut dc = derived(stealth, add_ten);
    dc.adjustment = stealth.adjustment.as_ref().and_then(|adjustment| {
        let authored = derive_number(&adjustment.authored, add_ten)?;
        Some(atlas_app_model::NumberAdjustmentView {
            authored,
            ..adjustment.clone()
        })
    });
    dc
}

pub(super) fn refresh(body: &mut RecordBodyView) {
    if let RecordBodyView::Hazard(hazard) = body {
        hazard.detection_dc = detection_dc(&hazard.stealth);
        hazard.broken_threshold = if hazard.actor.maximum_hp.value == Some(0.into()) {
            number(SourceFieldView::NotApplicable)
        } else {
            derived(&hazard.actor.maximum_hp, |value| {
                (value > 0).then_some(value / 2)
            })
        };
    }
}

fn derived(source: &NumberFactView, calculate: impl FnOnce(i64) -> Option<i64>) -> NumberFactView {
    let mut result = NumberFactView {
        state: source.state,
        value: None,
        adjustment: None,
    };
    if source.state == QueryFieldState::Value {
        result.value = source
            .value
            .as_ref()
            .and_then(|value| derive_number(value, calculate));
        if result.value.is_none() {
            result.state = QueryFieldState::Invalid;
        }
    }
    result
}

fn derive_number(
    source: &serde_json::Number,
    calculate: impl FnOnce(i64) -> Option<i64>,
) -> Option<serde_json::Number> {
    const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;
    source
        .as_i64()
        .filter(|value| value.unsigned_abs() <= MAX_SAFE_INTEGER)
        .and_then(calculate)
        .filter(|value| value.unsigned_abs() <= MAX_SAFE_INTEGER)
        .map(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn derived_readouts_preserve_zero_and_unknown_without_overflow() {
        let source = |value| NumberFactView {
            state: QueryFieldState::Value,
            value: Some(value),
            adjustment: None,
        };
        for (input, expected) in [(0, 10), (-1, 9)] {
            assert_eq!(
                derived(&source(input.into()), |n| n.checked_add(10)).value,
                Some(expected.into())
            );
        }
        assert_eq!(
            derived(&source(25.into()), |n| (n > 0).then_some(n / 2)).value,
            Some(12.into())
        );
        assert_eq!(
            derived(&source(i64::MAX.into()), |n| n.checked_add(10)).state,
            QueryFieldState::Invalid
        );
        let missing = number(SourceFieldView::Missing);
        assert_eq!(derived(&missing, |n| Some(n / 2)), missing);
    }

    #[test]
    fn detection_dc_explains_the_same_modifiers_as_stealth() {
        use atlas_app_model::{NumberAdjustmentView, StatModifierTypeView, StatModifierView};
        let mut stealth = NumberFactView {
            state: QueryFieldState::Value,
            value: Some(15.into()),
            adjustment: Some(NumberAdjustmentView {
                authored: 17.into(),
                applied: vec![StatModifierView {
                    source: "clumsy".into(),
                    label: "Clumsy".into(),
                    modifier_type: StatModifierTypeView::Status,
                    value: -2,
                }],
                suppressed: vec![StatModifierView {
                    source: "gm".into(),
                    label: "Distraction".into(),
                    modifier_type: StatModifierTypeView::Status,
                    value: -1,
                }],
                notes: vec![atlas_app_model::RuntimeEffectNoteView {
                    source: "fixture".into(),
                    label: "Detection".into(),
                    reason: "Check the hazard's requirements.".into(),
                }],
            }),
        };
        let dc = detection_dc(&stealth);
        let mut expected = stealth.adjustment.clone().unwrap();
        expected.authored = 27.into();
        assert_eq!(dc.value, Some(25.into()));
        assert_eq!(dc.adjustment, Some(expected.clone()));

        let missing = detection_dc(&NumberFactView {
            state: QueryFieldState::Missing,
            value: None,
            adjustment: stealth.adjustment.clone(),
        });
        assert_eq!(missing.state, QueryFieldState::Missing);
        assert_eq!(missing.value, None);
        assert_eq!(missing.adjustment, Some(expected));

        stealth.adjustment.as_mut().unwrap().authored = 9_007_199_254_740_991_i64.into();
        assert_eq!(detection_dc(&stealth).value, Some(25.into()));
        assert_eq!(detection_dc(&stealth).adjustment, None);
    }
}
