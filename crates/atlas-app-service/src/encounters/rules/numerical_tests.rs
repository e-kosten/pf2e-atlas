use super::super::conditions::{ConditionRule, modeled_condition_by_rule};
use super::super::stat_block::{AbilityDomain, StatisticTarget};
use super::*;
use atlas_local_state::*;
use serde_json::json;

pub(super) fn participant() -> EncounterParticipant {
    EncounterParticipant {
        manual_trackers: vec![],
        adjustments: vec![],
        ability_states: vec![],
        turn_resources: None,
        level_override: None,
        base_death_threshold: 4,
        persistent_precedence: vec![],
        track_dying: false,
        mortality: Default::default(),
        spell_resources: vec![],
        expended_spells: vec![],
        revision: 0,
        hp_origin: ParticipantHpOrigin::Explicit,
        variant_origin: ParticipantVariantOrigin::Explicit,
        participant_key: "p".into(),
        record_key: None,
        participant_kind: ParticipantKind::Creature,
        participant_variant: ParticipantVariant::Normal,
        position: 0,
        display_name: "Creature".into(),
        record_title_snapshot: None,
        record_kind_snapshot: None,
        side: ParticipantSide::Enemy,
        initiative: None,
        initiative_order: 0,
        max_hp: Some(60),
        current_hp: Some(37),
        temporary_hp: 0,
        defeated: false,
        hazard_disabled: false,
        hidden: false,
        note: None,
        created_at: String::new(),
        updated_at: String::new(),
        conditions: vec![],
    }
}
pub(super) fn condition(
    id: i64,
    rule: ConditionRule,
    value: Option<i64>,
) -> EncounterParticipantCondition {
    let definition = modeled_condition_by_rule(rule).unwrap();
    EncounterParticipantCondition {
        condition_id: id,
        condition_key: Some(definition.condition_ref.into()),
        name: definition.name.into(),
        value,
        source_participant_key: None,
        scope: Default::default(),
        extra_action: Default::default(),
        immunity_override: false,
        parameters: Default::default(),
        origin: None,
        duration: None,
        note: None,
        created_at: String::new(),
        updated_at: String::new(),
    }
}
pub(super) fn source_baseline() -> super::super::stat_block::StatBlockView {
    let input = atlas_search::test_support::record(
        "actors",
        "Actor",
        json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Caster", "system":{"details":{"level":{"value":4}}, "attributes":{"adjustment":null,"ac":{"value":20},"hp":{"max":60}}, "abilities":{"str":{"mod":3},"dex":{"mod":2},"con":{"mod":2},"int":{"mod":4},"wis":{"mod":3},"cha":{"mod":1}}, "perception":{"mod":11,"senses":[],"vision":true}}, "items":[
            {"_id":"bbbbbbbbbbbbbbbb","type":"spellcastingEntry","name":"Arcane","system":{"ability":{"value":"int"},"spelldc":{"value":12,"dc":22}}},
            {"_id":"cccccccccccccccc","type":"spell","name":"Bolt","system":{"level":{"value":1},"location":{"value":"bbbbbbbbbbbbbbbb"},"traits":{"value":["attack"]},"ritual":null,"damage":{"first":{"formula":"1d6","type":"fire","kinds":["damage"],"category":null}}}},
            {"_id":"dddddddddddddddd","type":"melee","name":"Finesse claw","system":{"range":null,"bonus":{"value":14},"traits":{"value":["finesse"]},"damageRolls":{"first":{"damage":"1d6+4","damageType":"slashing","category":null}}}}
        ]}),
    );
    super::authored_stat_baseline(&input.record, "fixture", None).unwrap()
}
#[test]
fn typed_spell_statistics_and_damage_share_variant_and_condition_policy() {
    let baseline = source_baseline();
    let mut participant = participant();
    participant.participant_variant = ParticipantVariant::Elite;
    participant.conditions = vec![
        condition(1, ConditionRule::Sickened, Some(2)),
        condition(2, ConditionRule::Stupefied, Some(3)),
        condition(3, ConditionRule::Enfeebled, Some(2)),
        condition(4, ConditionRule::Clumsy, Some(1)),
        condition(5, ConditionRule::Drained, Some(1)),
    ];
    let original = participant.clone();
    let projected = project_participant(&participant, &baseline, true, &[]);
    let spell = projected
        .activities
        .iter()
        .find(|activity| activity.label == "Bolt")
        .unwrap();
    assert_eq!(spell.rolls[0].adjusted_value.as_i64(), Some(11));
    assert_eq!(
        spell
            .difficulty_class
            .as_ref()
            .unwrap()
            .adjusted_value
            .as_i64(),
        Some(21)
    );
    assert_eq!(spell.damage[0].adjusted_formula.as_deref(), Some("(1d6)+4"));
    let strike = projected
        .activities
        .iter()
        .find(|activity| activity.label == "Finesse claw")
        .unwrap();
    assert_eq!(strike.rolls[0].adjusted_value.as_i64(), Some(14));
    assert_eq!(strike.damage[0].adjusted_formula, None);
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::HitPointMaximum)
            .unwrap()
            .as_i64(),
        Some(55)
    );
    assert_eq!(participant, original);
    participant.conditions.reverse();
    let reordered = project_participant(&participant, &baseline, true, &[]);
    assert_eq!(
        reordered.effective_stat(&StatisticTarget::HitPointMaximum),
        projected.effective_stat(&StatisticTarget::HitPointMaximum)
    );
    assert_eq!(
        reordered
            .activities
            .iter()
            .find(|activity| activity.label == "Bolt")
            .unwrap()
            .rolls[0]
            .adjusted_value,
        spell.rolls[0].adjusted_value
    );
}
#[test]
fn unconscious_grants_compete_without_erasing_independent_off_guard() {
    let mut participant = participant();
    participant.conditions = vec![
        condition(1, ConditionRule::Unconscious, None),
        condition(2, ConditionRule::OffGuard, None),
    ];
    let projected = project_participant(&participant, &source_baseline(), true, &[]);
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::ArmorClass)
            .unwrap()
            .as_i64(),
        Some(14)
    );
    assert_eq!(projected.senses[0].available, Some(false));
    participant.conditions.remove(0);
    let projected = project_participant(&participant, &source_baseline(), true, &[]);
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::ArmorClass)
            .unwrap()
            .as_i64(),
        Some(18)
    );
    assert_eq!(projected.senses[0].available, Some(true));
}
#[test]
fn petrified_replacement_does_not_require_or_invent_authored_defenses() {
    let input = atlas_search::test_support::record(
        "actors",
        "Actor",
        json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","system":{"attributes":{"adjustment":null}}}),
    );
    let baseline = super::authored_stat_baseline(&input.record, "fixture", None).unwrap();
    assert!(
        baseline
            .effective_stat(&StatisticTarget::ArmorClass)
            .is_none()
    );
    let mut participant = participant();
    participant.conditions = vec![condition(7, ConditionRule::Petrified, None)];
    let projected = project_participant(&participant, &baseline, true, &[]);
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::ArmorClass)
            .unwrap()
            .as_i64(),
        Some(9)
    );
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::Hardness)
            .unwrap()
            .as_i64(),
        Some(8)
    );
    assert!(
        !projected
            .values
            .iter()
            .any(|value| value.target == StatisticTarget::ArmorClass)
    );
    assert_eq!(projected.replacements[0].source, "condition:7");
}
#[test]
fn scoped_restrained_suppresses_only_the_overlapping_grabbed_cause() {
    let mut participant = participant();
    let mut restrained = condition(2, ConditionRule::Restrained, None);
    restrained.scope = ConditionScope::SelectedParticipants {
        participant_keys: vec!["a".into()],
    };
    participant.conditions = vec![condition(1, ConditionRule::Grabbed, None), restrained];
    let general = super::causes::condition_causes(
        &participant,
        None,
        crate::encounters::rules::source_conditions::SourceConditions::empty(),
    )
    .active;
    assert!(general.iter().any(
        |cause| cause.source.condition_id() == Some(1) && cause.rule == ConditionRule::OffGuard
    ));
    let targeted = super::causes::condition_causes(
        &participant,
        Some("a"),
        crate::encounters::rules::source_conditions::SourceConditions::empty(),
    )
    .active;
    assert!(
        !targeted
            .iter()
            .any(|cause| cause.source.condition_id() == Some(1))
    );
    assert!(targeted.iter().any(
        |cause| cause.source.condition_id() == Some(2) && cause.rule == ConditionRule::OffGuard
    ));
}

#[test]
fn explicit_effective_level_controls_drained_without_second_variant_adjustment() {
    let mut participant = participant();
    participant.participant_variant = ParticipantVariant::Elite;
    participant.level_override = Some(7);
    participant.conditions = vec![condition(1, ConditionRule::Drained, Some(2))];
    let projected = project_participant(&participant, &source_baseline(), true, &[]);
    assert_eq!(
        projected
            .adjusted_level
            .as_ref()
            .and_then(serde_json::Number::as_i64),
        Some(7)
    );
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::HitPointMaximum)
            .and_then(serde_json::Number::as_i64),
        Some(46)
    );
    assert_eq!(
        effective_hp_maximum(
            &participant,
            crate::encounters::rules::source_conditions::SourceConditions::empty(),
            Some(4)
        ),
        Some(46)
    );
}

#[test]
fn immobilized_preserves_speed_while_encumbered_reduces_it_independently() {
    let mut baseline = source_baseline();
    baseline
        .speeds
        .push(super::super::stat_block::MovementSpeedView {
            movement_type: "land".into(),
            label: "Speed".into(),
            modifiers: vec![],
            suppressed_modifiers: vec![],
            base_value_feet: 25.into(),
            adjusted_value_feet: 25.into(),
            notes: vec![],
        });
    let mut participant = participant();
    participant.conditions = vec![condition(1, ConditionRule::Immobilized, None)];
    let projected = project_participant(&participant, &baseline, true, &[]);
    assert_eq!(projected.speeds[0].adjusted_value_feet.as_i64(), Some(25));
    participant
        .conditions
        .push(condition(2, ConditionRule::Encumbered, None));
    let projected = project_participant(&participant, &baseline, true, &[]);
    assert_eq!(projected.speeds[0].adjusted_value_feet.as_i64(), Some(15));
}

#[test]
fn deafened_initiative_status_penalty_competes_with_frightened() {
    let mut participant = participant();
    participant.conditions = vec![condition(1, ConditionRule::Deafened, None)];
    let general = project_participant(&participant, &source_baseline(), true, &[]);
    assert_eq!(
        general
            .effective_stat(&StatisticTarget::Perception)
            .and_then(serde_json::Number::as_i64),
        Some(11)
    );
    let initiative = super::project_initiative(general, &participant);
    assert_eq!(
        initiative
            .effective_stat(&StatisticTarget::Perception)
            .and_then(serde_json::Number::as_i64),
        Some(9)
    );
    participant
        .conditions
        .push(condition(2, ConditionRule::Frightened, Some(3)));
    let initiative = super::project_initiative(
        project_participant(&participant, &source_baseline(), true, &[]),
        &participant,
    );
    assert_eq!(
        initiative
            .effective_stat(&StatisticTarget::Perception)
            .and_then(serde_json::Number::as_i64),
        Some(8)
    );
}

#[test]
fn encounter_senses_distinguish_absent_vision_from_condition_suppression() {
    let record = atlas_search::test_support::record(
        "actors",
        "Actor",
        json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Sightless Ooze","system":{"perception":{
            "vision":false,"senses":[{"type":"motion-sense","acuity":"precise","range":60}]
        }}}),
    );
    let baseline = super::authored_stat_baseline(&record.record, "fixture", None).unwrap();
    let mut participant = participant();
    for rule in [
        None,
        Some(ConditionRule::Blinded),
        Some(ConditionRule::Petrified),
    ] {
        participant.conditions = rule.map(|r| condition(1, r, None)).into_iter().collect();
        let projected = project_participant(&participant, &baseline, true, &[]);
        let [vision, motion] = projected.senses.as_slice() else {
            panic!("expected ordinary vision and motion sense");
        };
        assert_eq!(vision.sense_type.value, "vision");
        assert_eq!(vision.available, Some(false));
        assert_eq!(vision.reason, None);
        assert_eq!(motion.sense_type.value, "motion-sense");
        assert_eq!(motion.precision.as_deref(), Some("precise"));
        assert_eq!(
            motion
                .range_feet
                .as_ref()
                .and_then(serde_json::Number::as_u64),
            Some(60)
        );
        let petrified = rule == Some(ConditionRule::Petrified);
        assert_eq!(motion.available, Some(!petrified));
        assert_eq!(motion.reason.as_deref(), petrified.then_some("Petrified"));
    }
    participant.conditions = vec![condition(1, ConditionRule::Blinded, None)];
    let sighted = project_participant(&participant, &source_baseline(), true, &[]);
    let vision = &sighted.senses[0];
    assert_eq!(vision.sense_type.label, "Vision");
    assert_eq!(vision.available, Some(false));
    assert_eq!(vision.reason.as_deref(), Some("Blinded"));
}

#[test]
fn unknown_ordinary_vision_leaves_other_encounter_senses_visible() {
    let record = atlas_search::test_support::record(
        "actors",
        "Actor",
        json!({"_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Creature","system":{"perception":{
            "vision":null,"senses":[{"type":"motion-sense","acuity":"precise","range":60}]
        }}}),
    );
    let baseline = super::authored_stat_baseline(&record.record, "fixture", None).unwrap();
    let projected = project_participant(&participant(), &baseline, true, &[]);
    let [motion] = projected.senses.as_slice() else {
        panic!("expected only the authored motion sense");
    };
    assert_eq!(motion.sense_type.value, "motion-sense");
    assert_eq!(motion.available, Some(true));
}

#[test]
fn dazzled_targeting_uses_usable_precision_and_blinded_suppresses_it() {
    use super::sensory_context::dazzled_concealment;
    let mut participant = participant();
    participant.conditions = vec![condition(1, ConditionRule::Dazzled, None)];
    let mut baseline = source_baseline();
    assert_eq!(
        dazzled_concealment(&participant, "target", Some(&baseline), None, Some(false)).applies,
        Some(true)
    );
    assert_eq!(
        dazzled_concealment(&participant, "target", None, None, None).applies,
        None
    );
    baseline.sense_facts.push(super::senses::SenseFacts {
        visual: false,
        auditory: true,
        precision: Some(super::senses::Precision::Precise),
        range_feet: Some(40.0),
        available: Some(true),
    });
    assert_eq!(
        dazzled_concealment(&participant, "target", Some(&baseline), Some(20.0), None).applies,
        None
    );
    assert_eq!(
        dazzled_concealment(
            &participant,
            "target",
            Some(&baseline),
            Some(20.0),
            Some(false)
        )
        .applies,
        Some(false)
    );
    assert_eq!(
        dazzled_concealment(&participant, "target", Some(&baseline), Some(50.0), None).applies,
        Some(true)
    );
    participant
        .conditions
        .push(condition(2, ConditionRule::Blinded, None));
    assert_eq!(
        dazzled_concealment(
            &participant,
            "target",
            Some(&baseline),
            Some(20.0),
            Some(true)
        )
        .applies,
        Some(false)
    );
}

#[test]
fn confused_keeps_action_guidance_without_a_target_selection_workflow() {
    let mut actor = participant();
    assert!(!super::action_context::is_confused(
        &actor,
        crate::encounters::rules::source_conditions::SourceConditions::empty()
    ));
    actor.conditions = vec![condition(1, ConditionRule::Confused, None)];
    assert!(super::action_context::is_confused(
        &actor,
        crate::encounters::rules::source_conditions::SourceConditions::empty()
    ));
    assert!(matches!(
        &super::super::retch::evaluate(
            &actor,
            crate::encounters::rules::source_conditions::SourceConditions::empty()
        )
        .issues[..],
        [super::action_context::ActionIssue::NeedsConfusion {
            source_id: super::causes::ConditionSourceKey::Saved(1)
        }]
    ));
}

#[test]
fn fascination_requires_its_subject() {
    use super::action_context::{
        ActionContext, ActionFact, ActionIssue, ActionKind, KnownActionFact, evaluate_action,
    };
    let mut fascinated = participant();
    fascinated.conditions = vec![condition(3, ConditionRule::Fascinated, None)];
    let facts = [KnownActionFact {
        fact: ActionFact::Concentrate,
        value: true,
    }];
    let evaluate = |participant: &EncounterParticipant| {
        evaluate_action(
            participant,
            crate::encounters::rules::source_conditions::SourceConditions::empty(),
            &ActionContext {
                kind: ActionKind::Cast,
                reaction: Some(false),
                other_participant: None,
                facts: &facts,
            },
        )
    };
    assert!(matches!(
        evaluate(&fascinated).issues.as_slice(),
        [ActionIssue::NeedsContext {
            source_id: super::causes::ConditionSourceKey::Saved(3),
            ..
        }]
    ));
    fascinated.conditions[0].parameters = ConditionParameters::Fascinated {
        subject: Some(ConditionSubject::Other {
            description: "the glowing mirror".into(),
        }),
    };
    assert!(matches!(
        evaluate(&fascinated).issues.as_slice(),
        [ActionIssue::NeedsFact {
            source_id: super::causes::ConditionSourceKey::Saved(3),
            fact: ActionFact::RelatesToFascination
        }]
    ));
}

#[test]
fn fleeing_requires_its_explicit_subject() {
    use super::action_context::{
        ActionContext, ActionFact, ActionIssue, ActionKind, KnownActionFact, evaluate_action,
    };
    let mut actor = participant();
    actor.conditions = vec![condition(1, ConditionRule::Fleeing, None)];
    let facts = [KnownActionFact {
        fact: ActionFact::FurthersEscape,
        value: true,
    }];
    let evaluate = |participant: &EncounterParticipant| {
        evaluate_action(
            participant,
            crate::encounters::rules::source_conditions::SourceConditions::empty(),
            &ActionContext {
                kind: ActionKind::Retch,
                reaction: Some(false),
                other_participant: None,
                facts: &facts,
            },
        )
    };
    assert!(
        evaluate(&actor)
            .issues
            .iter()
            .any(|issue| matches!(issue, ActionIssue::NeedsContext { .. }))
    );
    actor.conditions[0].parameters = ConditionParameters::Fleeing {
        subject: Some(ConditionSubject::Other {
            description: "the spreading fire".into(),
        }),
    };
    assert!(evaluate(&actor).issues.is_empty());
    let sources = super::source_conditions::SourceConditions::empty();
    let missing = super::super::retch::evaluate(&actor, sources);
    let [issue] = missing.issues.as_slice() else {
        panic!("one outstanding escape decision")
    };
    assert!(matches!(
        issue,
        ActionIssue::NeedsFact {
            source_id: super::causes::ConditionSourceKey::Saved(1),
            fact: ActionFact::FurthersEscape
        }
    ));
    let issue = crate::encounters::action_projection::issue_view(issue.clone(), &actor, sources);
    assert!(
        matches!(issue.subject, Some(atlas_app_model::ConditionSubjectView::Other { description }) if description == "the spreading fire")
    );
}

#[test]
fn explicit_table_flanking_cause_is_scoped_to_one_attacker_without_erasing_other_causes() {
    let mut defender = participant();
    let mut flanking = condition(1, ConditionRule::OffGuard, None);
    flanking.scope = ConditionScope::SelectedParticipants {
        participant_keys: vec!["attacker-a".into()],
    };
    flanking.note = Some("Flanking".into());
    defender.conditions = vec![flanking];
    let baseline = source_baseline();
    let projected = super::project_participant(&defender, &baseline, true, &[]);
    let armor = |opponent: &str| {
        projected
            .contextual_armor_class
            .iter()
            .find(|ac| ac.opponent_key == opponent)
            .and_then(|ac| ac.value.value.as_ref())
            .and_then(serde_json::Number::as_i64)
    };
    assert_eq!(armor("attacker-a"), Some(18));
    assert_eq!(armor("attacker-b"), None);
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::ArmorClass)
            .and_then(serde_json::Number::as_i64),
        Some(20)
    );
    defender
        .conditions
        .push(condition(2, ConditionRule::Prone, None));
    defender.conditions.remove(0);
    assert_eq!(
        super::project_participant(&defender, &baseline, true, &[])
            .effective_stat(&StatisticTarget::ArmorClass)
            .and_then(serde_json::Number::as_i64),
        Some(18)
    );
}

#[test]
fn maintained_grant_hints_describe_effects_without_saving_duplicate_conditions() {
    let mut actor = participant();
    actor.conditions = vec![
        condition(1, ConditionRule::Grabbed, None),
        condition(2, ConditionRule::Stupefied, Some(3)),
    ];
    let projected = super::project_participant(&actor, &source_baseline(), true, &[]);
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::ArmorClass)
            .and_then(serde_json::Number::as_i64),
        Some(18)
    );
    assert!(
        projected
            .condition_guidance
            .iter()
            .any(|note| note.source.saved_id() == Some(1)
                && note.reason
                    == "Off-Guard and Immobilized. Manipulate actions require a DC 5 flat check.")
    );
    assert_eq!(
        projected
            .casting_guidance
            .as_ref()
            .map(|hint| hint.reason.as_str()),
        Some("Spellcasting requires a DC 8 flat check.")
    );
    assert!(
        !projected
            .condition_guidance
            .iter()
            .any(|note| note.reason == "AC or movement statistics are unavailable.")
    );
    assert_eq!(actor.conditions.len(), 2);
    assert_eq!(
        super::project_participant(&actor, &source_baseline(), true, &[]),
        projected
    );
}

#[test]
fn manual_hints_resolve_suppression_and_scope_without_removing_sources() {
    let mut actor = participant();
    actor.participant_kind = ParticipantKind::Pc;
    actor.conditions = vec![
        condition(1, ConditionRule::Grabbed, None),
        condition(2, ConditionRule::Restrained, None),
        condition(3, ConditionRule::Stupefied, Some(3)),
    ];
    actor.conditions[2].scope = ConditionScope::SelectedParticipants {
        participant_keys: vec!["other".into()],
    };
    let block = super::participant_runtime_block(&actor);
    let hints = block.condition_guidance;
    assert!(hints.iter().any(|hint| hint.source.saved_id() == Some(2)));
    assert!(!hints.iter().any(|hint| hint.source.saved_id() == Some(1)));
    assert!(block.casting_guidance.is_none());
    assert_eq!(actor.conditions.len(), 3);
    actor.conditions.remove(1);
    let block = super::participant_runtime_block(&actor);
    let hints = block.condition_guidance;
    assert!(
        hints.iter().any(
            |hint| hint.source.saved_id() == Some(1) && hint.reason.contains("DC 5 flat check")
        )
    );
    assert!(block.casting_guidance.is_none());
    actor.conditions[1].scope = ConditionScope::Everyone;
    assert_eq!(
        super::participant_runtime_block(&actor)
            .casting_guidance
            .unwrap()
            .reason,
        "Spellcasting requires a DC 8 flat check."
    );
}

#[test]
fn stupefied_casting_hint_uses_one_effective_dc_for_manual_and_source_backed_actors() {
    let mut actor = participant();
    actor.participant_kind = ParticipantKind::Pc;
    actor.conditions = vec![
        condition(1, ConditionRule::Stupefied, Some(3)),
        condition(2, ConditionRule::Stupefied, Some(5)),
    ];
    let assert_hint = |block: super::super::stat_block::StatBlockView| {
        let hint = block.casting_guidance.unwrap();
        assert_eq!(hint.reason, "Spellcasting requires a DC 10 flat check.");
        assert_eq!(hint.source.saved_id(), Some(2));
    };
    assert_hint(super::participant_runtime_block(&actor));
    assert_hint(super::project_participant(
        &actor,
        &source_baseline(),
        true,
        &[],
    ));
    actor.conditions[1].value = None;
    let hint = super::participant_runtime_block(&actor)
        .casting_guidance
        .unwrap();
    assert!(hint.reason.starts_with("Enter the Stupefied value"));
    assert_eq!(hint.source.saved_id(), Some(2));
}

#[test]
fn unavailable_condition_source_does_not_invent_stupefied() {
    let mut baseline = source_baseline();
    baseline.source_conditions = super::source_conditions::SourceConditions::unavailable();
    let block = super::project_participant(&participant(), &baseline, true, &[]);
    assert!(block.casting_guidance.is_none());
}

#[test]
fn controller_instructions_derive_from_active_sources_and_conflicts_stay_unknown() {
    use super::action_context::control_direction;
    let mut actor = participant();
    let mut controlled = condition(1, ConditionRule::Controlled, None);
    controlled.source_participant_key = Some("controller".into());
    controlled.note = Some("Defend the door".into());
    actor.conditions.push(controlled.clone());
    let direction = |p: &EncounterParticipant| {
        control_direction(
            p,
            &controlled,
            super::source_conditions::SourceConditions::empty(),
        )
    };
    assert_eq!(
        direction(&actor),
        Some(("controller".into(), Some("Defend the door".into())))
    );
    let mut competing = controlled.clone();
    competing.condition_id = 2;
    actor.conditions.push(competing);
    assert_eq!(
        direction(&actor),
        Some(("controller".into(), Some("Defend the door".into())))
    );
    actor.conditions[1].note = Some("Leave the door".into());
    assert!(direction(&actor).is_none());
    actor.conditions[1].source_participant_key = None;
    assert!(direction(&actor).is_none());
    actor.conditions[1].note = controlled.note.clone();
    assert!(direction(&actor).is_none());
    actor.conditions.pop();
    assert_eq!(
        direction(&actor),
        Some(("controller".into(), Some("Defend the door".into())))
    );
}

#[test]
fn retch_exposes_independent_source_restrictions_without_collecting_answers() {
    let mut actor = participant();
    actor.conditions = vec![
        condition(1, ConditionRule::Fleeing, None),
        condition(2, ConditionRule::Fleeing, None),
        condition(3, ConditionRule::Controlled, None),
    ];
    let result = super::super::retch::evaluate(
        &actor,
        crate::encounters::rules::source_conditions::SourceConditions::empty(),
    );
    assert_eq!(
        result
            .issues
            .iter()
            .map(|issue| match issue {
                super::action_context::ActionIssue::NeedsContext { source_id, .. } =>
                    source_id.saved_id(),
                _ => None,
            })
            .collect::<Vec<_>>(),
        [Some(1), Some(2), Some(3)]
    );
}

#[test]
fn missing_statistics_do_not_add_bookkeeping_notices_but_keep_table_reminders() {
    let mut actor = participant();
    actor.conditions = vec![
        condition(1, ConditionRule::Enfeebled, Some(1)),
        condition(2, ConditionRule::Clumsy, Some(1)),
        condition(3, ConditionRule::Frightened, Some(1)),
        condition(4, ConditionRule::Sickened, Some(1)),
        condition(5, ConditionRule::OffGuard, None),
        condition(6, ConditionRule::Encumbered, None),
        condition(7, ConditionRule::Fatigued, None),
    ];
    for block in [
        super::participant_runtime_block(&actor),
        super::project_participant(&actor, &source_baseline(), true, &[]),
    ] {
        assert_eq!(block.condition_guidance.len(), 1);
        assert_eq!(
            block.condition_guidance[0].reason,
            "Can't use exploration activities while traveling."
        );
        assert_eq!(block.condition_guidance[0].source.saved_id(), Some(7));
    }
}

#[test]
fn blinded_ranged_precision_preserves_known_perception_and_context() {
    let input = atlas_search::test_support::record(
        "actors",
        "Actor",
        json!({
            "_id":"aaaaaaaaaaaaaaaa", "type":"npc", "name":"Bat",
            "system": {"perception":{"mod":11, "vision":true, "senses":[
                {"type":"echolocation", "acuity":"precise", "range":40}
            ]}}
        }),
    );
    let baseline = super::authored_stat_baseline(&input.record, "fixture", None).unwrap();
    let mut p = participant();
    p.conditions = vec![condition(1, ConditionRule::Blinded, None)];
    let projected = project_participant(&p, &baseline, true, &[]);
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::Perception)
            .and_then(serde_json::Number::as_i64),
        Some(11)
    );
    let stat = projected
        .values
        .iter()
        .find(|v| v.target == StatisticTarget::Perception)
        .unwrap();
    assert!(stat.notes[0].reason.contains("–4 status penalty"));
    let echo = projected
        .senses
        .iter()
        .find(|s| s.sense_type.value == "echolocation")
        .unwrap();
    assert_eq!(
        echo.perception
            .as_ref()
            .and_then(serde_json::Number::as_f64),
        Some(11.0)
    );
    assert_eq!(echo.range_feet, Some(40.into()));
    assert_eq!(echo.available, Some(true));
    assert_eq!(
        projected
            .senses
            .iter()
            .find(|s| s.sense_type.value == "vision")
            .unwrap()
            .available,
        Some(false)
    );

    // Another status penalty still applies to the known value; don't add an
    // unresolved Blinded penalty or count it twice.
    p.conditions
        .push(condition(2, ConditionRule::Frightened, Some(2)));
    let projected = project_participant(&p, &baseline, true, &[]);
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::Perception)
            .and_then(serde_json::Number::as_i64),
        Some(9)
    );
    // Disabling the alternative sense establishes Blinded's penalty.
    p.conditions
        .push(condition(3, ConditionRule::Deafened, None));
    let projected = project_participant(&p, &baseline, true, &[]);
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::Perception)
            .and_then(serde_json::Number::as_i64),
        Some(7)
    );
}

#[test]
fn behavioral_conditions_keep_row_hints_without_statistics() {
    let mut actor = participant();
    actor.conditions = vec![
        condition(1, ConditionRule::Fascinated, None),
        condition(2, ConditionRule::Fleeing, None),
    ];
    let notes = super::participant_runtime_block(&actor).condition_guidance;
    assert!(notes.iter().any(|note| note.source.saved_id() == Some(1)
        && note.reason == "Concentrate actions must relate to the subject of fascination."));
    assert!(notes.iter().any(|note| note.source.saved_id() == Some(2)
        && note.reason == "Spend your actions escaping the feared subject. Can't Delay or Ready."));
}

#[test]
fn fascination_hint_resolves_current_named_subject_and_other_description() {
    let mut actor = participant();
    actor.conditions = vec![condition(1, ConditionRule::Fascinated, None)];
    let mut subject = participant();
    subject.participant_key = "subject".into();
    subject.display_name = "Goblin Warrior".into();
    let render = |actor: &EncounterParticipant, roster: &[EncounterParticipant]| {
        let mut block = super::participant_runtime_block(actor);
        super::resolve_condition_subject_hints(&mut block, actor, roster);
        block
            .condition_guidance
            .into_iter()
            .find(|note| note.source.saved_id() == Some(1))
            .unwrap()
            .reason
    };
    assert_eq!(
        render(&actor, &[]),
        "Concentrate actions must relate to the subject of fascination."
    );
    actor.conditions[0].parameters = ConditionParameters::Fascinated {
        subject: Some(ConditionSubject::Participant {
            participant_key: subject.participant_key.clone(),
        }),
    };
    assert_eq!(
        render(&actor, &[subject.clone()]),
        "Concentrate actions must relate to Goblin Warrior."
    );
    subject.display_name = "Goblin Captain".into();
    assert_eq!(
        render(&actor, &[subject]),
        "Concentrate actions must relate to Goblin Captain."
    );
    assert_eq!(
        render(&actor, &[]),
        "Concentrate actions must relate to the subject of fascination."
    );
    actor.conditions[0].parameters = ConditionParameters::Fascinated {
        subject: Some(ConditionSubject::Other {
            description: "the glowing mirror".into(),
        }),
    };
    assert_eq!(
        render(&actor, &[]),
        "Concentrate actions must relate to the glowing mirror."
    );
}

pub(super) fn uncertain_source(
    rule: ConditionRule,
    value: Option<i64>,
) -> source_conditions::SourceConditions {
    let record = atlas_search::test_support::record(
        "actors",
        "Actor",
        json!({
            "_id":"uncertainActor01", "type":"npc", "system":{"attributes":{"immunities":[]},"traits":{"value":[]}},
            "items":[{"_id":"uncertainItem001","type":"action","name":"Uncertain source", "system":{
                "actionType":{"value":"passive"},"rules":[{"key":"GrantItem","inMemoryOnly":true,"uuid":"fixture:condition","predicate":["unresolved-context"]}]
            }}]
        }),
    );
    let mut sources =
        source_conditions::source_conditions(&record.record, |_| Ok(Some(rule))).unwrap();
    sources.entries[0].value = value;
    sources.source_fingerprint = Some("fixture".into());
    sources
}

#[test]
fn inline_dc_is_uncertain_only_when_a_possible_penalty_can_change_it() {
    let mut participant = participant();
    participant.conditions = vec![condition(10, ConditionRule::Frightened, Some(2))];

    for (sickened, expected) in [(Some(1), Some(-2)), (Some(3), None), (None, None)] {
        let sources = uncertain_source(ConditionRule::Sickened, sickened);
        let modifiers = super::inline_dc::inline_dc_modifiers(&participant, &sources, true);
        assert_eq!(modifiers.value, expected, "possible Sickened {sickened:?}");
    }
}

#[test]
fn uncertain_source_penalty_marks_only_affected_values_and_retains_known_calculation() {
    let mut baseline = source_baseline();
    baseline.source_conditions = uncertain_source(ConditionRule::Clumsy, Some(1));
    let mut p = participant();
    p.participant_variant = ParticipantVariant::Elite;
    let projected = project_participant(&p, &baseline, true, &[]);
    assert!(
        projected
            .effective_stat(&StatisticTarget::ArmorClass)
            .is_none()
    );
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::Perception)
            .and_then(serde_json::Number::as_i64),
        Some(13)
    );
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::HitPointMaximum)
            .and_then(serde_json::Number::as_i64),
        Some(60)
    );
    let presentation = crate::presentation::actor::compose_participant(
        crate::presentation::actor::manual_presentation(&p, &projected),
        &projected,
        false,
    );
    let atlas_app_model::RecordBodyView::Creature(actor) = presentation.body else {
        panic!("creature");
    };
    assert_eq!(
        actor.armor_class.state,
        atlas_domain::QueryFieldState::Missing
    );
    assert_eq!(actor.armor_class.value, None);
    let explanation = actor.armor_class.adjustment.unwrap();
    assert_eq!(explanation.authored.as_i64(), Some(20));
    assert_eq!(explanation.applied[0].value, 2);
    assert!(
        explanation
            .notes
            .iter()
            .any(|note| note.reason.contains("activation"))
    );
    let strike = projected
        .activities
        .iter()
        .find(|activity| activity.label == "Finesse claw")
        .unwrap();
    assert!(!strike.attack_unavailable.is_empty());
    let spell = projected
        .activities
        .iter()
        .find(|activity| activity.label == "Bolt")
        .unwrap();
    assert!(spell.attack_unavailable.is_empty() && spell.dc_unavailable.is_empty());
}

#[test]
fn spell_attack_and_dc_unavailability_are_independent() {
    use atlas_domain::{AdjustmentModifierType, AdjustmentTarget};
    let mut baseline = source_baseline();
    for (rule, attack, dc, target, observed) in [
        (
            ConditionRule::Prone,
            false,
            true,
            AdjustmentTarget::SpellDcs,
            22,
        ),
        (
            ConditionRule::Stupefied,
            true,
            false,
            AdjustmentTarget::SpellAttacks,
            9,
        ),
    ] {
        let mut p = participant();
        if rule == ConditionRule::Stupefied {
            p.adjustments.push(atlas_local_state::EncounterAdjustment {
                adjustment_key: "fixture".into(),
                target: AdjustmentTarget::SpellAttacks,
                name: "Known status penalty".into(),
                amount: -3,
                modifier_type: AdjustmentModifierType::Status,
                timing: None,
            });
        }
        baseline.source_conditions = uncertain_source(rule, Some(2));
        let projected = project_participant(&p, &baseline, true, &[]);
        let spell = projected
            .activities
            .iter()
            .find(|activity| activity.label == "Bolt")
            .unwrap();
        assert_eq!(spell.attack_unavailable.is_empty(), attack);
        assert_eq!(spell.dc_unavailable.is_empty(), dc);
        let preview = super::gm_adjustments::observe(&projected, &baseline, &target, "fixture");
        assert_eq!(
            preview[0]
                .value
                .as_ref()
                .and_then(serde_json::Number::as_i64),
            Some(observed)
        );
    }
}

#[test]
fn spell_eligibility_uncertainty_only_hides_values_the_penalty_could_change() {
    let mut baseline = source_baseline();
    for activity in &mut baseline.activities {
        activity.attack_ability = AbilityDomain::Unknown;
        if let Some(dc) = &mut activity.difficulty_class {
            dc.ability = None;
        }
    }
    let mut p = participant();
    p.conditions
        .push(condition(1, ConditionRule::Clumsy, Some(1)));
    for certain in [false, true] {
        if certain {
            p.conditions
                .push(condition(2, ConditionRule::Frightened, Some(2)));
        }
        let projected = project_participant(&p, &baseline, true, &[]);
        let spell = projected
            .activities
            .iter()
            .find(|activity| activity.label == "Bolt")
            .unwrap();
        assert_eq!(spell.attack_unavailable.is_empty(), certain);
        assert_eq!(spell.dc_unavailable.is_empty(), certain);
    }
}

#[test]
fn known_stronger_penalty_keeps_values_known_despite_uncertain_source_activation() {
    use super::super::stat_block::{Ability, StatValueView, StatisticSave};
    let mut baseline = source_baseline();
    baseline.source_conditions = uncertain_source(ConditionRule::Clumsy, Some(1));
    baseline.values.push(StatValueView {
        target: StatisticTarget::Save(StatisticSave::Reflex),
        label: "Reflex".into(),
        ability: Some(Ability::Dexterity),
        base_value: 12.into(),
        adjusted_value: 12.into(),
        modifiers: vec![],
        suppressed_modifiers: vec![],
        notes: vec![],
    });
    let mut p = participant();
    p.conditions = vec![condition(10, ConditionRule::Frightened, Some(2))];
    let projected = project_participant(&p, &baseline, true, &[]);
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::ArmorClass)
            .and_then(serde_json::Number::as_i64),
        Some(18)
    );
    for (label, modifier) in [("Finesse claw", 12), ("Bolt", 10)] {
        let activity = projected
            .activities
            .iter()
            .find(|activity| activity.label == label)
            .unwrap();
        assert!(activity.attack_unavailable.is_empty() && activity.dc_unavailable.is_empty());
        assert_eq!(activity.rolls[0].adjusted_value.as_i64(), Some(modifier));
    }
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::Save(StatisticSave::Reflex))
            .and_then(serde_json::Number::as_i64),
        Some(10)
    );
    assert!(projected.unresolved_stats.is_empty());
}

#[test]
fn uncertain_source_includes_maintained_grants_even_when_its_status_penalty_is_dominated() {
    let mut baseline = source_baseline();
    baseline.source_conditions = uncertain_source(ConditionRule::Unconscious, None);
    let mut p = participant();
    p.conditions = vec![condition(10, ConditionRule::Frightened, Some(5))];
    let projected = project_participant(&p, &baseline, true, &[]);
    assert!(
        projected
            .effective_stat(&StatisticTarget::ArmorClass)
            .is_none(),
        "uncertain Off-Guard still changes AC despite the dominated Unconscious status penalty"
    );
}

#[test]
fn uncertain_drained_keeps_known_hp_adjustments_without_exposing_a_healing_cap() {
    let mut baseline = source_baseline();
    baseline.source_conditions = uncertain_source(ConditionRule::Drained, Some(2));
    let mut p = participant();
    p.conditions = vec![condition(10, ConditionRule::Drained, Some(1))];
    let projected = project_participant(&p, &baseline, true, &[]);
    assert_eq!(
        effective_hp_maximum(&p, &baseline.source_conditions, Some(4)),
        None
    );
    assert!(
        projected
            .effective_stat(&StatisticTarget::HitPointMaximum)
            .is_none()
    );
    let stat = projected
        .values
        .iter()
        .find(|stat| stat.target == StatisticTarget::HitPointMaximum)
        .unwrap();
    let fact = crate::presentation::actor::number_with_uncertainty(stat, true);
    let explanation = fact.adjustment.unwrap();
    assert_eq!(explanation.authored.as_i64(), Some(60));
    assert_eq!(explanation.applied[0].value, -4);
    assert_eq!(fact.value, None);
    baseline.source_conditions.entries[0].value = Some(1);
    assert_eq!(
        effective_hp_maximum(&p, &baseline.source_conditions, Some(4)),
        Some(56)
    );
}

#[test]
fn known_stat_replacement_survives_uncertain_source_penalties() {
    let mut baseline = source_baseline();
    baseline.source_conditions = uncertain_source(ConditionRule::Clumsy, Some(1));
    let mut p = participant();
    p.conditions = vec![condition(10, ConditionRule::Petrified, None)];
    let projected = project_participant(&p, &baseline, true, &[]);
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::ArmorClass)
            .and_then(serde_json::Number::as_i64),
        Some(9)
    );
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::Hardness)
            .and_then(serde_json::Number::as_i64),
        Some(8)
    );
}

#[test]
fn uncertain_blinded_preserves_conditional_perception_with_an_alternative_precise_sense() {
    let mut baseline = source_baseline();
    baseline.source_conditions = uncertain_source(ConditionRule::Blinded, None);
    baseline.sense_facts.push(super::senses::SenseFacts {
        visual: false,
        auditory: false,
        precision: Some(super::senses::Precision::Precise),
        range_feet: Some(30.0),
        available: Some(true),
    });
    let projected = project_participant(&participant(), &baseline, true, &[]);
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::Perception)
            .and_then(serde_json::Number::as_i64),
        Some(11)
    );
    let perception = projected
        .values
        .iter()
        .find(|stat| stat.target == StatisticTarget::Perception)
        .unwrap();
    assert!(
        perception
            .notes
            .iter()
            .any(|note| note.reason.contains("only precise sense"))
    );
}

#[test]
fn attribute_penalties_preserve_authored_attributes() {
    use super::super::stat_block::Ability;
    let baseline = source_baseline();
    let mut p = participant();
    p.conditions = vec![
        condition(1, ConditionRule::Enfeebled, Some(2)),
        condition(2, ConditionRule::Clumsy, Some(2)),
        condition(3, ConditionRule::Drained, Some(1)),
        condition(4, ConditionRule::Stupefied, Some(3)),
    ];
    let projected = project_participant(&p, &baseline, true, &[]);
    for (ability, expected) in [
        (Ability::Strength, 3),
        (Ability::Dexterity, 2),
        (Ability::Constitution, 2),
        (Ability::Intelligence, 4),
        (Ability::Wisdom, 3),
        (Ability::Charisma, 1),
    ] {
        assert_eq!(
            projected
                .effective_stat(&StatisticTarget::Ability(ability))
                .and_then(serde_json::Number::as_i64),
            Some(expected)
        );
    }
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::ArmorClass)
            .and_then(serde_json::Number::as_i64),
        Some(18)
    );
}

#[test]
fn unknown_strike_attribute_does_not_silently_ignore_a_penalty() {
    let mut baseline = source_baseline();
    let strike = baseline
        .activities
        .iter_mut()
        .find(|a| a.label == "Finesse claw")
        .unwrap();
    strike.attack_ability = AbilityDomain::Unknown;
    let mut p = participant();
    p.conditions = vec![condition(1, ConditionRule::Enfeebled, Some(2))];
    let projected = project_participant(&p, &baseline, true, &[]);
    let strike = projected
        .activities
        .iter()
        .find(|a| a.label == "Finesse claw")
        .unwrap();
    assert!(!strike.attack_unavailable.is_empty());
    assert!(strike.dc_unavailable.is_empty());
}

#[test]
fn invisible_preserves_explicit_observer_detection() {
    use super::relationships::targeting_requirements;
    let mut p = participant();
    for (rule, guessed) in [
        (ConditionRule::Hidden, false),
        (ConditionRule::Undetected, true),
        (ConditionRule::Unnoticed, true),
    ] {
        let mut scoped = condition(1, rule, None);
        scoped.scope = ConditionScope::SelectedParticipants {
            participant_keys: vec!["observer".into()],
        };
        p.conditions = vec![scoped, condition(2, ConditionRule::Invisible, None)];
        let requirements = targeting_requirements(
            &p,
            "observer",
            super::source_conditions::SourceConditions::empty(),
        );
        assert_eq!(requirements.flat_check_dc, Some(11));
        assert_eq!(requirements.requires_guessed_location, guessed);
        assert_eq!(
            targeting_requirements(
                &p,
                "other",
                super::source_conditions::SourceConditions::empty()
            )
            .flat_check_dc,
            None
        );
    }
    p.conditions = vec![condition(2, ConditionRule::Invisible, None)];
    assert_eq!(
        targeting_requirements(
            &p,
            "observer",
            super::source_conditions::SourceConditions::empty()
        )
        .flat_check_dc,
        None
    );
}

#[test]
fn fleeing_hint_uses_feared_subject_instead_of_causal_source() {
    let mut p = participant();
    let mut fleeing = condition(1, ConditionRule::Fleeing, None);
    fleeing.source_participant_key = Some("caster".into());
    fleeing.parameters = ConditionParameters::Fleeing {
        subject: Some(ConditionSubject::Other {
            description: "the burning doorway".into(),
        }),
    };
    p.conditions.push(fleeing);
    let mut block = participant_runtime_block(&p);
    resolve_condition_subject_hints(&mut block, &p, &[]);
    assert_eq!(
        block
            .condition_guidance
            .iter()
            .find(|n| n.source.saved_id() == Some(1))
            .unwrap()
            .reason,
        "Spend your actions escaping the burning doorway. Can't Delay or Ready."
    );
}

#[test]
fn child_immunity_keeps_the_parent_and_independent_saved_causes() {
    use super::{ConditionImmunity, ImmunityCoverage};
    for (parent, child) in [
        (ConditionRule::Confused, ConditionRule::OffGuard),
        (ConditionRule::Dying, ConditionRule::Unconscious),
        (ConditionRule::Encumbered, ConditionRule::Clumsy),
        (ConditionRule::Grabbed, ConditionRule::OffGuard),
        (ConditionRule::Grabbed, ConditionRule::Immobilized),
        (ConditionRule::Paralyzed, ConditionRule::OffGuard),
        (ConditionRule::Prone, ConditionRule::OffGuard),
        (ConditionRule::Restrained, ConditionRule::OffGuard),
        (ConditionRule::Restrained, ConditionRule::Immobilized),
        (ConditionRule::Unconscious, ConditionRule::Blinded),
        (ConditionRule::Unconscious, ConditionRule::OffGuard),
    ] {
        let mut p = participant();
        p.conditions = vec![condition(1, parent, None)];
        let unopposed = super::causes::condition_causes(
            &p,
            None,
            super::source_conditions::SourceConditions::empty(),
        );
        assert!(
            unopposed.known_presence(child).unwrap(),
            "{parent:?} must grant {child:?}"
        );
        let sources = super::source_conditions::SourceConditions {
            immunities: vec![ConditionImmunity {
                slug: child.definition().slug.into(),
                coverage: ImmunityCoverage::Unconditional,
            }]
            .into(),
            ..Default::default()
        };
        let resolved = super::causes::condition_causes(&p, None, &sources);
        assert!(
            resolved.known_presence(parent).unwrap(),
            "{child:?} immunity removed {parent:?}"
        );
        assert!(
            !resolved.known_presence(child).unwrap(),
            "{parent:?} granted immune {child:?}"
        );
        let mut independent = condition(2, child, child.definition().default_value);
        independent.immunity_override = true;
        p.conditions.push(independent);
        assert!(
            super::causes::condition_causes(&p, None, &sources)
                .known_presence(child)
                .unwrap()
        );
    }
}

#[test]
fn uncertain_child_immunity_preserves_a_dominating_known_penalty() {
    let mut p = participant();
    p.conditions = vec![
        condition(1, ConditionRule::Encumbered, None),
        condition(2, ConditionRule::Frightened, Some(2)),
    ];
    let mut baseline = source_baseline();
    baseline.source_conditions.immunities.authored_complete = false;
    let resolved = super::causes::condition_causes(&p, None, &baseline.source_conditions);
    assert!(resolved.known_presence(ConditionRule::Clumsy).is_err());
    let projected = project_participant(&p, &baseline, true, &[]);
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::ArmorClass)
            .and_then(serde_json::Number::as_i64),
        Some(18)
    );
}

#[test]
fn relationship_off_guard_uses_the_observers_immunity() {
    use super::{ConditionImmunity, ImmunityCoverage};
    let observer = participant();
    let mut attacker = participant();
    attacker.participant_key = "attacker".into();
    attacker.conditions = vec![condition(1, ConditionRule::Hidden, None)];
    let roster = vec![observer.clone(), attacker];
    let source_sets = Default::default();
    let additional = super::relationships::observer_defense_causes(
        &observer.participant_key,
        &roster,
        &source_sets,
    );
    let mut baseline = source_baseline();
    let check_contextual_ac = |block: &super::super::stat_block::StatBlockView, expected| {
        let [ac] = block.contextual_armor_class.as_slice() else {
            panic!("expected only the hidden attacker")
        };
        assert_eq!(ac.opponent_key, "attacker");
        assert_eq!(
            ac.value.value.as_ref().and_then(serde_json::Number::as_i64),
            Some(expected)
        );
    };
    check_contextual_ac(
        &project_participant(&observer, &baseline, true, &additional),
        18,
    );
    baseline.source_conditions.immunities = vec![ConditionImmunity {
        slug: "off-guard".into(),
        coverage: ImmunityCoverage::Unconditional,
    }]
    .into();
    let projected = project_participant(&observer, &baseline, true, &additional);
    assert_eq!(
        projected
            .effective_stat(&StatisticTarget::ArmorClass)
            .and_then(serde_json::Number::as_i64),
        Some(20)
    );
    check_contextual_ac(&projected, 20);
}

#[test]
fn cyclic_activation_retains_unrelated_known_grants_and_reports_uncertainty() {
    let p = participant();
    let record = atlas_search::test_support::record("actors", "Actor", json!({
        "_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Cyclic grants",
        "system":{"traits":{"value":[]},"attributes":{"immunities":[]}},
        "items":[{"_id":"bbbbbbbbbbbbbbbb","type":"action","name":"Quickened","system":{"actionType":{"value":"passive"},"rules":[{"key":"GrantItem","inMemoryOnly":true,"uuid":"Compendium.pf2e.conditionitems.Item.Quickened"}]}},
        {"_id":"cccccccccccccccc","type":"action","name":"Slowed","system":{"actionType":{"value":"passive"},"rules":[{"key":"GrantItem","inMemoryOnly":true,"uuid":"Compendium.pf2e.conditionitems.Item.Slowed","predicate":[{"not":"self:condition:slowed"}]}]}}]
    })).record;
    let sources = super::source_conditions::source_conditions(&record, |uuid| {
        Ok(if uuid.ends_with("Quickened") {
            Some(ConditionRule::Quickened)
        } else {
            Some(ConditionRule::Slowed)
        })
    })
    .unwrap();
    let resolved = super::causes::condition_causes(&p, None, &sources);
    assert!(resolved.known_presence(ConditionRule::Quickened).unwrap());
    assert!(resolved.known_presence(ConditionRule::Slowed).is_err());
}

#[test]
fn possible_suppression_cannot_establish_a_condition_gated_extra_action() {
    let mut p = participant();
    p.conditions
        .push(condition(1, ConditionRule::Dazzled, None));
    let record = atlas_search::test_support::record("actors", "Actor", json!({
        "_id":"aaaaaaaaaaaaaaaa","type":"npc","name":"Conditional senses",
        "system":{"traits":{"value":[]},"attributes":{"immunities":[]}},
        "items":[{"_id":"bbbbbbbbbbbbbbbb","type":"action","system":{
            "actionType":{"value":"passive"},"rules":[
                {"key":"GrantItem","inMemoryOnly":true,"uuid":"fixture:blinded","predicate":["unknown-context"]},
                {"key":"GrantItem","inMemoryOnly":true,"uuid":"fixture:quickened","predicate":["self:condition:dazzled"]}
            ]}}
        ]
    })).record;
    let sources = super::source_conditions::source_conditions(&record, |uuid| {
        Ok(Some(if uuid.ends_with("blinded") {
            ConditionRule::Blinded
        } else {
            ConditionRule::Quickened
        }))
    })
    .unwrap();
    let resolved = super::causes::condition_causes(&p, None, &sources);
    assert!(resolved.known_presence(ConditionRule::Dazzled).is_err());
    assert!(resolved.known_presence(ConditionRule::Quickened).is_err());
    assert!(
        super::capabilities::RegainPlan::evaluate(&p, &sources)
            .allocation()
            .is_none()
    );
}

#[test]
fn possible_restrained_demotes_grabbed_but_keeps_independent_known_off_guard() {
    let mut p = participant();
    p.conditions = vec![
        condition(1, ConditionRule::Grabbed, None),
        condition(2, ConditionRule::OffGuard, None),
    ];
    let sources = uncertain_source(ConditionRule::Restrained, None);
    let resolved = super::causes::condition_causes(&p, None, &sources);
    assert!(resolved.known_presence(ConditionRule::Grabbed).is_err());
    assert!(resolved.known_presence(ConditionRule::OffGuard).unwrap());
    assert!(resolved.known_presence(ConditionRule::Immobilized).is_err());
    p.conditions
        .push(condition(3, ConditionRule::Restrained, None));
    let known = super::causes::condition_causes(&p, None, &sources);
    assert!(!known.known_presence(ConditionRule::Grabbed).unwrap());
    assert!(known.known_presence(ConditionRule::Immobilized).unwrap());
}

#[test]
fn gm_adjustments_share_spell_and_strike_projection_and_compete_with_conditions() {
    use atlas_domain::{AdjustmentModifierType as Kind, AdjustmentTarget as Target};
    let baseline = source_baseline();
    let mut actor = participant();
    actor
        .conditions
        .push(condition(1, ConditionRule::Sickened, Some(2)));
    for (key, target, amount, modifier_type) in [
        ("gm-spell-attacks", Target::SpellAttacks, -1, Kind::Status),
        ("gm-spell-dcs", Target::SpellDcs, 3, Kind::Stacks),
        ("gm-strikes", Target::StrikeAttacks, 1, Kind::Circumstance),
    ] {
        actor
            .adjustments
            .push(atlas_local_state::EncounterAdjustment {
                adjustment_key: key.into(),
                target,
                name: key.into(),
                amount,
                modifier_type,
                timing: None,
            });
    }
    let projected = project_participant(&actor, &baseline, true, &[]);
    let spell = projected
        .activities
        .iter()
        .find(|entry| entry.label == "Bolt")
        .unwrap();
    assert_eq!(spell.rolls[0].adjusted_value.as_i64(), Some(10));
    assert_eq!(
        spell.rolls[0].suppressed_modifiers[0].source,
        "gm-spell-attacks"
    );
    assert_eq!(
        spell
            .difficulty_class
            .as_ref()
            .unwrap()
            .adjusted_value
            .as_i64(),
        Some(23)
    );

    let strike = projected
        .activities
        .iter()
        .find(|entry| entry.label == "Finesse claw")
        .unwrap();
    assert_eq!(strike.rolls[0].adjusted_value.as_i64(), Some(13));
    let preview =
        super::gm_adjustments::observe(&projected, &baseline, &Target::SpellDcs, "gm-spell-dcs");
    assert_eq!(
        preview.len(),
        1,
        "an entry and its spells share one preview row"
    );
    assert_eq!(preview[0].label, "Arcane");
    assert_eq!(
        preview[0]
            .value
            .as_ref()
            .and_then(serde_json::Number::as_i64),
        Some(23)
    );
}
