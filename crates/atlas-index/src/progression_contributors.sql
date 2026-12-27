-- One input to an existing award, never another traversable edge.
ALTER TABLE progression_edges ADD COLUMN contributor_record_id INTEGER
    REFERENCES records(record_id) ON DELETE CASCADE
    CHECK (contributor_record_id IS NULL OR
        (kind='award' AND role IS NOT NULL AND role IN ('offers','conditional_grants')
         AND contributor_record_id<>source_record_id AND contributor_record_id<>target_record_id));
CREATE INDEX progression_awards_contributed_by
    ON progression_edges(contributor_record_id,source_record_id,target_record_id,role)
    WHERE contributor_record_id IS NOT NULL;
