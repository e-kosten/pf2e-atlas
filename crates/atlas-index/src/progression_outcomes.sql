-- Retain record-to-record and subject-to-record edges. Outcomes carry
-- their own source coordinates and are rebuilt from the checked snapshots.
CREATE TABLE retained_progression_edges (
    edge_id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL CHECK(kind IN ('prerequisite','feat_access')),
    owner_record_id INTEGER NOT NULL REFERENCES records(record_id) ON DELETE CASCADE,
    source_record_id INTEGER REFERENCES records(record_id) ON DELETE CASCADE,
    source_subject TEXT,
    target_record_id INTEGER NOT NULL REFERENCES records(record_id) ON DELETE CASCADE,
    referenced_record_id INTEGER REFERENCES records(record_id) ON DELETE CASCADE,
    field_path TEXT NOT NULL,
    occurrence_path TEXT,
    ordinal INTEGER NOT NULL CHECK(ordinal >= 0),
    mechanism_json TEXT CHECK(mechanism_json IS NULL OR json_type(mechanism_json)='object'),
    CHECK((source_record_id IS NULL) <> (source_subject IS NULL)),
    CHECK(
        (kind='prerequisite' AND target_record_id IS owner_record_id AND occurrence_path IS NOT NULL
         AND mechanism_json IS NULL AND (referenced_record_id IS NULL OR source_subject IS NOT NULL))
        OR
        (kind='feat_access' AND source_record_id IS owner_record_id
         AND referenced_record_id IS NULL AND occurrence_path IS NULL AND mechanism_json IS NOT NULL)
    ),
    UNIQUE(kind, owner_record_id, ordinal)
) STRICT;

INSERT INTO retained_progression_edges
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
    binding_json TEXT CHECK(binding_json IS NULL OR json_type(binding_json)='object'),
    CHECK((operation='deferred_grant') = (binding_json IS NOT NULL)),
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
CREATE INDEX progression_outcomes_target ON progression_outcomes(target_subject,owner_record_id);
CREATE INDEX progression_outcomes_proficiency ON progression_outcomes(subject,rank,owner_record_id);
