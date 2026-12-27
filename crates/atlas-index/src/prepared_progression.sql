-- A header and complete, separately addressable grants share an owner.
-- Keep compatible witnesses while the old generation remains stale.
CREATE TABLE prepared_parts (
    record_id INTEGER NOT NULL REFERENCES records(record_id) ON DELETE CASCADE,
    part INTEGER NOT NULL CHECK(part>=0),
    requirements_json TEXT CHECK(requirements_json IS NULL OR (json_type(requirements_json)='array' AND json_array_length(requirements_json)>0)),
    ancestry_access_json TEXT CHECK(ancestry_access_json IS NULL OR (json_type(ancestry_access_json)='array' AND json_array_length(ancestry_access_json)>0)),
    choices_json TEXT CHECK(choices_json IS NULL OR (json_type(choices_json)='array' AND json_array_length(choices_json)>0)),
    diagnostics_json TEXT CHECK(diagnostics_json IS NULL OR (json_type(diagnostics_json)='array' AND json_array_length(diagnostics_json)>0)),
    restrictions_json TEXT CHECK(restrictions_json IS NULL OR (json_type(restrictions_json)='array' AND json_array_length(restrictions_json)>0)),
    unresolved_json TEXT CHECK(unresolved_json IS NULL OR (json_type(unresolved_json)='array' AND json_array_length(unresolved_json)>0)),
    companions_json TEXT CHECK(companions_json IS NULL OR (json_type(companions_json)='array' AND json_array_length(companions_json)>0)),
    selectors_json TEXT CHECK(selectors_json IS NULL OR (json_type(selectors_json)='object' AND selectors_json<>'{}')),
    membership_json TEXT CHECK(membership_json IS NULL OR (json_type(membership_json)='object' AND membership_json<>'{}')),
    advancement_json TEXT CHECK(advancement_json IS NULL OR (json_type(advancement_json)='object' AND advancement_json<>'{}')),
    creation_json TEXT CHECK(creation_json IS NULL OR (json_type(creation_json)='object' AND creation_json<>'{}')),

    grant_json TEXT,
    has_proficiency INTEGER,
    UNIQUE(record_id, part),
    CHECK(
        (part=0 AND grant_json IS NULL AND has_proficiency IS NULL)
        OR (part>0 AND has_proficiency IS NOT NULL AND has_proficiency IN (0,1)
            AND grant_json IS NOT NULL AND json_type(grant_json)='object'
            AND json_array_length(grant_json,'$.steps') IS NOT NULL
            AND json_array_length(grant_json,'$.steps')>0
            AND requirements_json IS NULL AND ancestry_access_json IS NULL
            AND choices_json IS NULL AND diagnostics_json IS NULL AND restrictions_json IS NULL
            AND unresolved_json IS NULL AND companions_json IS NULL AND selectors_json IS NULL
            AND membership_json IS NULL AND advancement_json IS NULL AND creation_json IS NULL)
    )
) STRICT;
INSERT INTO prepared_parts(record_id,part,requirements_json,ancestry_access_json)
    SELECT record_id,0,
        CASE WHEN json_array_length(requirements_json)>0 THEN requirements_json END,
        CASE WHEN json_array_length(ancestry_access_json)>0 THEN ancestry_access_json END
    FROM record_progression
    WHERE json_array_length(requirements_json)>0 OR json_array_length(ancestry_access_json)>0;
DROP TABLE record_progression;
ALTER TABLE prepared_parts RENAME TO record_progression;

CREATE TABLE retained_progression_edges (
    edge_id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL CHECK(kind IN ('prerequisite','feat_access','award')),
    owner_record_id INTEGER NOT NULL REFERENCES records(record_id) ON DELETE CASCADE,
    source_record_id INTEGER REFERENCES records(record_id) ON DELETE CASCADE,
    source_subject TEXT,
    target_record_id INTEGER NOT NULL REFERENCES records(record_id) ON DELETE CASCADE,
    referenced_record_id INTEGER REFERENCES records(record_id) ON DELETE CASCADE,
    field_path TEXT NOT NULL,
    occurrence_path TEXT,
    ordinal INTEGER NOT NULL CHECK(ordinal >= 0),
    mechanism_json TEXT CHECK(mechanism_json IS NULL OR json_type(mechanism_json)='object'),
    search_family TEXT CHECK(search_family IN ('skill','attribute','casting','companion')),
    search_members_json TEXT,
    is_class_option INTEGER NOT NULL DEFAULT 0 CHECK(is_class_option=0 OR
        (is_class_option=1 AND kind='prerequisite' AND referenced_record_id IS NOT NULL)),
    role TEXT CHECK(role IN ('grants','conditional_grants','offers')),
    lane TEXT CHECK(lane IN ('scheduled','fixed','declared','outcome')),
    grant_part INTEGER,
    step_index INTEGER,
    effect_index INTEGER,
    member_index INTEGER,
    CHECK((search_family IS NULL AND search_members_json IS NULL)
        OR (kind='prerequisite' AND search_family IS NOT NULL AND search_members_json IS NOT NULL
            AND json_type(search_members_json)='array' AND json_array_length(search_members_json)>0)),
    CHECK((kind='award' AND lane IS NOT NULL AND grant_part IS NOT NULL AND grant_part>0
        AND step_index IS NOT NULL AND step_index>=0 AND effect_index IS NOT NULL AND effect_index>=0
        AND member_index IS NOT NULL AND member_index>=-1)
        OR (kind<>'award' AND lane IS NULL AND role IS NULL AND grant_part IS NULL
            AND step_index IS NULL AND effect_index IS NULL AND member_index IS NULL)),
    CHECK((source_record_id IS NULL) <> (source_subject IS NULL)),
    CHECK(
        (kind='prerequisite' AND target_record_id IS owner_record_id AND occurrence_path IS NOT NULL
         AND mechanism_json IS NULL AND (referenced_record_id IS NULL OR source_subject IS NOT NULL))
        OR
        (kind='feat_access' AND source_record_id IS owner_record_id
         AND referenced_record_id IS NULL AND occurrence_path IS NULL AND mechanism_json IS NOT NULL)
        OR (kind='award' AND source_record_id IS owner_record_id AND referenced_record_id IS NULL
            AND mechanism_json IS NULL)
    ),
    UNIQUE(kind, owner_record_id, ordinal)
) STRICT;

INSERT INTO retained_progression_edges(edge_id,kind,owner_record_id,source_record_id,source_subject,
    target_record_id,referenced_record_id,field_path,occurrence_path,ordinal,mechanism_json)
    SELECT edge_id,kind,owner_record_id,source_record_id,source_subject,target_record_id,
           referenced_record_id,field_path,occurrence_path,ordinal,mechanism_json
    FROM progression_edges WHERE kind IN ('prerequisite','feat_access');
DROP TABLE progression_edges;
ALTER TABLE retained_progression_edges RENAME TO progression_edges;
CREATE INDEX progression_edges_from_record ON progression_edges(source_record_id,kind,target_record_id);
CREATE INDEX progression_edges_to_record ON progression_edges(target_record_id,kind,source_record_id);
CREATE INDEX progression_edges_from_subject ON progression_edges(source_subject,kind,target_record_id)
    WHERE source_subject IS NOT NULL;
CREATE INDEX progression_edges_record_reference ON progression_edges(referenced_record_id,target_record_id)
    WHERE referenced_record_id IS NOT NULL;


CREATE INDEX progression_restrictions ON record_progression(record_id) WHERE part=0 AND restrictions_json IS NOT NULL;
CREATE INDEX progression_companions ON record_progression(record_id) WHERE part=0 AND companions_json IS NOT NULL;
CREATE INDEX progression_selectors ON record_progression(record_id) WHERE part=0 AND selectors_json IS NOT NULL;
CREATE UNIQUE INDEX progression_award_address ON progression_edges(
    owner_record_id,grant_part,step_index,effect_index,member_index) WHERE kind='award';
CREATE INDEX progression_awards_reverse ON progression_edges(
    target_record_id,role,source_record_id,lane,grant_part,step_index,effect_index,member_index)
    WHERE kind='award';
CREATE INDEX progression_prerequisite_family ON progression_edges(search_family,target_record_id)
    WHERE search_family IS NOT NULL;

-- Old ordinals and binding bodies cannot establish the new addresses.
DROP TABLE progression_outcomes;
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
    UNIQUE(owner_record_id,grant_part,step_index,effect_index,member_index),
    CHECK((operation='proficiency_floor' AND rank IS NOT NULL AND rank BETWEEN 1 AND 4)
       OR (operation='proficiency_increase' AND rank IS NOT NULL AND rank BETWEEN 1 AND 4)
       OR (rank IS NULL AND operation IN (
           'grant','choose','inherit_category','speed_floor','base_capacity',
           'additional_capacity','suppress','replace','spellbook_cantrips',
           'prepare_cantrips','repertoire_cantrips','spellbook_additions','repertoire_additions',
           'spell_slot','slot_capacity','innate_cantrip','signature_spell',
           'deferred_grant'))),

    PRIMARY KEY(owner_record_id,ordinal)
) STRICT, WITHOUT ROWID;
CREATE INDEX progression_outcomes_target ON progression_outcomes(target_subject,owner_record_id,selection,rank,grant_part,step_index,effect_index,member_index);
CREATE INDEX progression_outcomes_proficiency ON progression_outcomes(subject,rank,owner_record_id);
