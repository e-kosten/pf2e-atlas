ALTER TABLE progression_edges RENAME TO progression_edges_v56;
CREATE TABLE progression_edges (
    edge_id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL CHECK(kind IN ('prerequisite','feat_access','skill_grant','spell_access')),
    owner_record_id INTEGER NOT NULL REFERENCES records(record_id) ON DELETE CASCADE,
    source_record_id INTEGER REFERENCES records(record_id) ON DELETE CASCADE,
    source_subject TEXT,
    target_record_id INTEGER REFERENCES records(record_id) ON DELETE CASCADE,
    target_subject TEXT,
    referenced_record_id INTEGER REFERENCES records(record_id) ON DELETE CASCADE,
    field_path TEXT NOT NULL,
    occurrence_path TEXT,
    ordinal INTEGER NOT NULL CHECK(ordinal >= 0),
    mechanism_json TEXT CHECK(mechanism_json IS NULL OR json_type(mechanism_json)='object'),
    CHECK((source_record_id IS NULL) <> (source_subject IS NULL)),
    CHECK((target_record_id IS NULL) <> (target_subject IS NULL)),
    CHECK(
        (kind='prerequisite' AND target_record_id IS owner_record_id AND occurrence_path IS NOT NULL
         AND mechanism_json IS NULL AND (referenced_record_id IS NULL OR source_subject IS NOT NULL))
        OR
        (kind='feat_access' AND source_record_id IS owner_record_id AND target_record_id IS NOT NULL
         AND referenced_record_id IS NULL AND occurrence_path IS NULL AND mechanism_json IS NOT NULL)
        OR
        (kind='spell_access' AND source_record_id IS owner_record_id
         AND referenced_record_id IS NULL AND occurrence_path IS NULL AND mechanism_json IS NOT NULL)
        OR
        (kind='skill_grant' AND source_record_id IS owner_record_id AND target_subject IS NOT NULL
         AND referenced_record_id IS NULL AND occurrence_path IS NULL AND mechanism_json IS NULL)
    ),
    UNIQUE(kind, owner_record_id, ordinal)
) STRICT;

INSERT INTO progression_edges SELECT * FROM progression_edges_v56;
DROP TABLE progression_edges_v56;

CREATE INDEX progression_edges_from_record ON progression_edges(source_record_id,kind,target_record_id);
CREATE INDEX progression_edges_to_record ON progression_edges(target_record_id,kind,source_record_id);
CREATE INDEX progression_edges_from_subject ON progression_edges(source_subject,kind,target_record_id)
    WHERE source_subject IS NOT NULL;
CREATE INDEX progression_edges_to_subject ON progression_edges(target_subject,kind,source_record_id)
    WHERE target_subject IS NOT NULL;
CREATE INDEX progression_edges_record_reference ON progression_edges(referenced_record_id,target_record_id)
    WHERE referenced_record_id IS NOT NULL;
