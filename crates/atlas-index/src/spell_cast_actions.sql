-- Cast options are derived from the checked base spell and its casting forms.
ALTER TABLE spell_projection ADD COLUMN cast_actions_state TEXT NOT NULL DEFAULT 'missing'
  CHECK(cast_actions_state IN ('value','missing','null','invalid','not_applicable'));

CREATE TABLE spell_filter_cast_actions(
  spell_id INTEGER NOT NULL REFERENCES spell_projection ON DELETE CASCADE,
  value TEXT NOT NULL CHECK(value IN ('one_action','two_actions','three_actions','free','reaction','longer')),
  matches INTEGER CHECK(matches IN (0,1)),
  PRIMARY KEY(spell_id,value)
) WITHOUT ROWID, STRICT;
