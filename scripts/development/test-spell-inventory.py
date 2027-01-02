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
            CREATE TABLE relationship_occurrences(record_id,owners_json,field_path,kind,ordinal,
                                                  authored_target,target_record_id);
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

    def test_domain_requires_a_positive_matching_domain(self):
        event = dict(proposed="domain", target=SPELL, listed=1, level=1,
                     conditions="fire", limit="domain_spell",
                     restriction="Choose a Player Core domain or another you have access to.")
        focus = dict(kind="focus", rank=dict(kind="exact", rank=1), role=dict(kind="domain_spell"))
        guard = dict(kind="test", value=dict(kind="capability", test=dict(
            restriction=dict(text="fire · Choose a Player Core domain or another you have access to."))))
        receipt = dict(target=SPELL, field=audit.DESCRIPTION, role="offer", condition=guard,
                       timing=dict(earliest_level=1), benefit=focus, picks=1, distinct=True)
        self.assertTrue(audit.compatible(event, receipt))
        owner = (dict(digest="abc"), dict(type="feat", system=dict(level=dict(value=0))))
        domain = dict(kind="domain", domain_limit=dict(kind="domain_spell"))
        terms = audit.source_terms({FEAT: owner}, {FEAT: domain}, {}, {}, [])
        unnumbered = dict(event, level=terms[FEAT]["threshold"])
        self.assertTrue(audit.compatible(unnumbered, dict(receipt, timing={})))
        self.assertFalse(audit.compatible(unnumbered, receipt))
        self.assertFalse(audit.compatible(event, dict(receipt, condition=dict(kind="not", value=guard))))
        self.assertFalse(audit.compatible(dict(event, conditions="ire"), receipt))
        self.assertFalse(audit.compatible(dict(event, restriction="Requires a different source."), receipt))
        cleric = dict(event, class_name="Cleric")
        self.assertFalse(audit.compatible(cleric, receipt))
        both = dict(kind="all", value=[dict(kind="test", value=dict(
            kind="option", family="class", producer=None, value="cleric")), guard])
        self.assertTrue(audit.compatible(cleric, dict(receipt, condition=both)))

    def test_hex_is_an_automatic_focus_grant(self):
        event = dict(proposed="named_hex", target=SPELL, listed=0, level=1, limit=dict(kind="hex"))
        focus = dict(kind="focus", rank=dict(kind="cantrip"), role=dict(kind="hex"))
        receipt = dict(target=SPELL, field=audit.DESCRIPTION, role="automatic",
                       timing=dict(earliest_level=1), benefit=focus)
        self.assertTrue(audit.compatible(event, receipt))
        focus["kind"] = "swap"
        self.assertFalse(audit.compatible(event, receipt))

    def test_named_spells_check_member_timing_and_the_full_limit(self):
        limit = dict(kind="daily_choice", count=2)
        source = dict(kind="benefit", roles=[limit], threshold=4, printed_ranks=[3],
                      spells=[SPELL], members={SPELL: dict(level=6)})
        event, = audit.expected(FEAT, None, {}, {}, {}, {FEAT: source})
        rule = dict(kind="innate", listed_rank=dict(kind="exact", rank=3), uses=dict(kind="daily_choice", count=2))
        receipt = dict(target=SPELL, field=audit.DESCRIPTION, role="offer", picks=2, distinct=True,
                       timing=dict(earliest_level=6), benefit=rule)
        self.assertTrue(audit.compatible(event, receipt))
        self.assertFalse(audit.compatible(event, dict(receipt, timing=dict(earliest_level=4))))
        self.assertFalse(audit.compatible(dict(event, origin=dict(kind="unknown")), receipt))
        self.assertFalse(audit.compatible(dict(event, recipient="eidolon"), receipt))
        self.assertFalse(audit.compatible(dict(event, cast_rank=dict(kind="half_level_up")), receipt))
        rule["kind"] = "focus"
        self.assertFalse(audit.compatible(event, receipt))
        rule["kind"] = "innate"
        self.assertFalse(audit.compatible(event, dict(receipt, picks=1)))
        rule["uses"]["count"] = 1
        self.assertFalse(audit.compatible(event, receipt))

    def test_independent_controls_cover_nested_localized_and_structured_sources(self):
        folder = self.root / "static/lang"
        folder.mkdir(parents=True)
        (folder / "en.json").write_text(json.dumps({"Rule": {"Refill": "When you Refocus, "
                                                           "completely refill your focus pool."}}))
        self.add(FEAT, "Teaching", "feat", {
            "description": {"value": "@Localize[Rule.Refill]"},
            "rules": [{"key": "ItemAlteration", "predicate": ["spellcasting:innate"]},
                      {"key": "ActiveEffectLike", "path": "system.resources.focus.max"}],
        }, items=[{"system": {"description": {"value": f"You learn @UUID[{UUID}]."}}}])
        report = self.snapshot()
        self.assertEqual(report["controls"]["localized"], 1)
        record = report["records"][FEAT]
        fields = {row["field"]: row for row in record["leads"]}
        self.assertIn("resource", fields[audit.DESCRIPTION]["signals"])
        self.assertEqual(fields["/items/0/system/description/value"]["target"], SPELL)
        self.assertEqual(fields["/system/rules/0/predicate/0"]["proposed"], "structured")
        self.assertIn("/system/rules/1/path", fields)
        self.assertFalse(record["reviewed"] or record["receipts"])

    def test_residual_terms_use_source_order_and_independent_rank_evidence(self):
        owner = dict(digest="abc", name="Example")
        mist = "spells-srd:Mist000000000001"
        markup = f"@UUID[{UUID}] @UUID[{UUID} II] @UUID[Compendium.pf2e.spells-srd.Item.Mist]"
        record = dict(type="feat", system=dict(description=dict(value=markup), level=dict(value=7)))
        source = dict(kind="benefit", source_hash="abc", positions=[3, 1],
                      role=dict(innate=dict(kind="daily_choice", count=1)))
        issues = []
        rows = audit.source_terms({FEAT: (owner, record)}, {FEAT: source},
                                  {"Fireball": {SPELL}, "Mist": {mist}}, {SPELL: 3, mist: 2}, issues)
        self.assertEqual(issues, [])
        self.assertEqual(rows[FEAT]["spells"], [mist, SPELL])
        self.assertEqual(rows[FEAT]["printed_ranks"], [2, 3])
        self.assertEqual(rows[FEAT]["threshold"], 7)
        source["source_hash"] = "wrong"
        self.assertEqual(audit.source_terms({FEAT: (owner, record)}, {FEAT: source},
                                           {}, {}, issues), {})
        self.assertIn([FEAT, "changed_spell_source"], issues)

    def test_curriculum_preserves_empty_ranks_and_distinguishes_school_spells(self):
        labels = ["cantrips", "1st", "2nd", "3rd", "4th", "5th", "6th", "7th", "8th", "9th"]
        rows = "".join(f"<li><strong>{label}:</strong> "
                       + (f"@UUID[{UUID}]" if label == "3rd" else "") + "</li>" for label in labels)
        text = f"<strong>Curriculum</strong></p><ul>{rows}</ul><strong>School Spells</strong> @UUID[{UUID}]"
        self.assertEqual(audit.curriculum(text, {"Fireball": {SPELL}}), [[], [], [], [SPELL]] + [[]]*6)
        with self.assertRaisesRegex(ValueError, "Unexpected curriculum row"):
            audit.curriculum(text.replace("4th", "5th"), {})

    def test_full_refocus_control_rejects_capacity_and_unconditional_bond(self):
        text = "Whenever you Refocus while your bonded item is in your possession, completely refill your focus pool."
        operation = dict(kind="refill_pool", method="refocus_with_bond")
        def check(**overrides):
            issues = []
            rule = dict(trigger=overrides.pop("trigger", dict(kind="recovery")), operation=operation | overrides)
            pools = [dict(grant=dict(effect=dict(kind="contribution", rule=rule)))]
            audit.check_effects(FEAT, text, {}, pools, audit.Counter(), issues)
            return issues
        self.assertEqual(check(), [])
        for changed in [dict(amount=dict(kind="add", count=1)), dict(trigger=dict(kind="acquisition")),
                        dict(method="refocus")]:
            self.assertEqual(check(**changed), [[FEAT, "wrong_refocus_benefit"]])

    def test_adaptive_choice_requires_all_branches_and_an_earlier_source(self):
        owner = "feats-srd:DBWfPOYZaupwo3rz"
        declaration = dict(adapted_from="feats-srd:X9tKWtQrAcmn26Nv")
        def check():
            issues = []
            audit.check_effects(owner, "", declaration, rows, audit.Counter(), issues)
            return issues
        rows = []
        def adaptation(name):
            return dict(kind="adaptation", effect=dict(kind=name))
        for tradition in ("arcane", "divine", "occult", "primal"):
            effect = adaptation("choose_cantrip_or_first_from_prior")
            prior = dict(kind="prior_selection", providers=["feats-srd:X9tKWtQrAcmn26Nv"],
                         flag="alternate-tradition", value=tradition)
            rows.append(dict(grant=dict(effect=effect, tradition=tradition, level=None),
                             timing=dict(trigger="acquisition", earliest_level=5),
                             address=[0, len(rows), 0], condition=dict(kind="test", value=prior)))
        for op, mode in (("prepare_as_class", "prepared"), ("replace_same_rank", "repertoire"),
                         ("forbid_heightening_and_signature_at_first_rank", None)):
            rows.append(dict(grant=dict(effect=adaptation(op), mode=mode), address=[0, len(rows), 0]))
        self.assertFalse(check())
        for obj, field, wrong in ((declaration, "adapted_from", FEAT),
                                  (rows[0], "condition", rows[1]["condition"]),
                                  (rows[2], "address", [1, 2, 0]),
                                  (rows[1]["timing"], "earliest_level", 1),
                                  (rows[5]["grant"], "mode", "prepared")):
            original, obj[field] = obj[field], wrong
            self.assertEqual(check(), [[owner, "wrong_adapted_spell_choice"]])
            obj[field] = original
        rows.pop(3)
        self.assertEqual(check(), [[owner, "wrong_adapted_spell_choice"]])

    def test_retained_spell_requires_the_daily_book_pick_and_does_not_expire(self):
        owner = "feats-srd:yaxf1Tpk5iwPCSpW"
        rule = dict(duration=dict(kind="lasting"),
                    operation=dict(kind="swap", limit=dict(kind="retain_same_tradition")))
        guard = dict(kind="test", value=dict(kind="prior_selection", flag="spell-choice", value="a-daily-spell",
                                             providers=["feats-srd:4HZTLPKPteEFsa7n"]))
        row = dict(grant=dict(effect=dict(rule=rule)), condition=guard)
        def check(rows):
            issues = []
            audit.check_spell_dependencies(owner, rows, issues)
            return [issue[1] for issue in issues]
        self.assertEqual(check([row]), [])
        self.assertEqual(check([]), ["wrong_choice_branches"])
        self.assertEqual(check([dict(row, condition=None)]), ["wrong_spell_dependency"])
        guard["value"]["value"] = "a-cantrip"
        self.assertEqual(check([row]), ["wrong_spell_dependency"])
        guard["value"]["value"] = "a-daily-spell"
        rule["duration"] = dict(kind="until_preparation")
        self.assertEqual(check([row]), ["wrong_spell_dependency"])

    def test_reference_proof_preserves_repeat_and_detects_wrong_target(self):
        self.add(FEAT, "Teaching", "feat", {"description": {"value": f"@UUID[{UUID}] @UUID[{UUID}]"}})
        insert = """INSERT INTO relationship_occurrences
                    SELECT src.record_id,'[]',?,'uuid',?,?,target.record_id
                    FROM records src, records target WHERE src.key=? AND target.key=?"""
        self.db.execute(insert, (audit.DESCRIPTION, 0, UUID, FEAT, SPELL))
        issues = self.snapshot()["issues"]
        self.assertIn([FEAT, audit.DESCRIPTION, "reference_order", [SPELL, SPELL], [SPELL]], issues)
        self.db.execute(insert, (audit.DESCRIPTION, 1, UUID, FEAT, SPELL))
        self.assertNotIn("reference_order", str(self.snapshot()["issues"]))
        self.db.execute("UPDATE relationship_occurrences SET target_record_id=record_id WHERE ordinal=1")
        self.assertIn([FEAT, audit.DESCRIPTION, 1, "reference_resolution", UUID, FEAT], self.snapshot()["issues"])

    def test_later_example_does_not_discard_the_actual_grant(self):
        text = f"Learn the @UUID[{UUID}] spell. For example, choose a red flame."
        row, = audit.discover(audit.DESCRIPTION, text, {"Fireball": {SPELL}})
        self.assertEqual(row["proposed"], "future_lead")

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
                     timing={"trigger": "acquisition"}, benefit={"kind":"innate", "recipient":"caster"})
        def receipts(*rows):
            return {FEAT: {"receipts": rows}}
        changed = dict(grant, timing={"trigger": "acquisition", "earliest_level": 6})
        other = dict(grant, benefit={"kind":"innate", "recipient":"familiar"})
        self.assertEqual(audit.compare_occurrences(receipts(grant, grant, grant), receipts(changed, grant, other),
                                         "receipts"), dict(unchanged=1, changed=1, removed=1, added=1))
        def study(store):
            return receipts(dict(grant, benefit=dict(kind="study", grant=store)))
        self.assertEqual(audit.compare_occurrences(study("familiar"), study("keepsake"), "receipts"),
                         dict(unchanged=0, changed=0, removed=1, added=1))
        def focus(who):
            return receipts(dict(grant, benefit=dict(kind="focus", role=dict(kind="grant", recipient=who))))
        self.assertEqual(audit.compare_occurrences(focus("caster"), focus("eidolon"), "receipts"),
                         dict(unchanged=0, changed=0, removed=1, added=1))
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
