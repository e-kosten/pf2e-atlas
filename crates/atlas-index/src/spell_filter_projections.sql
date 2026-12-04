-- Derived from retained checked spell source. The authored spell query fields retain their meanings.
ALTER TABLE spell_projection ADD COLUMN recorded_defense_state TEXT NOT NULL DEFAULT 'missing'
  CHECK(recorded_defense_state IN ('value','missing','invalid','not_applicable'));
ALTER TABLE spell_projection ADD COLUMN duration_kind_state TEXT NOT NULL DEFAULT 'missing'
  CHECK(duration_kind_state IN ('value','missing','null','invalid','not_applicable'));
ALTER TABLE spell_projection ADD COLUMN duration_kind TEXT
  CHECK((duration_kind_state='value' AND duration_kind IS NOT NULL AND
         duration_kind IN ('fixed','maximum','until_next_turn','until_daily_preparations','instantaneous','unlimited','conditional','unlisted'))
        OR (duration_kind_state<>'value' AND duration_kind IS NULL));
ALTER TABLE spell_projection ADD COLUMN duration_seconds INTEGER CHECK(duration_seconds>0);
ALTER TABLE spell_projection ADD COLUMN duration_calendar_unit TEXT CHECK(duration_calendar_unit IN ('months','years'));
ALTER TABLE spell_projection ADD COLUMN duration_calendar_amount INTEGER
  CHECK((duration_calendar_unit IS NULL AND duration_calendar_amount IS NULL) OR
        (duration_calendar_unit IS NOT NULL AND duration_calendar_amount IS NOT NULL AND duration_calendar_amount>0));

CREATE TABLE spell_filter_defenses(
  spell_id INTEGER NOT NULL REFERENCES spell_projection ON DELETE CASCADE,
  value TEXT NOT NULL CHECK(value IN ('fortitude','reflex','will','ac','no_defense','no_save')),
  matches INTEGER CHECK(matches IN (0,1)),
  PRIMARY KEY(spell_id,value)
) WITHOUT ROWID, STRICT;

CREATE TABLE spell_filter_effects(
  spell_id INTEGER NOT NULL REFERENCES spell_projection ON DELETE CASCADE,
  form_key TEXT NOT NULL,
  entry_key TEXT NOT NULL,
  type TEXT,
  damage INTEGER CHECK(damage IN (0,1)),
  healing INTEGER CHECK(healing IN (0,1)),
  PRIMARY KEY(spell_id,form_key,entry_key)
) WITHOUT ROWID, STRICT;
