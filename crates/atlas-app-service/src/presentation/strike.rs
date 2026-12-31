//! Backend-owned ordinary strike attack progression shared by reads and roll intent.
use atlas_app_model::StrikeAttackOptionView;

pub(crate) fn project_attack_options(
    modifier: Option<i64>,
    agile: Option<bool>,
) -> Vec<StrikeAttackOptionView> {
    crate::encounters::attack_progression(modifier, agile)
        .into_iter()
        .map(|(number, modifier)| StrikeAttackOptionView {
            attack_number: number,
            label: match number {
                1 => "Attack",
                2 => "Second attack",
                _ => "Third attack",
            }
            .into(),
            modifier,
        })
        .collect()
}
