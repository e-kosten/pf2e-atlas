-- Keep the previous projection until setup publishes the matching reference.
ALTER TABLE progression_outcomes RENAME TO previous_progression_outcomes;
DROP INDEX progression_outcomes_target;
DROP INDEX progression_outcomes_proficiency;
CREATE TABLE progression_outcomes (
    owner_record_id INTEGER NOT NULL REFERENCES records(record_id) ON DELETE CASCADE,
    ordinal INTEGER NOT NULL CHECK(ordinal >= 0),
    field_path TEXT NOT NULL,
    producer INTEGER CHECK(producer >= 0),
    option_index INTEGER CHECK(option_index >= 0),
    target_subject TEXT NOT NULL,
    operation TEXT NOT NULL,
    subject TEXT NOT NULL,
    rank INTEGER,
    selection TEXT NOT NULL CHECK(selection IN ('fixed','automatic','named','open')),
    duration TEXT NOT NULL CHECK(duration IN ('permanent','temporary','unknown')),
    level INTEGER CHECK(level >= 0),
    timing TEXT NOT NULL CHECK(timing IN ('acquisition','level','daily_preparations','event','unknown')),
    earliest_level INTEGER CHECK(earliest_level BETWEEN 0 AND 255),
    grant_part INTEGER NOT NULL CHECK(grant_part>0),
    step_index INTEGER NOT NULL CHECK(step_index>=0),
    effect_index INTEGER NOT NULL CHECK(effect_index>=0),
    member_index INTEGER NOT NULL CHECK(member_index>=-1),
    spell_benefit TEXT CHECK(spell_benefit IN (
        'list','learn_permission','learned','book','repertoire',
        'familiar','dirge','signature','preparation','capacity',
        'focus','focus_pool','innate','casting','substitution',
        'swap','heighten','recall','exchange','restriction',
        'withdrawal')),
    CHECK(operation NOT IN ('spell_rule','spell_receipt') OR spell_benefit IS NOT NULL),
    CHECK(spell_benefit IS NULL OR operation IN (
        'spell_rule','spell_receipt','deferred_grant','grant','spellbook_cantrips','prepare_cantrips',
        'repertoire_cantrips','spellbook_additions','repertoire_additions','spell_slot',
        'slot_capacity','innate_cantrip','signature_spell')),
    UNIQUE(owner_record_id,grant_part,step_index,effect_index,member_index),
    CHECK((operation='proficiency_floor' AND rank IS NOT NULL AND rank BETWEEN 1 AND 4)
       OR (operation='proficiency_increase' AND rank IS NOT NULL AND rank BETWEEN 1 AND 4)
       OR (rank IS NULL AND operation IN (
           'grant','choose','inherit_category','speed_floor','base_capacity',
           'additional_capacity','suppress','replace','spellbook_cantrips',
           'prepare_cantrips','repertoire_cantrips','spellbook_additions','repertoire_additions',
           'spell_slot','slot_capacity','innate_cantrip','signature_spell',
           'deferred_grant','spell_rule','spell_receipt'))),

    PRIMARY KEY(owner_record_id,ordinal)
) STRICT, WITHOUT ROWID;
CREATE INDEX progression_outcomes_target ON progression_outcomes(target_subject,owner_record_id,selection,rank,grant_part,step_index,effect_index,member_index);
CREATE INDEX progression_outcomes_proficiency ON progression_outcomes(subject,rank,owner_record_id);
CREATE INDEX progression_spell_benefits ON progression_outcomes(spell_benefit,subject,owner_record_id)
    WHERE spell_benefit IS NOT NULL;
INSERT INTO progression_outcomes SELECT *,NULL FROM previous_progression_outcomes;
DROP TABLE previous_progression_outcomes;
