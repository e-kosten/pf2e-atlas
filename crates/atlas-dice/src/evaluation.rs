use crate::{
    DiceError, DieOutcome, RollExpression, RollOperator, RollOutcome, RollPreviewExpression,
};
use diceng::{BinaryOp, Expression, ParseResult, RollResult};

/// Parsed and bounded before any random outcomes are generated.
pub struct PreparedRoll {
    formula: String,
    expression: Expression,
    bounds: (i64, i64),
}

pub fn prepare(formula: &str) -> Result<PreparedRoll, DiceError> {
    // Bound parser recursion/allocation as well as evaluated work.
    if formula.is_empty() || formula.len() > 256 {
        return Err(DiceError::Limit);
    }
    let expression = match diceng::parse(formula) {
        ParseResult::Success(expr) => expr,
        ParseResult::Failure(errors) => {
            return Err(DiceError::Invalid(
                errors
                    .first()
                    .map(ToString::to_string)
                    .unwrap_or_else(|| "Invalid dice expression".into()),
            ));
        }
    };
    let bounds = crate::validation::validate(&expression, 0, &mut 0)?;
    Ok(PreparedRoll {
        formula: formula.into(),
        expression,
        bounds,
    })
}

pub fn roll(formula: &str) -> Result<RollOutcome, DiceError> {
    prepare(formula)?.roll()
}

impl PreparedRoll {
    /// Conservative inclusive limits proved by validation, without rolling dice.
    pub fn bounds(&self) -> (i64, i64) {
        self.bounds
    }

    /// Validated display shape, without evaluating or consuming randomness.
    pub fn preview_expression(&self) -> Result<RollPreviewExpression, DiceError> {
        fn project(expression: &Expression) -> Result<RollPreviewExpression, DiceError> {
            Ok(match expression {
                Expression::Dice(dice) => {
                    let (count, size) = match dice.atom {
                        diceng::DiceAtom::Standard { count, sides } => (count, sides),
                        diceng::DiceAtom::Percent { count } => (count, 100),
                        _ => return Err(DiceError::Unsupported),
                    };
                    RollPreviewExpression::Dice {
                        sides: vec![size; count as usize],
                    }
                }
                Expression::BinaryOp { op, left, right } => RollPreviewExpression::Binary {
                    operator: match op {
                        BinaryOp::Add => RollOperator::Add,
                        BinaryOp::Sub => RollOperator::Subtract,
                        BinaryOp::Mul => RollOperator::Multiply,
                        BinaryOp::Div => RollOperator::Divide,
                    },
                    left: Box::new(project(left)?),
                    right: Box::new(project(right)?),
                },
                Expression::UnaryMinus(inner) => RollPreviewExpression::Negate {
                    inner: Box::new(project(inner)?),
                },
                Expression::Literal(value) => RollPreviewExpression::Number { value: *value },
                _ => return Err(DiceError::Unsupported),
            })
        }
        project(&self.expression)
    }

    /// Expected value for ordinary additive dice pools; unavailable for other expressions.
    pub fn additive_average(&self) -> Option<f64> {
        let (dice, constant) = additive_pool(&self.expression)?;
        Some(
            constant as f64
                + dice
                    .iter()
                    .map(|sides| (f64::from(*sides) + 1.0) / 2.0)
                    .sum::<f64>(),
        )
    }

    /// Compare additive dice pools without rolling or ranking by averages.
    /// Returns no ordering when the pools trade dice count, size, or constants.
    pub fn compare_magnitude(&self, other: &Self) -> Option<std::cmp::Ordering> {
        let (a, ac) = additive_pool(&self.expression)?;
        let (b, bc) = additive_pool(&other.expression)?;
        let dominates = |dice: &[u32], constant: i64, rhs: &[u32], rhs_constant: i64| {
            constant >= rhs_constant
                && dice.len() >= rhs.len()
                && dice.iter().zip(rhs).all(|(left, right)| left >= right)
        };
        match (dominates(&a, ac, &b, bc), dominates(&b, bc, &a, ac)) {
            (true, true) => Some(std::cmp::Ordering::Equal),
            (true, false) => Some(std::cmp::Ordering::Greater),
            (false, true) => Some(std::cmp::Ordering::Less),
            _ => None,
        }
    }

    pub fn roll(&self) -> Result<RollOutcome, DiceError> {
        self.evaluate(diceng::RandomRng::new())
    }

    /// Re-evaluate submitted faces with the same engine used to roll the formula.
    /// This verifies the shape and arithmetic, without establishing who drew the faces.
    pub fn validate_outcome(&self, outcome: &RollOutcome) -> Result<(), DiceError> {
        fn collect_faces(
            expression: &RollExpression,
            faces: &mut Vec<i32>,
            depth: usize,
        ) -> Result<(), DiceError> {
            if depth > crate::validation::MAX_DEPTH {
                return Err(DiceError::Limit);
            }
            match expression {
                RollExpression::Number { .. } => {}
                RollExpression::Dice { dice, .. } => {
                    if faces.len() + dice.len() > crate::validation::MAX_DICE as usize {
                        return Err(DiceError::Limit);
                    }
                    faces.extend(dice.iter().map(|die| die.value));
                }
                RollExpression::Binary { left, right, .. } => {
                    collect_faces(left, faces, depth + 1)?;
                    collect_faces(right, faces, depth + 1)?;
                }
                RollExpression::Negate { inner, .. } => collect_faces(inner, faces, depth + 1)?,
            }
            Ok(())
        }

        struct SubmittedFaces<'a> {
            faces: &'a mut std::vec::IntoIter<i32>,
            valid: &'a mut bool,
        }
        impl diceng::DiceRng for SubmittedFaces<'_> {
            fn roll(&mut self, sides: u32) -> u32 {
                if let Some(face) = self.faces.next().and_then(|face| u32::try_from(face).ok())
                    && (1..=sides).contains(&face)
                {
                    return face;
                }
                *self.valid = false;
                // Complete this bounded evaluation, then reject the whole outcome.
                1
            }
        }

        if self.formula != outcome.formula {
            return Err(DiceError::ResultShape);
        }
        let mut faces = Vec::new();
        collect_faces(&outcome.expression, &mut faces, 0)?;
        let mut faces = faces.into_iter();
        let mut valid = true;
        let rebuilt = self.evaluate(SubmittedFaces {
            faces: &mut faces,
            valid: &mut valid,
        })?;
        if !valid || faces.next().is_some() || &rebuilt != outcome {
            return Err(DiceError::ResultShape);
        }
        Ok(())
    }

    fn evaluate(&self, rng: impl diceng::DiceRng) -> Result<RollOutcome, DiceError> {
        let result = diceng::Roller::new(rng).roll(&self.expression);
        Ok(RollOutcome {
            formula: self.formula.clone(),
            total: result.value(),
            expression: project(&result)?,
        })
    }
}

fn additive_pool(expression: &Expression) -> Option<(Vec<u32>, i64)> {
    let (mut dice, constant) = match expression {
        Expression::Literal(value) => (vec![], i64::from(*value)),
        Expression::Dice(dice) if dice.filters.is_empty() => {
            let (count, sides) = match dice.atom {
                diceng::DiceAtom::Standard { count, sides } => (count, sides),
                diceng::DiceAtom::Percent { count } => (count, 100),
                _ => return None,
            };
            (vec![sides; count as usize], 0)
        }
        Expression::BinaryOp {
            op: BinaryOp::Add,
            left,
            right,
        } => {
            let (mut a, ac) = additive_pool(left)?;
            let (b, bc) = additive_pool(right)?;
            a.extend(b);
            (a, ac + bc)
        }
        Expression::BinaryOp {
            op: BinaryOp::Sub,
            left,
            right,
        } => {
            let (a, ac) = additive_pool(left)?;
            let (b, bc) = additive_pool(right)?;
            if !b.is_empty() {
                return None;
            }
            (a, ac - bc)
        }
        _ => return None,
    };
    dice.sort_unstable_by(|a, b| b.cmp(a));
    Some((dice, constant))
}

fn project(result: &RollResult) -> Result<RollExpression, DiceError> {
    Ok(match result {
        RollResult::Literal { value } => RollExpression::Number { value: *value },
        RollResult::Die { .. } | RollResult::DicePool { .. } | RollResult::Filtered { .. } => {
            let mut dice = Vec::new();
            collect_dice(result, true, &mut dice)?;
            RollExpression::Dice {
                dice,
                total: result.value(),
            }
        }
        RollResult::BinaryOp {
            op,
            left,
            right,
            value,
        } => RollExpression::Binary {
            operator: match op {
                BinaryOp::Add => RollOperator::Add,
                BinaryOp::Sub => RollOperator::Subtract,
                BinaryOp::Mul => RollOperator::Multiply,
                BinaryOp::Div => RollOperator::Divide,
            },
            left: Box::new(project(left)?),
            right: Box::new(project(right)?),
            total: *value,
        },
        RollResult::UnaryMinus { inner, value } => RollExpression::Negate {
            inner: Box::new(project(inner)?),
            total: *value,
        },
        _ => return Err(DiceError::ResultShape),
    })
}
fn collect_dice(
    result: &RollResult,
    kept: bool,
    dice: &mut Vec<DieOutcome>,
) -> Result<(), DiceError> {
    match result {
        RollResult::Die { sides, value } => dice.push(DieOutcome {
            sides: *sides,
            value: *value,
            kept,
        }),
        RollResult::DicePool { results, .. } => {
            for r in results {
                collect_dice(r, kept, dice)?;
            }
        }
        RollResult::Filtered {
            original,
            kept: retained,
            ..
        } => {
            let mut remaining = std::collections::BTreeMap::new();
            for r in retained {
                let RollResult::Die { sides, value } = r else {
                    return Err(DiceError::ResultShape);
                };
                *remaining.entry((*sides, *value)).or_insert(0usize) += 1;
            }
            let start = dice.len();
            collect_dice(original, kept, dice)?;
            // Keep the original draw order. Equal faces have no identity in the
            // library's retained list; assign tied retained faces left to right.
            for die in &mut dice[start..] {
                let count = remaining.entry((die.sides, die.value)).or_default();
                die.kept = kept && *count > 0;
                *count = count.saturating_sub(1);
            }
            if remaining.values().any(|count| *count != 0) {
                return Err(DiceError::ResultShape);
            }
        }
        _ => return Err(DiceError::ResultShape),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Faces(std::vec::IntoIter<u32>);
    impl diceng::DiceRng for Faces {
        fn roll(&mut self, sides: u32) -> u32 {
            let n = self.0.next().expect("unexpected random draw");
            assert!((1..=sides).contains(&n));
            n
        }
    }
    fn fixed(formula: &str, values: Vec<u32>) -> RollOutcome {
        prepare(formula)
            .unwrap()
            .evaluate(Faces(values.into_iter()))
            .unwrap()
    }
    #[test]
    fn mixed_pools_preserve_sides_and_arithmetic() {
        let r = fixed("(1d8 + 1d6 + 4) * 2", vec![8, 6]);
        assert_eq!(r.total, 36);
        let die = |sides, value| RollExpression::Dice {
            dice: vec![DieOutcome {
                sides,
                value,
                kept: true,
            }],
            total: value,
        };
        let binary = |operator, left, right, total| RollExpression::Binary {
            operator,
            left: Box::new(left),
            right: Box::new(right),
            total,
        };
        let pool = binary(RollOperator::Add, die(8, 8), die(6, 6), 14);
        let modified = binary(
            RollOperator::Add,
            pool,
            RollExpression::Number { value: 4 },
            18,
        );
        assert_eq!(
            r.expression,
            binary(
                RollOperator::Multiply,
                modified,
                RollExpression::Number { value: 2 },
                36
            )
        );
    }
    #[test]
    fn filtered_dice_preserve_draw_order_and_mark_the_selected_position() {
        for (formula, values, flags, total) in [
            ("2d20kh1", vec![3, 19], vec![false, true], 19),
            ("2d20kh1", vec![19, 3], vec![true, false], 19),
            ("2d20kl1", vec![3, 19], vec![true, false], 3),
            ("2d20kl1", vec![19, 3], vec![false, true], 3),
            ("2d20kh1", vec![7, 7], vec![true, false], 7),
            (
                "4d6kh2",
                vec![4, 6, 1, 4],
                vec![true, true, false, false],
                10,
            ),
        ] {
            let r = fixed(formula, values.clone());
            let RollExpression::Dice { dice, .. } = r.expression else {
                panic!()
            };
            assert_eq!(
                dice.iter().map(|d| d.value).collect::<Vec<_>>(),
                values.iter().map(|v| *v as i32).collect::<Vec<_>>()
            );
            assert_eq!(dice.iter().map(|d| d.kept).collect::<Vec<_>>(), flags);
            assert_eq!(r.total, total, "{formula} with {values:?}");
        }
    }
    #[test]
    fn submitted_outcomes_reuse_formula_arithmetic_and_keep_rules() {
        let formula = "2d20kh1-2";
        let expected = fixed(formula, vec![3, 19]);
        let dice = prepare(formula).unwrap();
        assert!(dice.validate_outcome(&expected).is_ok());
        let mut wrong_total = expected.clone();
        wrong_total.total += 1;
        assert!(matches!(
            dice.validate_outcome(&wrong_total),
            Err(DiceError::ResultShape)
        ));
        fn discarded(outcome: &mut RollOutcome) -> &mut DieOutcome {
            let RollExpression::Binary { left, .. } = &mut outcome.expression else {
                panic!("expected a subtraction");
            };
            let RollExpression::Dice { dice: faces, .. } = left.as_mut() else {
                panic!("expected a dice pool");
            };
            &mut faces[0]
        }
        let mut invalid_face = expected.clone();
        discarded(&mut invalid_face).value = 0;
        assert!(matches!(
            dice.validate_outcome(&invalid_face),
            Err(DiceError::ResultShape)
        ));
        let mut wrong_keep = expected;
        discarded(&mut wrong_keep).kept = true;
        assert!(matches!(
            dice.validate_outcome(&wrong_keep),
            Err(DiceError::ResultShape)
        ));
    }

    #[test]
    fn rejects_unbounded_unsupported_and_unsafe_before_rolling() {
        for formula in ["201d6", "100d6+101d6", "1000000*1000000", "1d1001"] {
            assert!(
                matches!(prepare(formula), Err(DiceError::Limit)),
                "{formula}"
            );
        }
        for formula in ["1d6!", "4d6dh1", "dF"] {
            assert!(
                matches!(prepare(formula), Err(DiceError::Unsupported)),
                "{formula}"
            );
        }
        for formula in ["d6/0", "d6/(d2-1)"] {
            assert!(
                matches!(prepare(formula), Err(DiceError::Invalid(_))),
                "{formula}"
            );
        }
        for formula in [
            "1d0",
            "0d6",
            "1d6r1",
            "2d20kh3",
            "@actor.level",
            "d6[fire]",
            "d{1,2}",
            "d6 garbage",
        ] {
            assert!(prepare(formula).is_err(), "{formula}");
        }
    }
    #[test]
    fn signed_modifiers_and_division_follow_library_integer_semantics() {
        assert_eq!(fixed("1d20-5", vec![3]).total, -2);
        assert_eq!(fixed("-(1d6+1)/2", vec![4]).total, -2);
        assert_eq!(fixed("200d2", vec![1; 200]).total, 200);
    }

    #[test]
    fn magnitude_comparison_handles_additive_pools_without_expected_value_ranking() {
        use std::cmp::Ordering::*;
        for (a, b, expected) in [
            ("2d6", "1d6", Some(Greater)),
            ("1d4", "1d6", Some(Less)),
            ("1d6+2", "2+1d6", Some(Equal)),
            ("1d6+1d8", "1d8+1d6", Some(Equal)),
            ("1d12", "2d6", None),
            ("1d6+2", "1d8", None),
            ("2d20kh1", "1d20", None),
        ] {
            assert_eq!(
                prepare(a).unwrap().compare_magnitude(&prepare(b).unwrap()),
                expected,
                "{a} versus {b}"
            );
        }
        let pool = prepare("2d6+3").unwrap();
        assert_eq!(pool.bounds(), (5, 15));
        assert_eq!(pool.additive_average(), Some(10.0));
        assert_eq!(prepare("2d20kh1").unwrap().additive_average(), None);
    }
}

#[cfg(test)]
mod preview_tests {
    use super::*;
    #[test]
    fn preview_preserves_arithmetic_without_inventing_outcomes() {
        assert_eq!(
            prepare("2d6+3").unwrap().preview_expression().unwrap(),
            RollPreviewExpression::Binary {
                operator: RollOperator::Add,
                left: Box::new(RollPreviewExpression::Dice { sides: vec![6, 6] }),
                right: Box::new(RollPreviewExpression::Number { value: 3 }),
            }
        );
        assert_eq!(
            prepare("2d20kh1").unwrap().preview_expression().unwrap(),
            RollPreviewExpression::Dice {
                sides: vec![20, 20]
            }
        );
        assert_eq!(
            prepare("-(1d8+2)*1d4")
                .unwrap()
                .preview_expression()
                .unwrap(),
            RollPreviewExpression::Binary {
                operator: RollOperator::Multiply,
                left: Box::new(RollPreviewExpression::Negate {
                    inner: Box::new(RollPreviewExpression::Binary {
                        operator: RollOperator::Add,
                        left: Box::new(RollPreviewExpression::Dice { sides: vec![8] }),
                        right: Box::new(RollPreviewExpression::Number { value: 2 }),
                    }),
                }),
                right: Box::new(RollPreviewExpression::Dice { sides: vec![4] }),
            }
        );
        assert_eq!(
            prepare("1d%").unwrap().preview_expression().unwrap(),
            RollPreviewExpression::Dice { sides: vec![100] }
        );
        assert_eq!(
            prepare("5").unwrap().preview_expression().unwrap(),
            RollPreviewExpression::Number { value: 5 }
        );
    }
}
