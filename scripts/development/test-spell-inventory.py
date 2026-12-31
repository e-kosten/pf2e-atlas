#!/usr/bin/env python3
"""Offline fixtures for spell-inventory.py. Run directly with Python 3.11+."""
from hashlib import sha256
import json
from pathlib import Path
import runpy
import sqlite3
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch


audit = SimpleNamespace(**runpy.run_path(str(Path(__file__).with_name("spell-inventory.py"))))
SPELL = "spells-srd:FireBall00000001"
FEAT = "feats-srd:Teaching00000001"
DEITY = "deities:Sunlight00000001"
UUID = "Compendium.pf2e.spells-srd.Item.Fireball"


class SpellInventory(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.db = sqlite3.connect(":memory:")
        self.addCleanup(self.db.close)
        self.db.executescript("""
            CREATE TABLE artifact_context(singleton,context_json);
            INSERT INTO artifact_context VALUES (1,'{"source_revision":"before"}');
            CREATE TABLE records(record_id INTEGER PRIMARY KEY,key UNIQUE,source_path,
              content_hash,name,source_type,publication_title,publication_remaster,pack_id);
            CREATE TABLE record_progression(record_id,part,grant_json,advancement_json);
        """)
        self.add(SPELL, "Fireball", "spell", {"level": {"value": 3}})

    def add(self, key, name, kind, system, **data):
        pack, ident = key.split(":")
        path = ident + ".json"
        raw = json.dumps(dict(_id=ident, system=system, **data)).encode()
        (self.root / path).write_bytes(raw)
        self.db.execute("INSERT OR REPLACE INTO records VALUES (NULL,?,?,?,?,?,?,?,?)",
                        (key, path, sha256(raw).hexdigest(), name, kind, "Book", 1, pack))

    def snapshot(self, catalog=None):
        return audit.snapshot(self.db, self.root, catalog or {})

    def test_order_magic_excludes_archetypes_and_prior_order_picks(self):
        prompt = dict(key="ChoiceSet", flag="order", choices={
            "filter": ["item:tag:druid-order", {"not": "item:tag:class-archetype"}]})
        def order(name, tags):
            text = f"<p><strong>Order Spell</strong> @UUID[{UUID}]</p>"
            return {}, dict(name=name, system=dict(traits=dict(otherTags=tags), description=dict(value=text)))
        owners = {
            audit.ORDER_EXPLORER: ({}, dict(system=dict(rules=[prompt]))),
            "classfeatures:Storm": order("Storm Order", ["druid-order"]),
            "classfeatures:Excluded": order("Special Order", ["druid-order", "class-archetype"]),
        }
        issues = []
        event, = audit.order_events(owners, {"Fireball": {SPELL}}, issues)
        self.assertEqual(issues, [])
        self.assertEqual(event["roster"], ["classfeatures:Storm"])
        previous, excluded = event["conditions"]["value"]
        self.assertEqual(previous["value"]["providers"], [audit.ORDER_EXPLORER])
        self.assertEqual(excluded["kind"], "not")
        self.assertEqual(excluded["value"]["value"]["providers"], [audit.ORDER_MAGIC])
        self.assertEqual(excluded["value"]["value"]["value"], "storm-order")

    def test_spell_list_is_symbolic_and_checked_against_the_class(self):
        self.add(FEAT, "Spellcasting", "feat", {})
        grant = {"target": {"kind": "spell_list", "tradition": "primal"}, "operation": {"kind": "grant"}}
        step = {"timing": {"trigger": "acquisition", "earliest_level": 1},
                "effects": [{"kind": "advancement", "value": {"kind": "capability", "value": grant}}]}
        self.db.execute("INSERT INTO record_progression SELECT record_id,0,?,NULL FROM records WHERE key=?",
                        (json.dumps({"steps": [step]}), FEAT))
        records = self.snapshot()["records"]
        self.assertEqual(records[FEAT]["receipts"], [])
        lists = {"druid": {"access": {"Fixed": "Primal"}, "feature": FEAT}}
        issues = audit.check_spell_lists(lists, records)
        self.assertFalse(any(item[0] == "druid" for item in issues))
        lists["sorcerer"] = lists.pop("druid")
        self.assertIn(["sorcerer", FEAT, "primal", "spell_list_grant"], audit.check_spell_lists(lists, records))

    def test_independent_leads_do_not_become_personal_grants(self):
        self.add(FEAT, "Teaching", "feat", {
            "description": {"value": (
                f"<p>You learn the @UUID[{UUID}] spell.</p>"
                f"<p>For example, @UUID[{UUID}] is on that list.</p>"
                f"<p>See @UUID[{UUID}].</p>"
                "<p>Choose a cantrip from the occult spell list.</p>"
                f"<p>@UUID[{UUID} II]</p>")},
            "prerequisites": {"value": [{"value": "You can cast spells."}]},
        })
        record = self.snapshot()["records"][FEAT]
        self.assertEqual([lead["disposition"] for lead in record["leads"]],
                         ["future_lead", "example", "reference", "open_pool", "unresolved", "prerequisite"])
        self.assertEqual(record["leads"][0]["target"], SPELL)
        self.assertIsNone(record["leads"][4]["target"])
        self.assertEqual(record["reviewed"], [])
        self.assertEqual(record["receipts"], [])

    def test_ambiguous_name_withholds_target_but_journal_embed_uses_exact_id(self):
        self.add("spells-srd:Another000000001", "Fireball", "spell", {"level": {"value": 3}})
        journal = "journals:Chapter000000001"
        self.add(journal, "Chapter", None, {}, pages=[{
            "_id": "page", "text": {"content": (
                f"<p>@UUID[{UUID}]</p>"
                "<p>@Embed[Compendium.pf2e.spells-srd.Item.FireBall00000001 inline hr=false]</p>")}}])
        first, second = self.snapshot()["records"][journal]["leads"]
        self.assertIsNone(first["target"])
        self.assertEqual(second["target"], SPELL)
        self.assertEqual(second["field"], "/pages/page/text/content")

    def test_checked_declaration_joins_literal_once_and_detects_wording_changes(self):
        text = f"You learn the @UUID[{UUID}] ritual."
        self.add(FEAT, "Teaching", "feat", {
            "level": {"value": 2}, "description": {"value": text},
            "rules": [{"key": "GrantItem", "uuid": UUID}]})
        catalog = {FEAT: dict(kind="learn_ritual", targets=[SPELL], level=2, ritual_rule=0,
                              description=sha256(text.encode()).hexdigest())}
        effect = dict(kind="receive", value=dict(target=SPELL, field="/system/rules/0/uuid",
                      lane="fixed", role="automatic", spell=dict(kind="ritual")))
        grant = dict(steps=[dict(timing=dict(trigger="acquisition", earliest_level=2), effects=[effect])])
        self.db.execute("INSERT INTO record_progression SELECT record_id,1,?,NULL FROM records WHERE key=?",
                        (json.dumps(grant), FEAT))
        self.assertIn([FEAT, SPELL, "wrong_ritual_or_level"], self.snapshot(catalog)["issues"])
        self.add(SPELL, "Fireball", "spell", {"level": {"value": 3}, "ritual": {}})
        snapshot = self.snapshot(catalog)
        self.assertNotIn([FEAT, SPELL, "wrong_ritual_or_level"], snapshot["issues"])
        row, = snapshot["records"][FEAT]["reviewed"]
        self.assertEqual(row["structured_overlap"], ["/system/rules/0/uuid"])
        self.assertEqual(row["disposition"], "supported_grant")
        catalog[FEAT]["ritual_rule"] = 1
        row, = self.snapshot(catalog)["records"][FEAT]["reviewed"]
        self.assertEqual(row["review"], "receipt_mismatch")
        catalog[FEAT]["description"] = "changed"
        self.assertIn([FEAT, audit.DESCRIPTION, "changed_reviewed_wording"], self.snapshot(catalog)["issues"])

    def test_named_spells_check_member_timing_and_the_full_limit(self):
        limit = dict(kind="daily_choice", picks=2)
        source = dict(kind="benefit", roles=[limit], threshold=4, printed_ranks=[3],
                      spells=[SPELL], members={SPELL: dict(level=6)})
        with patch.dict(audit.SPELL_SOURCES, {FEAT: source}):
            event, = audit.expected(FEAT, None, {}, {}, {})
        rule = dict(listed_rank=dict(kind="exact", rank=3), limit=limit)
        receipt = dict(target=SPELL, field=audit.DESCRIPTION, role="offer",
                       timing=dict(earliest_level=6), benefit=dict(kind="rule", rule=rule))
        self.assertTrue(audit.compatible(event, receipt))
        self.assertFalse(audit.compatible(event, dict(receipt, timing=dict(earliest_level=4))))
        self.assertFalse(audit.compatible(dict(event, origin=dict(kind="unknown")), receipt))
        self.assertFalse(audit.compatible(dict(event, recipient=dict(kind="eidolon")), receipt))
        self.assertFalse(audit.compatible(dict(event, cast_rank=dict(kind="half_level_up")), receipt))
        rule["limit"] = dict(kind="daily_choice", picks=1)
        self.assertFalse(audit.compatible(event, receipt))

    def test_rank_and_receipt_are_separate_evidence(self):
        self.add(DEITY, "Sunlight", "deity", {"spells": {"5": UUID}})
        row, = self.snapshot()["records"][DEITY]["reviewed"]
        self.assertEqual((row["base_rank"], row["rank"]), (3, 5))
        self.assertEqual(row["review"], "receipt_mismatch")
        effect = dict(kind="receive", value=dict(target=SPELL, field="/system/spells/5", lane="declared",
                      role="offer", spell=dict(kind="cleric_list", rank=5)))
        grant = dict(steps=[dict(timing={}, effects=[effect])])
        self.db.execute("INSERT INTO record_progression SELECT record_id,1,?,NULL FROM records WHERE key=?",
                        (json.dumps(grant), DEITY))
        row, = self.snapshot()["records"][DEITY]["reviewed"]
        self.assertEqual(row["disposition"], "list_access")

    def test_devotion_conditions_follow_targets_across_reordering(self):
        heal = "spells-srd:zNN9212H2FGfM7VS"
        harm = "spells-srd:jFmWSIpJGGebim6y"
        shield = "spells-srd:ZL97DcoJ8us6EwAF"
        review = dict(kind="devotion_choice", requires_font={heal: "heal", harm: "harm"},
                      targets=[harm, shield, heal])
        rows = list(audit.expected(FEAT, review, {}, {}, {}))
        self.assertEqual([row["requires_font"] for row in rows], ["harm", None, "heal"])

    def test_a_class_award_and_each_mind_choice_need_different_evidence(self):
        mind = "classfeatures:Example000000001"
        roster = {"standard": [{"target": SPELL, "name": "Fireball"}],
                  "surface": {"target": "spells-srd:Surface000000001"}}
        choices = {}
        scopes = {
            audit.DEDICATION: "psychic_first_cantrip",
            audit.DEVELOPMENT: "psychic_dedication",
            audit.PARALLEL: "different_mind",
        }
        self.assertEqual(set(audit.PROVIDERS), set(scopes))
        for owner, scope in scopes.items():
            rows = list(audit.expected(owner, {"kind": "choice"}, {mind: roster}, {}, {}))
            expected = [(SPELL, "standard", mind, scope)]
            if owner != audit.DEDICATION:
                expected.append(("spells-srd:Surface000000001", "surface", mind, scope))
            self.assertEqual([(r["target"], r["role"], r["producer"], r["scope"]) for r in rows],
                             expected)
            choices[owner] = rows[0]
        step = dict(target=SPELL, producer=mind, scope="psychic_dedication", role="offer",
                    condition=None, benefit=dict(kind="psi_cantrip", role="standard"))
        self.assertFalse(audit.compatible(choices[audit.DEVELOPMENT], step))
        prior = dict(kind="prior_selection", providers=[mind], flag="dedicationCantrip", value="fireball")
        step["condition"] = dict(kind="not", value=dict(kind="test", value=prior))
        self.assertTrue(audit.compatible(choices[audit.DEVELOPMENT], step))
        step["scope"] = "different_mind"
        self.assertFalse(audit.compatible(choices[audit.PARALLEL], step))
        step["condition"] = None
        self.assertTrue(audit.compatible(choices[audit.PARALLEL], step))
        fixed = dict(proposed="psi_cantrip", target=SPELL, role="standard")
        step.update(producer=None, scope=None, role="automatic")
        self.assertFalse(audit.compatible(fixed, step))
        step["condition"] = dict(kind="test", value=dict(kind="option", family="class", value="psychic", producer=None))
        self.assertTrue(audit.compatible(fixed, step))

    def test_reconciliation_preserves_repeats_and_separates_reclassification_from_new_evidence(self):
        grant = dict(field="x", target="y", role="automatic", lane="fixed",
                     timing={"trigger": "acquisition"}, benefit={"rule": {"recipient": "caster"}})
        def receipts(*rows):
            return {FEAT: {"receipts": rows}}
        changed = dict(grant, timing={"trigger": "acquisition", "earliest_level": 6})
        other = dict(grant, benefit={"rule": {"recipient": "familiar"}})
        self.assertEqual(audit.compare_occurrences(receipts(grant, grant, grant), receipts(changed, grant, other),
                                         "receipts"), dict(unchanged=1, changed=1, removed=1, added=1))
        lead = dict(field="x", paragraph=1, occurrence=0, digest="abc", target="y",
                    signals=["grant"], disposition="future_lead")
        self.assertEqual(audit.compare_occurrences({FEAT: {"leads": [lead]}},
                                         {FEAT: {"leads": [dict(lead, disposition="supported_grant"),
                                                           dict(lead, digest="def")]}}, "leads"),
                         dict(unchanged=0, changed=1, removed=0, added=1))

    def test_comparison_is_independent_of_row_ids_and_detects_pin_changes(self):
        source = {"description": {"value": f"<p>@UUID[{UUID}]</p>"}}
        self.add(FEAT, "Teaching", "feat", source)
        before = self.snapshot()
        self.add(FEAT, "Teaching", "feat", source)
        self.assertEqual(before, self.snapshot())
        self.db.execute("""UPDATE artifact_context SET context_json='{"source_revision":"after"}'""")
        self.add(FEAT, "Teaching", "feat", {"description": {"value": "You can cast spells."}})
        self.add(DEITY, "Sunlight", "deity", {"spells": {"5": UUID}})
        diff = audit.compare(before, self.snapshot())
        self.assertEqual((diff["before"], diff["after"]), ("before", "after"))
        self.assertEqual(set(diff["changes"]), {FEAT, DEITY})
        self.assertIsNone(diff["changes"][DEITY]["before"])
        (self.root / "Teaching00000001.json").write_text("{}")
        with self.assertRaisesRegex(ValueError, "Source hash differs"):
            self.snapshot()


if __name__ == "__main__":
    unittest.main()
