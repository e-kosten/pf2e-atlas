use crate::{AppServiceError, AppServiceResult, AtlasAppService};
use atlas_app_model::{FlatCheckRollView, RollFlatCheckRequest};

impl AtlasAppService {
    pub fn roll_flat_check(
        &self,
        request: RollFlatCheckRequest,
    ) -> AppServiceResult<FlatCheckRollView> {
        roll(request)
    }
}
fn roll(request: RollFlatCheckRequest) -> AppServiceResult<FlatCheckRollView> {
    if !(0..=100).contains(&request.dc) {
        return Err(AppServiceError::invalid_request(
            "DC must be between 0 and 100.",
        ));
    }
    let outcome = atlas_dice::roll("1d20")
        .map_err(|error| AppServiceError::invalid_request(error.to_string()))?;
    let success = i64::from(outcome.total) >= request.dc;
    Ok(FlatCheckRollView {
        dc: request.dc,
        outcome,
        success,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reference_checks_use_a_d20_and_compare_to_dc_without_critical_adjustments() {
        for dc in [0, 11, 21, 100] {
            let result = roll(RollFlatCheckRequest { dc }).unwrap();
            assert_eq!(result.dc, dc);
            assert_eq!(result.outcome.formula, "1d20");
            assert!((1..=20).contains(&result.outcome.total));
            assert_eq!(result.success, i64::from(result.outcome.total) >= dc);
        }
        for dc in [-1, 101] {
            assert_eq!(
                roll(RollFlatCheckRequest { dc })
                    .unwrap_err()
                    .into_app_error()
                    .code,
                atlas_app_model::AppErrorCode::InvalidRequest
            );
        }
    }
}
