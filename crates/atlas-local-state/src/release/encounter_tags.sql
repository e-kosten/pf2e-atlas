CREATE TABLE encounter_tags (
  encounter_id INTEGER NOT NULL REFERENCES encounters(id) ON DELETE CASCADE,
  tag TEXT NOT NULL CHECK(length(trim(tag)) > 0),
  PRIMARY KEY (encounter_id, tag)
) WITHOUT ROWID;
