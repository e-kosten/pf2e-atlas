#!/usr/bin/env python3
"""Audit spell access in a local Atlas publication using Python 3.11 or newer.

Run from the repository root, with the PF2e checkout used by this workspace.

  python3 scripts/development/spell-inventory.py snapshot .atlas/workspace.sqlite "$ATLAS_PF2E_SOURCE" > .atlas/spell-inventory.json
  python3 scripts/development/spell-inventory.py compare BEFORE.json AFTER.json
  python3 scripts/development/test-spell-inventory.py

Each snapshot checks the admitted source bytes, scans the authored text and
links, then reconciles the reviewed declarations with the published receipts.
Read 'issues' first. Review 'leads' in context before proposing a declaration.
Patterns only generate leads. 'reviewed' contains the separate source decisions.
Use --check on a full snapshot to fail on missing or changed acceptance cases.
No generated inventory or source excerpts belong in version control.
"""
import argparse
from collections import Counter, defaultdict
from contextlib import closing
from hashlib import sha256
from html import unescape
import json
from pathlib import Path
import re
import sqlite3
import sys
import tomllib


CATALOG = Path(__file__).resolve().parents[2] / "crates/atlas-record/src/progression/records"
TERMS = CATALOG.parent / "spell_terms.toml"
DESCRIPTION = "/system/description/value"
DOMAINS = "journals:EEZvDB1Z7ezwaxIr"
DREAM = "classfeatures:8dAm3ULUqaK4N5a7"
DEDICATION = "feats-srd:OW3W2vMARiojda7e"
DEVELOPMENT = "feats-srd:HkbP5zbN2meRiP7w"
PARALLEL = "feats-srd:KgD26HpSrKyciB8f"
HARROWER = "feats-srd:0i4zOM1p0rFxnc5m"
ORDER_EXPLORER = "feats-srd:9onf3uGvZRnNLPR6"
ORDER_MAGIC = "feats-srd:oHdUwzUUblg3neCT"
EXPANSION = "feats-srd:A7ofsoPva0UtjqrX"
OTHERWORLDLY = "feats-srd:Pat4H0VbmApblZxc"
PREFIX = "Compendium.pf2e.spells-srd."
LINK = re.compile(r"@(?:UUID|Embed)\[(Compendium\.pf2e\.spells-srd\.[^\]]+)\]")
BREAK = re.compile(r"</(?:p|li|h[1-6]|tr)>", re.I)
SPELL = re.compile(r"\b(?:spells?|cantrips?|rituals?|repertoire|spellbook|spellcasting)\b", re.I)
LEAD = re.compile(
    r"\b(?:gain|gains|cast|learn|learned|choose|select|add|adds|prepare|prepared|know|"
    r"grant(?:s|ed)?|repertoire|spell list|spellbook|bloodline spells|sorcerous gifts|"
    r"muse spell|initial revelation|(?:standard|unique) psi cantrips)\b", re.I)
POOL = re.compile(r"\b(?:spell list|tradition|cantrips? of your choice|any (?:common )?spell)\b", re.I)
EXAMPLE = re.compile(r"\b(?:for example|for instance|such as|e\.g\.)", re.I)
QUALIFIER = re.compile(r"\b(?:if|unless|only|when|provided|as long as)\b.{0,150}", re.I)
INTENTS = {
    "slots": re.compile(r"\bspell slots?\b", re.I),
    "preparation": re.compile(r"\bprepar(?:e|ed|ation)\b", re.I),
    "repertoire": re.compile(r"\brepertoire\b", re.I),
    "list": re.compile(r"\bspell list\b", re.I),
    "learning": re.compile(r"\blearn(?:s|ed)?\b", re.I),
    "casting": re.compile(r"\bcan cast\b", re.I),
    "grant": re.compile(r"\b(?:gain|grant)(?:s|ed)?\b", re.I),
}


def declarations(root):
    result = {}
    for path in sorted(root.glob("*/*.toml")):
        data = tomllib.loads(path.read_text(encoding="utf-8"))
        for family in ("spells", "psychic"):
            if family in data:
                owner = data["owner"]
                if owner in result:
                    raise ValueError(f"Repeated spell declaration for {owner}")
                result[owner] = data[family]
    return result


def admitted(db, root):
    """Use the publication for admission and identity, the pin for independent evidence."""
    root = root.resolve()
    for row in db.execute("""
        SELECT key, source_path, content_hash, name, source_type, publication_title,
               publication_remaster
        FROM records
        ORDER BY key
    """):
        key, path, digest, name, kind, book, remaster = row
        source = (root / path).resolve()
        if not source.is_relative_to(root):
            raise ValueError(f"Source path outside the supplied checkout for {key}")
        raw = source.read_bytes()
        if sha256(raw).hexdigest() != digest:
            raise ValueError(f"Source hash differs from the workspace for {key} at {path}")
        data = json.loads(raw)
        if data["_id"] != key.split(":")[1]:
            raise ValueError(f"Wrong source identity for {key}")
        edition = {1: "remaster", 0: "legacy", None: "unspecified"}[remaster]
        yield key, dict(name=data.get("name", name), path=path, kind=kind or "journal",
                        book=book, edition=edition, digest=digest), data


def scalars(value, pointer=""):
    """Keep source pointers for rules, embedded items and localized fields."""
    if isinstance(value, dict):
        for key, child in value.items():
            token = key.replace("~", "~0").replace("/", "~1")
            yield from scalars(child, f"{pointer}/{token}")
    elif isinstance(value, list):
        for i, child in enumerate(value):
            yield from scalars(child, f"{pointer}/{i}")
    else:
        yield pointer, value


def localization(root):
    strings = {}
    for path in sorted((root / "static/lang").glob("*en.json")):
        if not path.name.startswith("sf2e"):
            strings.update((field[1:].replace("/", "."), value)
                           for field, value in scalars(json.loads(path.read_bytes()))
                           if isinstance(value, str))
    return strings


LOCALIZE = re.compile(r"@Localize\[([^\]]+)\]")
SIGNAL = re.compile(r"spell|cantrip|ritual|repertoire|curriculum|focus[._ -]*(?:point|pool|max|value)|"
                    r"refocus|innate|attun|grimoire|heighten|slot|apparition|domain spell|@Localize", re.I)
CHANGE = re.compile(r"\b(?:exchange|replace|swap|substitute|attune|heighten|recover|refill|restore|"
                    r"retrain|gain|increase|decrease|lose|change)\w*\b", re.I)
RESOURCE = re.compile(r"\b(?:refocus\w*|focus[._ -]*(?:points?|pool|max|value)|"
                      r"(?:spell|additional) slots?|attunement|innate (?:\w+ )?spells?)\b", re.I)


def fields(data, strings, totals):
    for field, value in scalars(data):
        totals["scalars"] += 1
        if not isinstance(value, str):
            if "/slots/" in field or "/spells/" in field:
                text = json.dumps(value)
                yield field, text, text
            continue
        if field.endswith("/text/content") and field.startswith("/pages/"):
            page = data["pages"][int(field.split("/")[2])]
            field = f"/pages/{page['_id']}/text/content"
        text = strings.get(value, value)
        if "@Localize[" in text:
            text = LOCALIZE.sub(lambda m: strings.get(m[1], m[0]), text)
        if text != value:
            totals["localized"] += 1
        if "@Localize[" in text:
            totals["unresolved_localization"] += 1
        if SIGNAL.search(text) or SIGNAL.search(field) or "/rules/" in field or "/traits/" in field:
            yield field, value, text


def scan(data, strings, index, totals):
    leads = []
    structured = []
    for field, raw, text in fields(data, strings, totals):
        if text.startswith(PREFIX):
            structured.append(dict(field=field, authored=text, target=resolve(text, index),
                                   digest=sha256(raw.encode()).hexdigest()))
        if "/rules/" in field and field.endswith("/key"):
            totals[text] += 1
        for row in discover(field, text, index):
            if raw != text:
                row["localized_digest"] = row["digest"]
                row["digest"] = sha256(raw.encode()).hexdigest()
            leads.append(row)
    return leads, structured


def resolve(uuid, index):
    if not uuid.startswith(PREFIX):
        return None
    token = uuid.removeprefix(PREFIX).removeprefix("Item.")
    keys = index.get(token, ())
    return next(iter(keys)) if len(keys) == 1 else None


def discover(field, markup, index):
    """Scan prose even when no spell resolves or no Atlas declaration exists."""
    digest = sha256((markup or "").encode()).hexdigest()
    for part, paragraph in enumerate(BREAK.split(markup or "")):
        text = " ".join(unescape(re.sub(r"<[^>]+>", " ", paragraph)).split())
        references = list(LINK.finditer(text))
        spell = SPELL.search(text)
        candidate = spell and LEAD.search(text)
        resource = RESOURCE.search(text) or (spell and CHANGE.search(text))
        structured = ("/rules/" in field or "/traits/" in field or "/slots/" in field
                      or field.endswith("/system/spells") or "/system/spells/" in field)
        if structured and not references and (SIGNAL.search(text) or SIGNAL.search(field)
                or ("/choices/" in field and text.startswith(("item:slug:", "feat:")))):
            yield dict(field=field, digest=digest, paragraph=part, occurrence=0, excerpt=text[:280],
                       authored=text, target=resolve(text, index), proposed="structured", review="pending",
                       signals=["structured"], conditions=None, disposition="structured")
            continue
        candidate = candidate or resource
        prerequisite = field.startswith("/system/prerequisites/")
        if not references and not candidate and not (prerequisite and SPELL.search(text)):
            continue
        signals = [label for label, pattern in INTENTS.items() if pattern.search(text)]
        if resource and not spell:
            signals.append("resource")
        for n, match in enumerate(references or [None]):
            uuid = match[1] if match else None
            if match and match[0].startswith("@Embed["):
                # Embed attributes follow an ID. A UUID name can contain spaces.
                uuid = uuid.split(" ", 1)[0]
            target = resolve(uuid, index) if uuid else None
            if uuid and not target:
                meaning = "unresolved"
            elif prerequisite:
                meaning = "prerequisite"
            elif EXAMPLE.search(text) and not resource and not (candidate and match and LEAD.search(text[:match.start()])):
                meaning = "example"
            elif not uuid and POOL.search(text):
                meaning = "open_pool"
            elif candidate:
                meaning = "future_lead"
            else:
                meaning = "reference"
            start = max(0, match.start() - 100) if match else 0
            qualifier = QUALIFIER.search(text)
            yield dict(field=field, digest=digest, paragraph=part, occurrence=n, excerpt=text[start:start + 280],
                       authored=uuid, target=target, proposed=meaning, review="pending",
                       signals=signals,
                       conditions=qualifier[0] if qualifier else None,
                       disposition=meaning)


def check_references(db, controls, index, totals, issues):
    """Cross-check independently resolved UUIDs before consulting progression grants."""
    observed = defaultdict(list)
    for owner, owners, field, kind, ordinal, token, target in db.execute("""
        SELECT a.key,t.owners_json,t.field_path,t.kind,t.ordinal,t.authored_target,b.key
        FROM relationship_occurrences t JOIN records a ON a.record_id=t.record_id
        LEFT JOIN records b ON b.record_id=t.target_record_id
        WHERE t.authored_target LIKE 'Compendium.pf2e.spells-srd.%' OR b.source_type='spell'
        ORDER BY a.key,t.owners_json,t.field_path,t.ordinal
    """):
        totals["reference_" + kind] += 1
        if resolve(token, index) != target:
            issues.append([owner, field, ordinal, "reference_resolution", token, target])
        if owners == "[]" and field == DESCRIPTION:
            observed[owner, field].append(target)
        elif owner == DOMAINS and field == "/text/content":
            page, = json.loads(owners)
            observed[owner, f"/pages/{page['identity']['Stable']}/text/content"].append(target)
    expected = defaultdict(list)
    for owner, (leads, _) in controls.items():
        for row in leads:
            if row["target"] and (row["field"] == DESCRIPTION or
                                  (owner == DOMAINS and row["field"].endswith("/text/content"))):
                expected[owner, row["field"]].append(row["target"])
    for key in sorted(expected.keys() | observed.keys()):
        if expected[key] != observed[key]:
            issues.append([*key, "reference_order", expected[key], observed[key]])


def published(db):
    receipts = defaultdict(list)
    pools = defaultdict(list)
    lists = {}
    for owner, raw, schedule, part in db.execute("""
        SELECT r.key, p.grant_json, p.advancement_json, p.part FROM record_progression p
        JOIN records r USING(record_id)
        WHERE p.grant_json LIKE '%spells-srd:%' OR p.grant_json LIKE '%"spell"%'
           OR p.grant_json LIKE '%"spell_list"%' OR p.advancement_json IS NOT NULL
        ORDER BY r.key, p.part
    """):
        if schedule:
            table = json.loads(schedule)
            if table.get("spell_lists"):
                casting = table.get("casting")
                feature = casting.get("table", {}).get("feature") if isinstance(casting, dict) else None
                lists[table["slug"]] = dict(access=table["spell_lists"], feature=feature)
        if not raw:
            continue
        grant = json.loads(raw)
        for i, step in enumerate(grant["steps"]):
            for j, effect in enumerate(step["effects"]):
                address = [part, i, j]
                value = effect["value"]
                if effect["kind"] == "receive" and value["target"].startswith("spells-srd:"):
                    contributor = value.get("contributor", {})
                    receipts[owner].append(dict(
                        target=value["target"], field=value["field"], role=value["role"],
                        lane=value["lane"], benefit=value.get("spell"), timing=step["timing"],
                        address=address, occurrence=value.get("occurrence"),
                        condition=step.get("condition"), producer=contributor.get("producer"),
                        scope=contributor.get("scope")))
                    if value["role"] == "offer":
                        options = (grant.get("choice") or {}).get("options", [])
                        if len(options) == 1 and step.get("option") == 0 and step.get("slot") == 0:
                            receipts[owner][-1]["picks"] = options[0]["picks"]
                            receipts[owner][-1]["distinct"] = options[0]["distinct"]
                elif effect["kind"] == "advancement" and value["kind"] == "spell":
                    pools[owner].append(dict(grant=value["value"], timing=step["timing"], address=address,
                                             condition=step.get("condition")))
                elif effect["kind"] == "advancement" and value["kind"] == "capability":
                    grant = value["value"]
                    if grant["target"]["kind"] == "spell_list":
                        pools[owner].append(dict(grant=grant, timing=step["timing"], condition=step.get("condition")))
    return receipts, pools, lists


# The exclusions and symbolic access cases are reviewed separately because they
# should never generate a personal receipt to an individual spell.
BOUNDARIES = {
    "feats-srd:zAJY8rLvZjzOK0Mt": "Sin Reservoir grants a daily slot for a curriculum spell.",
}
OPEN = {
    EXPANSION: "Two additional cantrips. Prepared capacity or repertoire depends on class and tradition.",
    OTHERWORLDLY: "One arcane innate cantrip at will, heightened with level.",
    "classfeatures:fEOj0eOBe34qYdAa": "Bard repertoire uses the occult tradition.",
    "classfeatures:gmnx7e1g08bppbqt": "Sorcerer repertoire uses the bloodline's tradition.",
}
PROVIDERS = {
    DEDICATION: ("psychic_first_cantrip", "Standard of the selected dedication mind."),
    DEVELOPMENT: ("psychic_dedication", "Same dedication mind. Exclude the first standard pick."),
    PARALLEL: ("different_mind", "Standard or surface of a different conscious mind."),
}
MEANINGS = {
    "devotion": "Learn Lay on Hands as a divine devotion spell.",
}


def domain_events(owners, index, ranks, issues):
    """Resolve the two award columns independently from the admitted journal."""
    journal = DOMAINS
    if journal not in owners:
        issues.append([journal, "missing_domain_journal"])
        return {}
    _, data = owners[journal]
    rows = []
    events = defaultdict(list)
    for page in data["pages"]:
        content = page["text"]["content"].split("<hr", 1)[0]
        fields = re.split(r"<strong>(?:Advanced )?Domain Spell</strong>", content)
        columns = [LINK.findall(column) for column in fields]
        if list(map(len, columns)) != [0, 1, 1]:
            issues.append([journal, page["_id"], "wrong_domain_sections"])
            continue
        keys = [resolve(column[0], index) for column in columns[1:]]
        if [ranks.get(key) for key in keys] != [1, 4]:
            issues.append([journal, page["_id"], "invalid_domain_columns"])
            continue
        slug = page["name"].removesuffix(" Domain").lower()
        rows.append(dict(page=page["_id"], slug=slug, initial=keys[0], advanced=keys[1]))
        for key, rank, level, limit in zip((keys[0], keys[0], keys[1]), (1, 1, 4), (1, 4, 8),
                                            ("domain_spell", "alternate_domain", "advanced_domain")):
            events[limit].append(dict(field=f"/pages/{page['_id']}/text/content", target=key,
                                      proposed="domain", listed=rank, limit=limit, level=level,
                                      journal=journal, conditions=slug))
    if (len(rows) != 61 or len({r["slug"] for r in rows}) != 61
            or len({r[col] for r in rows for col in ("initial", "advanced")}) != 122):
        issues.append([journal, "wrong_domain_pairs"])
    return events


def order_events(owners, index, issues):
    """Read the explorer's filter and each eligible order's initial spell directly."""
    rules = owners.get(ORDER_EXPLORER, ({}, {}))[1].get("system", {}).get("rules", [])
    prompts = [r for r in rules if r.get("key") == "ChoiceSet" and r.get("flag") == "order"]
    if len(prompts) != 1 or prompts[0].get("choices") != {
        "filter": ["item:tag:druid-order", {"not": "item:tag:class-archetype"}]
    }:
        issues.append([ORDER_EXPLORER, "order_selector"])
        return
    choices = defaultdict(dict)
    for key, (_, data) in sorted(owners.items()):
        if not key.startswith("classfeatures:"):
            continue
        system = data["system"]
        tags = system.get("traits", {}).get("otherTags", [])
        if "druid-order" not in tags or "class-archetype" in tags:
            continue
        spells = [resolve(uuid, index) for p in BREAK.split(system["description"]["value"])
                  if "<strong>Order Spell</strong>" in p for uuid in LINK.findall(p)]
        if len(spells) != 1 or not spells[0]:
            issues.append([key, "initial_order_spell"])
            continue
        choices[spells[0]][key] = data["name"].lower().replace(" ", "-")
    for target, orders in sorted(choices.items()):
        def prior(provider, value):
            return dict(kind="test", value=dict(kind="prior_selection", providers=[provider],
                                                 flag="order", value=value))
        branches = [dict(kind="all", value=[prior(ORDER_EXPLORER, slug),
                         dict(kind="not", value=prior(ORDER_MAGIC, slug))]) for slug in orders.values()]
        yield dict(field=DESCRIPTION, target=target, proposed="order_magic", roster=list(orders),
                   conditions=branches[0] if len(branches) == 1 else dict(kind="any", value=branches))


def curriculum(markup, index):
    """Read independent rank rows, including empty rows. Never infer a row from spell rank."""
    rows = []
    for entry in re.split(r"</(?:li|p)>", markup, flags=re.I):
        label = re.sub(r"<[^>]*>", "", entry).strip().lower()
        if match := re.match(r"(cantrips|[1-9](?:st|nd|rd|th))\b", label):
            rank = 0 if match[1] == "cantrips" else int(match[1][0])
            if rank != len(rows):
                raise ValueError(f"Unexpected curriculum row {match[1]}")
            rows.append([resolve(link, index) for link in LINK.findall(entry)])
    if len(rows) != 10:
        raise ValueError(f"Expected ten curriculum rows, found {len(rows)}")
    return rows


def conscious_minds(owners, index, issues):
    minds = {}
    for key, (_, doc) in owners.items():
        system = doc.get("system") or {}
        if not key.startswith("classfeatures:") or "psychic-conscious-mind" not in system.get(
                "traits", {}).get("otherTags", []):
            continue
        markup = system["description"]["value"]
        sections = re.split(r"<strong>(?:Granted Spells|Standard Psi Cantrips|Unique Psi Cantrips)</strong>",
                            markup)
        groups = [[resolve(link, index) for link in LINK.findall(s)] for s in sections]
        if list(map(len, groups)) != [0, 9, 2, 3] or any(
                t is None for group in groups for t in group):
            issues.append([key, "invalid_mind_sections"])
            continue
        def spells(group):
            return [dict(target=t, name=owners[t][0]["name"]) for t in group]
        _, grant, standard, special = groups
        minds[key] = dict(repertoire=spells(grant), standard=spells(standard),
                          **dict(zip(("surface", "deeper", "deepest"), spells(special))))
    return minds


def tagged_repertoire(markup, tags, index):
    """Match each link to its own printed label, including variable gifts."""
    text = unescape(re.sub(r"<[^>]*>", " ", markup))
    rows = {}
    for match in LINK.finditer(text):
        label = re.search(r"(cantrip|[1-9](?:st|nd|rd|th)|initial|advanced|greater|vessel spell)\s*:?\s*$",
                          text[:match.start()], re.I)
        if not label:
            raise ValueError("unlabelled repertoire entry")
        token = label[1].lower()
        value = int(token[0]) if token[0].isdigit() else 0 if token == "cantrip" else token
        target = resolve(match[1], index)
        if rows.setdefault(target, value) != value:
            raise ValueError("conflicting entries on the same repertoire")
    labels = list(rows.values())
    if "sorcerer-bloodline" in tags:
        names = {"initial": "bloodline", "advanced": "advanced_bloodline", "greater": "greater_bloodline"}
        if [v for v in labels if isinstance(v, str)] != list(names):
            raise ValueError("missing bloodline focus stage")
        return dict(kind="roster", positions=[LINK.findall(markup).index(link)+1
                    for link in dict.fromkeys(LINK.findall(markup))],
                    roles=[dict(kind=names.get(v, "gift")) for v in labels], ranks=labels)
    if "oracle-mystery" in tags:
        domains = re.search(r"<strong>Related Domains</strong>([^<]+)", markup)
        if not domains or labels[4:] != ["initial", "advanced", "greater"]:
            raise ValueError("invalid mystery sections")
        return dict(kind="mystery", references="all", printed_labels=labels,
                    domains=[name.strip() for name in domains[1].split(",")])
    if labels != [*range(10), "vessel spell"]:
        raise ValueError("invalid apparition sections")
    return dict(kind="apparition", references="all", printed_labels=labels)


def source_role(member):
    """Read the role attached to each occurrence, independent of Rust's selection grouping."""
    if isinstance(member, str):
        return dict(kind=member)
    (family, terms), = member.items()
    if family == "new_rituals":
        return dict(kind=family, **terms)
    return dict(kind=terms) if isinstance(terms, str) else terms


def source_terms(owners, terms, index, printed, issues):
    """Only use reviewed terms for the meaning of independently observed passages."""
    sources = {}
    for key in sorted(terms.keys() - owners.keys()):
        issues.append([key, "missing_spell_source"])
    for key, (meta, doc) in owners.items():
        system = doc.get("system") or {}
        markup = system.get("description", {}).get("value", "")
        review = terms.get(key)
        if review:
            review = {"kind": "benefit", **review}
            if "role" in review:
                review["role"] = source_role(review["role"])
            if "roles" in review:
                review["roles"] = [source_role(member) for member in review["roles"]]
        tags = system.get("traits", {}).get("otherTags", [])
        if key.startswith("classfeatures:") and {"animist-apparition", "sorcerer-bloodline", "oracle-mystery"}.intersection(tags) and "class-archetype" not in tags:
            try:
                review = {**(review or {}), **tagged_repertoire(markup, tags, index)}
            except ValueError as exc:
                issues.append([key, "tagged_repertoire", str(exc)])
                continue
        if key.startswith("classfeatures:") and "class-archetype" not in tags:
            if "druid-order" in tags:
                review = dict(kind="roster", references="all", role=dict(kind="order"))
            elif "magus-hybrid-study" in tags:
                start = markup.find("<strong>Conflux Spell</strong>")
                if start < 0 or "<strong>Studious Spells</strong>" not in markup[start:]:
                    issues.append([key, "hybrid_study_headings"])
                    continue
                first = len(LINK.findall(markup[:start])) + 1
                review = dict(kind="roster", positions=list(range(first, first + 4)),
                              roles=[dict(kind="conflux")] + [dict(kind="studious_spell")] * 3)
            elif "witch-lesson" in tags:
                count = len(LINK.findall(markup))
                clause = LINK.sub("@", markup)
                if count not in (2, 5) or not re.fullmatch(
                        r"<p>[^@<]*You gain the @ hex(?:, and your|; your|\. Your) familiar learns "
                        r"(?:@|your choice of @, @, @, or @)\.</p>", clause.strip()):
                    issues.append([key, "witch_lesson"])
                    continue
                role = "familiar" if count == 2 else "familiar_choice"
                review = dict(kind="roster", references="all",
                              roles=[dict(kind="hex")] + [dict(kind=role)] * (count - 1))
            elif "witch-patron" in tags:
                lesson = markup.partition("<strong>Lesson ")[2].partition("</p>")[0]
                count = len(LINK.findall(lesson.partition("your familiar learns ")[2]))
                if count not in (1, 2):
                    issues.append([key, "patron_lesson"])
                    continue
                role = "familiar" if count == 1 else "familiar_choice"
                review = dict(kind="roster", references="all",
                              roles=[dict(kind="hex")] + [dict(kind=role)] * count)
        if not review:
            if ("wizard-arcane-school" in tags and "<strong>Curriculum</strong>" in markup
                    and key.startswith("classfeatures:")):
                review = dict(kind="school")
            elif key == "classfeatures:1qt9KS6pCqXK8NQd" and "dirge" in markup.lower():
                review = dict(kind="casting", references="all", role=dict(kind="dirge"))
            else:
                continue
        if review.get("source_hash", meta["digest"]) != meta["digest"]:
            issues.append([key, "changed_spell_source"])
            continue
        row = dict(review)
        kind = row["kind"]
        level = (system.get("level") or {}).get("value")
        row.setdefault("threshold", level if doc.get("type") == "feat" and level and level > 0 else None)
        named = (row.get("role") or row.get("roles") or "sacrifice" in row
                 or kind in {"font", "muse", "composition", "unified"})
        if named and not (row.get("positions") or row.get("unlinked")):
            row["references"] = "all"
        links = [resolve(link, index) for link in LINK.findall(markup)]
        if kind in ("school", "branch", "sin", "trunk", "runelord"):
            try:
                row["curriculum"] = curriculum(markup, index)
            except ValueError as exc:
                issues.append([key, "curriculum", str(exc)])
                continue
            section = re.split(r"<strong>(?:Initial |Advanced )?School Spells?:?</strong>", markup)
            targets = [resolve(link, index) for link in LINK.findall(section[-1])] if len(section) == 2 else []
            if links != [t for group in row["curriculum"] for t in group] + targets:
                issues.append([key, "out_of_section_spell"])
        elif row.get("references") == "all":
            targets = links
        else:
            targets = [links[i-1] if 0 < i <= len(links) else None for i in row.get("positions", [])]
        for mention in row.get("unlinked", []):
            targets.append(mention["target"])
            if "name" in mention:
                row.setdefault("written_names", {})[mention["target"]] = mention["name"]
        if any(t not in printed for t in targets) or (row.get("references") and not targets):
            issues.append([key, "unresolved_spell_roster", targets])
            continue
        if "sacrifice" in row:
            actions = re.findall(r"@UUID\[Compendium\.pf2e\.feats-srd\.Item\.([^\]]+)\]", markup)
            candidates = [k for k, (_, feat) in owners.items() if k.startswith("feats-srd:")
                          and actions in ([feat.get("name")], [feat.get("_id")])]
            if len(candidates) != 1 or len(targets) != 1:
                issues.append([key, "ambiguous_substitution"])
                continue
            row["action"], = candidates
        row["spells"] = targets
        row["printed_ranks"] = [printed[t] for t in targets]
        if "role" in row:
            row["roles"] = [row["role"]] * len(targets)
        if "roles" in row and len(row["roles"]) != len(targets):
            issues.append([key, "wrong_role_count"])
            continue
        row["members"] = {}
        for override in row.get("overrides", []):
            position = override["position"]
            if 0 < position <= len(targets) and targets[position-1] not in row["members"]:
                row["members"][targets[position-1]] = override
            else:
                issues.append([key, "invalid_override", position])
        if providers := row.get("branch_providers"):
            # Verify the alternative answers using the automation, independently
            # of the description clauses used in preparation.
            flag = row["branch"]
            choices = {}
            for provider in providers:
                prompts = [rule for rule in owners[provider][1]["system"]["rules"]
                           if rule.get("rollOption") == flag and rule.get("key") == "ChoiceSet"]
                options = {c["value"]: c["label"].removeprefix("PF2E.Trait").lower()
                           for prompt in prompts for c in prompt["choices"]}
                if len(prompts) != 1 or not options or choices and choices != options:
                    issues.append([key, "inconsistent_branch_provider", provider])
                choices = options
            for target in targets:
                doc = owners[target][1]
                slug = doc["system"].get("slug") or re.sub(r"[^a-z0-9]+", "-", doc["name"].lower())
                groups = [r.get("predicate", []) for r in system["rules"] if r["key"] == "ItemAlteration"]
                groups += [term["and"] for r in system["rules"] if r["key"] == "ChoiceSet"
                           and isinstance(r["choices"], dict)
                           for clause in r["choices"]["filter"] for term in clause["or"]]
                answers = {choice for choice in choices for group in groups
                           if flag + ":" + choice in group and any(
                               "item:slug:" + slug in (v.get("or", []) if isinstance(v, dict) else [v]) for v in group)}
                if len(answers) != 1:
                    issues.append([key, "ambiguous_earlier_answer", target])
                    continue
                answer = answers.pop()
                row["members"][target] = dict(
                    prior=dict(kind="test", value=dict(kind="prior_selection", providers=providers,
                                                        flag=flag, value=answer)),
                    origin=dict(kind="innate", tradition=choices[answer]))
        sources[key] = row
    return sources


def expected(owner, review, minds, system, index, sources=None):
    if source := (sources or {}).get(owner):
        kind = source["kind"]
        if kind == "font":
            [(producer, prompt)] = [(i, r) for i, r in enumerate(system["rules"])
                                    if r.get("key") == "ChoiceSet" and r.get("flag") == "divineFont"]
            for option, (target, answer) in enumerate(zip(source["spells"], prompt["choices"], strict=True)):
                font = answer["value"]
                if answer["predicate"] != [f"deity:primary:font:{font}"]:
                    raise ValueError("Divine Font no longer follows the primary deity")
                yield dict(field=DESCRIPTION, target=target, proposed="font_preparation",
                           producer=producer, option=option, font=font)
            return
        for rank, choices in enumerate(source.get("curriculum", [])):
            for target in choices:
                yield dict(field=DESCRIPTION, target=target, proposed="book", listed=rank,
                           picks=2 if rank == 1 else 1, level=max(1, 2 * rank - 1), conditions=kind)
        inherited_from = source.get("inherit", {})
        if school := inherited_from.get("curriculum"):
            for rank, choices in enumerate(sources[school]["curriculum"]):
                for spell in choices:
                    yield dict(field=DESCRIPTION, target=spell, proposed="named_curriculum_access",
                               conditions=kind, level=source["threshold"], listed=rank,
                               limit=dict(kind="curriculum_access"), roster=school)
        if earlier := inherited_from.get("except_prior"):
            base = sources[earlier]
            if len(base["spells"]) < 2 or any(role["kind"] != "focus_choice" for role in base["roles"]):
                raise ValueError(f"Missing prior focus selection for {owner}")
            for target, rank in zip(base["spells"], base["printed_ranks"], strict=True):
                prior = dict(kind="test", value=dict(kind="prior_selection", providers=[earlier],
                                                    flag="focus-spell", value=target))
                yield dict(field=DESCRIPTION, target=target, proposed="named_focus_choice",
                           conditions=kind, level=source["threshold"], listed=rank,
                           limit=dict(kind="focus_choice"), roster=earlier, origin=base["benefit_origin"],
                           prior=dict(kind="not", value=prior))
        if school_list := inherited_from.get("school_list"):
            roster = school_list["source"]
            base = sources[roster]
            limit = source["roles"][0]
            inherited = {} if roster == owner else dict(zip(base["spells"], base["printed_ranks"]))
            for provider in school_list.get("include", []):
                prior = sources[provider]
                inherited.update(zip(prior["spells"], prior["printed_ranks"]))
            for school in base["inherit"]["school_list"]["schools"]:
                for rank, choices in enumerate(sources[school]["curriculum"]):
                    if rank <= limit["school_maximum"]:
                        for spell in choices:
                            if inherited.setdefault(spell, rank) != rank:
                                raise ValueError(f"Inconsistent curriculum rank for {spell}")
            for spell, rank in sorted(inherited.items()):
                yield dict(field=DESCRIPTION, target=spell, proposed="named_mythic_innate_choice",
                           conditions=kind, level=source["threshold"], listed=rank,
                           limit=limit, roster=roster)
        for number, target in enumerate(source.get("spells", [])):
            if sacrifice := source.get("sacrifice"):
                yield dict(field=DESCRIPTION, target=target, proposed="sacrifice_preparation",
                           level=source["threshold"], conditions=source["requirement"],
                           action=source["action"], **sacrifice)
                continue
            if roles := source.get("roles"):
                role = roles[number]["kind"]
                member = source.get("members", {}).get(target, {})
                level = member.get("level", source.get("threshold"))
                if source.get("benefit_duration", {}).get("kind") == "item":
                    level = None
                if role == "creed" and number >= 4:
                    level = 10 if number < 6 else 14
                if role == "gift":
                    level = max(1, source["ranks"][number]*2-1)
                elif role == "studious_spell":
                    level = (7, 11, 13)[number-len(roles)]
                elif role in ("advanced_bloodline", "greater_bloodline"):
                    level = 6 if role == "advanced_bloodline" else 10
                yield dict(field=DESCRIPTION, target=target, proposed="named_" + role,
                           conditions=kind, level=level, listed=source["printed_ranks"][number],
                           learned=source["ranks"][number] if role=="gift" else None,
                           slot=(2 if number<4 else 3 if number<6 else 4) if role=="creed" else None,
                           limit=roles[number], picks=roles[number].get("count"), cast_rank=member.get("cast_rank"),
                           prior=member.get("prior"), origin=member.get("origin", source.get("benefit_origin")),
                           recipient=source.get("recipient"),
                           duration=source.get("benefit_duration"),
                           class_name=source.get("class_name"),
                           restriction=member.get("requirement", source.get("requirement")))
                continue
            if kind in ("apparition", "mystery"):
                label = source["printed_labels"][number]
                focus = isinstance(label, str)
                rank = source["printed_ranks"][number]
                level = ({"initial": 1, "advanced": 6, "greater": 12, "vessel spell": 1}[label]
                         if focus else max(1, label*2-1))
                yield dict(field=DESCRIPTION, target=target, proposed=kind + ("_focus" if focus else "_repertoire"),
                           conditions=kind, level=level, listed=rank,
                           role=("primary_apparition" if kind == "apparition" else f"{label}_revelation") if focus else None)
                continue
            role = {"muse": "muse_repertoire"}.get(kind, "focus")
            advanced = kind == "runelord" or (number and kind not in ("composition", "muse"))
            yield dict(field=DESCRIPTION, target=target, proposed=role, conditions=kind,
                       listed=source["printed_ranks"][number],
                       role=(("protected_cantrip" if number else "composition") if kind == "composition"
                             else ("advanced_school" if advanced else "initial_school")),
                       level=8 if advanced else 1)
    if owner.startswith("deities:"):
        for rank, uuid in sorted(system.get("spells", {}).items()):
            target = resolve(uuid, index)
            yield dict(field=f"/system/spells/{rank}", target=target, authored=uuid,
                       proposed="cleric_list", rank=int(rank), conditions="Cleric of this deity.")
        return
    if owner in OPEN or owner in BOUNDARIES:
        yield dict(field=DESCRIPTION, target=None, conditions=(OPEN | BOUNDARIES)[owner],
                   proposed="open_pool" if owner in OPEN else "symbolic")
        return
    if not review:
        return
    kind = review["kind"]
    if kind == "learn_ritual":
        literal = review.get("ritual_rule")
        for target in review["targets"]:
            yield dict(field=DESCRIPTION, target=target, proposed=kind, level=review["level"],
                       literal=f"/system/rules/{literal}/uuid" if literal is not None else None,
                       restriction=review.get("restriction"),
                       conditions=review.get("restriction", "Learn the named ritual."))
    if kind == "devotion_choice":
        for target in review["targets"]:
            font = review.get("requires_font", {}).get(target)
            condition = f"Deity allows {font}." if font else "Unrestricted."
            yield dict(field=DESCRIPTION, target=target, proposed=kind, conditions=condition, requires_font=font)
    if kind in MEANINGS:
        for target in review["targets"]:
            yield dict(field=DESCRIPTION, target=target, proposed=kind, conditions=MEANINGS[kind])
    if kind == "mind":
        roster = review["roster"]
        for role in ("standard", "surface", "deeper", "deepest"):
            spells = roster[role] if role == "standard" else [roster[role]]
            for spell in spells:
                yield dict(field=DESCRIPTION, target=spell["target"], proposed="psi_cantrip",
                           role=role, level={"deeper": 6, "deepest": 10}.get(role, 1),
                           conditions="Psychic with this conscious mind.")
        for rank, spell in enumerate(roster["repertoire"], 1):
            yield dict(field=DESCRIPTION, target=spell["target"], proposed="repertoire",
                       rank=rank, level=2 * rank - 1, conditions="Psychic with this conscious mind.")
    if owner in PROVIDERS:
        scope, condition = PROVIDERS[owner]
        for mind, roster in minds.items():
            for spell in roster["standard"]:
                yield dict(field=DESCRIPTION, target=spell["target"], producer=mind, scope=scope,
                           exclude=spell["name"].lower().replace(" ", "-") if owner == DEVELOPMENT else None,
                           proposed="psi_cantrip", role="standard", conditions=condition)
            if owner != DEDICATION:
                yield dict(field=DESCRIPTION, target=roster["surface"]["target"], producer=mind,
                           scope=scope, proposed="psi_cantrip", role="surface", conditions=condition)


def expansion_branches(pools):
    """Four prepared classes share one capacity effect. Count each tradition separately."""
    def option(name):
        return dict(kind="test", value=dict(kind="option", family="class", value=name, producer=None))

    branches = [(option("bard"), "occult"), (option("oracle"), "divine"), (option("psychic"), "occult")]
    for tradition in ("arcane", "divine", "occult", "primal"):
        test = dict(class_tradition=dict(source="bloodline", tradition=tradition))
        bloodline = dict(kind="test", value=dict(kind="capability", test=test))
        branches.append((dict(kind="all", value=[option("sorcerer"), bloodline]), tradition))
    prepared = [option(name) for name in ("cleric", "magus", "witch", "wizard")]
    branches.append((dict(kind="any", value=prepared), None))
    for guard, tradition in branches:
        matches = [p["grant"] for p in pools if p.get("condition") == guard]
        if len(matches) != 1 or matches[0].get("tradition") != tradition:
            return False
        rule = matches[0]["effect"].get("rule", {})
        amount = dict(kind="choose", minimum=2, maximum=2, distinct=True) if tradition else 2
        if rule.get("operation", {}).get("kind") != ("choose_repertoire" if tradition else "additional_slots") or rule.get("operation", {}).get("amount" if tradition else "count") != amount:
            return False
        if tradition and (rule.get("operation", {}).get("learned_rank") != dict(kind="cantrip")
                          or rule.get("operation", {}).get("pool") != "common_or_access"):
            return False
    return len(pools) == len(branches)


def psychic_guard(condition):
    return condition == dict(kind="test", value=dict(kind="option", family="class", value="psychic", producer=None))


def restriction_guard(event, text):
    guard = dict(kind="test", value=dict(kind="capability", test=dict(
        restriction=dict(text=text))))
    if label := event.get("class_name"):
        return dict(kind="all", value=[dict(kind="test", value=dict(
            kind="option", family="class", producer=None, value=label.lower())), guard])
    return guard


def recipient(benefit):
    if benefit.get("kind") == "focus":
        return benefit["role"].get("recipient")
    if benefit.get("kind") == "study" and benefit.get("grant") in (
            "familiar", "familiar_off_list", "familiar_choice"):
        return "familiar"
    return benefit.get("recipient")


def compatible(event, receipt):
    kind = event["proposed"]
    benefit = receipt["benefit"] or {}
    if kind == "order_magic":
        return (receipt["target"] == event["target"] and receipt["role"] == "offer"
                and receipt["field"] == DESCRIPTION and receipt["condition"] == event["conditions"]
                and receipt["timing"] == dict(trigger="acquisition", earliest_level=4)
                and benefit == dict(kind="focus", role=dict(kind="order_choice"),
                                    origin=dict(kind="class", tradition="primal"),
                                    rank=dict(kind="exact", rank=1))
                and receipt.get("picks") == 1 and receipt.get("distinct") is True)
    if kind == "learn_ritual":
        literal = event["literal"]
        guard = None
        if event["restriction"]:
            guard = dict(kind="test", value=dict(kind="capability", test=dict(
                restriction=dict(text=event["restriction"]))))
        return (receipt["target"] == event["target"] and benefit == dict(kind="ritual")
                and receipt["timing"] == dict(trigger="acquisition", earliest_level=event["level"])
                and receipt["role"] == "automatic" and receipt["lane"] == "fixed"
                and receipt["condition"] == guard and receipt["field"] == (literal or DESCRIPTION)
                and event["structured_overlap"] == ([literal] if literal else []))
    if kind == "font_preparation":
        guard = receipt.get("condition") or {}
        terms = guard.get("value") if guard.get("kind") == "all" else []
        return (receipt["target"] == event["target"] and receipt["field"] == DESCRIPTION
                and receipt["role"] == "conditional" and receipt["lane"] == "fixed"
                and receipt["timing"] == dict(trigger="daily_preparations", earliest_level=1)
                and benefit == dict(kind=kind, font=event["font"]) and len(terms) == 2
                and terms[0] == dict(kind="test", value=dict(kind="option", family="class",
                                                            value="cleric", producer=None))
                and terms[1]["kind"] == "test" and terms[1]["value"].items() >= dict(
                    kind="choice", producer=event["producer"], option=event["option"],
                    value=event["font"]).items())
    if kind == "sacrifice_preparation":
        return (receipt["target"] == event["target"] and receipt["field"] == DESCRIPTION
                and receipt["timing"] == dict(trigger="event", earliest_level=event["level"])
                and receipt["role"] == "automatic" and receipt["lane"] == "fixed"
                and receipt["condition"] == dict(kind="test", value=dict(kind="capability",
                    test=dict(restriction=dict(text=event["conditions"]))))
                and benefit == dict(kind=kind, action=event["action"],
                                    minimum_remaining_slot=event["minimum_remaining_slot"],
                                    minimum_prepared_rank=event["minimum_prepared_rank"]))
    if kind == "domain":
        domain = event["conditions"]
        if prior := event.get("restriction"):
            text = f"{domain} · {prior}"
        else:
            text = {
                "domain_spell": f"Your deity must grant the {domain} domain.",
                "advanced_domain": f"Requires the initial spell of the {domain} domain.",
                "alternate_domain": f"Your deity must offer {domain} as an alternate domain.",
            }[event["limit"]]
        if receipt.get("condition") != restriction_guard(event, text):
            return False
        return (receipt["target"] == event["target"] and receipt["field"] == DESCRIPTION
                and receipt["role"] == "offer" and benefit.get("kind") == "focus"
                and receipt["timing"].get("earliest_level") == event["level"]
                and benefit.get("rank") == dict(kind="exact", rank=event["listed"])
                and benefit.get("role") == dict(kind=event["limit"])
                and receipt.get("picks") == 1 and receipt.get("distinct") is True)
    if kind.startswith("named_"):
        role = kind.removeprefix("named_")
        listed = dict(kind="exact", rank=event["listed"]) if event["listed"] else dict(kind="cantrip")
        limit = event["limit"]
        if restriction := event.get("restriction"):
            if receipt.get("condition") != restriction_guard(event, restriction):
                return False
        if role in {"bloodline", "advanced_bloodline", "greater_bloodline", "focus_grant", "focus_choice", "accessible_focus_choice", "fervor_focus",
                    "grave", "order", "conflux", "protected_cantrip", "hex", "hex_choice", "link"}:
            expected_role = (dict(kind="grant", recipient=event.get("recipient") or "caster",
                                  duration=event.get("duration") or dict(kind="lasting"))
                             if role == "focus_grant" else limit)
            return (receipt["target"] == event["target"] and receipt["field"] == DESCRIPTION
                    and receipt["timing"].get("earliest_level") == event["level"]
                    and receipt["role"] == ("conditional" if role in ("advanced_bloodline", "greater_bloodline")
                                            else "offer" if role.endswith("_choice") else "automatic")
                    and benefit.get("kind") == "focus" and benefit.get("rank") == listed
                    and benefit.get("role") == expected_role
                    and (not event.get("origin") or event["origin"] == benefit.get("origin"))
                    and (not event.get("prior") or receipt.get("condition") == event["prior"]))
        if role == "permanent_self_choice":
            limit = dict(kind=role, **{k: {"minutes": None, **limit[k]} for k in ("lower", "higher")})
        if role in ("daily_choice", "repertoire_choice", "new_rituals"):
            count = event.get("picks")
            if not count or receipt.get("picks") != count or receipt.get("distinct") is not True:
                return False
            limit = dict(limit, count=count)
        expected = "innate"
        property = "uses"
        rank = benefit.get("listed_rank")
        if role in ("gift", "cantrip_choice", "fixed_cantrip", "apparition_addition", "repertoire_addition", "temporary_repertoire", "repertoire_choice"):
            expected, property = "repertoire_entry", "grant"
        elif role in ("daily_cast", "frequency_choice", "daily_one_action_on_owner", "slot_free_choice", "slot_free_alternative",
                      "restricted_cast", "repertoire_required", "on_death", "fervor", "halcyon"):
            expected = "cast"
        elif role in ("dirge", "studious_spell", "familiar_choice", "familiar", "familiar_off_list", "keepsake"):
            expected, property, limit = "study", "grant", role
            rank = benefit.get("learned_rank")
        elif role in ("focus_access", "list_only", "curriculum_access"):
            expected, property, limit = "spell_list", "access", role
        elif role in ("channel", "turn_replacement", "prepared_replacement"):
            expected, property, limit = "substitute", "replacement", role
        elif role == "new_rituals":
            expected, property, limit = "ritual_choice", "count", count
            rank = dict(kind="exact", rank=benefit.get("rank"))
        elif role in ("free_learning", "signature_if_known", "heightened_grant"):
            expected = "heighten_grant" if role == "heightened_grant" else role
            property, limit = "kind", expected
        elif role in ("creed", "both_fonts", "battle_font"):
            expected, property = "prepare", "permission"
            if role == "creed":
                limit = dict(kind=role, slot=event["slot"])
        elif role == "slot_permission":
            expected, property = "prepare", "permission"
            limit = dict(kind="restricted", cast_rank=event.get("cast_rank") or dict(kind="same_as_replaced"))
            if duration := event.get("duration"):
                limit.update(duration)

        if role == "gift":
            learned = event["learned"]
            if benefit.get("learned_rank") != (dict(kind="exact",rank=learned) if learned else dict(kind="cantrip")):
                return False
        offered = role in ("shared_daily", "new_rituals", "pet_spell", "daily_roll", "temporary_repertoire") or (
            role.endswith("_choice") and role != "permanent_self_choice")
        terms = benefit
        if role == "free_learning":
            terms = dict(benefit, duration=dict(kind="item", condition=benefit.get("condition")))
        if role == "slot_permission":
            terms = dict(benefit, cast_rank=limit["cast_rank"], duration=event.get("duration"))
        return (receipt["target"] == event["target"] and receipt["field"] == DESCRIPTION
                and receipt["timing"].get("earliest_level") == event["level"]
                and receipt["role"] == ("offer" if offered else "automatic")
                and benefit.get("kind") == expected and rank == listed and benefit.get(property) == limit
                and (event.get("recipient") is None or recipient(benefit) == event["recipient"])
                and all(event.get(field) is None or event[field] == terms.get(field)
                        for field in ("cast_rank", "origin", "duration"))
                and (not event.get("prior") or receipt.get("condition") == event["prior"]))
    if kind in ("focus", "mystery_focus", "apparition_focus"):
        rank = dict(kind="exact", rank=event["listed"]) if event["listed"] else dict(kind="cantrip")
        return (receipt["target"] == event["target"] and receipt["field"] == DESCRIPTION
                and receipt["timing"].get("earliest_level") == event["level"]
                and receipt["role"] == ("conditional" if event["role"] in ("advanced_school", "advanced_revelation", "greater_revelation") else "automatic") and benefit.get("kind") == "focus"
                and benefit.get("rank") == rank and benefit.get("role") == dict(kind=event["role"]))
    if kind in ("mystery_repertoire", "apparition_repertoire", "muse_repertoire"):
        role = {"mystery_repertoire": "mystery_gift", "apparition_repertoire": "attuned_signature",
                "muse_repertoire": "muse"}[kind]
        listed = dict(kind="exact", rank=event["listed"]) if event["listed"] else dict(kind="cantrip")
        return (receipt["target"] == event["target"] and receipt["field"] == DESCRIPTION
                and receipt["timing"].get("earliest_level") == event["level"]
                and receipt["role"] == "automatic" and benefit.get("kind") == "repertoire_entry"
                and benefit.get("listed_rank") == listed and benefit.get("grant") == dict(kind=role)
                and (kind != "apparition_repertoire" or benefit.get("trigger") == dict(kind="attunement")))
    if kind == "book":
        rank = dict(kind="exact", rank=event["listed"]) if event["listed"] else dict(kind="cantrip")
        return (receipt["target"] == event["target"] and receipt["field"] == DESCRIPTION
                and receipt["timing"] == dict(trigger="level" if event["level"] > 1 else "acquisition",
                                             earliest_level=event["level"])
                and receipt["role"] == "offer" and benefit.get("kind") == "curriculum"
                and benefit.get("rank") == rank and benefit.get("tradition") == "arcane"
                and receipt.get("picks") == event["picks"] and receipt.get("distinct") is True)
    category = "devotion" if kind == "devotion_choice" else kind
    offered = kind in ("cleric_list", "devotion_choice") or "producer" in event
    if "producer" in event:
        guard = None
        if event.get("exclude"):
            earlier = dict(kind="prior_selection", providers=[event["producer"]],
                           flag="dedicationCantrip", value=event["exclude"])
            guard = dict(kind="not", value=dict(kind="test", value=earlier))
        if receipt["condition"] != guard:
            return False
    elif kind in ("psi_cantrip", "repertoire") and not psychic_guard(receipt["condition"]):
        return False
    if kind == "devotion_choice":
        font = {"spells-srd:zNN9212H2FGfM7VS": "heal", "spells-srd:jFmWSIpJGGebim6y": "harm"}
        required = font.get(event["target"])
        if benefit.get("requires_font") != required or event["requires_font"] != required:
            return False
    return (receipt["target"] == event["target"] and receipt["producer"] == event.get("producer")
            and receipt["scope"] == event.get("scope") and benefit.get("kind") == category
            and receipt["role"] == ("offer" if offered else "automatic")
            and ("role" not in event or event["role"] == benefit.get("role"))
            and ("rank" not in event or event["rank"] == benefit.get("rank"))
            and ("level" not in event or event["level"] == receipt["timing"]["earliest_level"]))


def reconcile(owner, events, receipts, ranks, structured, issues):
    matched = set()
    for event in events:
        target = event["target"]
        if target is None and event["proposed"] != "cleric_list":
            event.update(review="reviewed", disposition=event["proposed"])
            continue
        event["structured_overlap"] = [s["field"] for s in structured if s["target"] == target]
        matches = [i for i, row in enumerate(receipts) if compatible(event, row)]
        if not target or target not in ranks:
            event.update(review="unresolved", disposition="unresolved")
        elif len(matches) == 1 and matches[0] not in matched:
            matched.add(matches[0])
            disposition = {"cleric_list": "list_access", "book": "curriculum_option"}.get(
                event["proposed"], "supported_grant")
            event.update(review="reviewed", disposition=disposition)
        else:
            event.update(review="receipt_mismatch", disposition="unresolved")
        if event["disposition"] == "unresolved":
            issues.append([owner, event["field"], target, event["review"]])
        if "rank" in event:
            event["base_rank"] = ranks.get(target)
    for i, receipt in enumerate(receipts):
        if i not in matched and receipt["role"] != "display_only":
            issues.append([owner, receipt["field"], receipt["target"], "unexpected_receipt"])


def check_spell_dependencies(owner, pools, issues):
    """Reviewed examples whose ordinary rank/count checks cannot detect a lost guard."""
    base = "feats-srd:YtfmSKoUFjnqEH0T"
    greater = "feats-srd:cIClNoUqtX2SGWfz"
    acumen = "feats-srd:KgiYiDz1lWoBMRlF"
    book = "feats-srd:4HZTLPKPteEFsa7n"
    keep = "feats-srd:yaxf1Tpk5iwPCSpW"
    expand = "feats-srd:L5n4PvQYhpl2WM9e"
    tinkerer = "feats-srd:UyMQ1X8KLSZvm7AT"
    swap = "feats-srd:vuApM8xHOZs4o6oS"
    paragon = {"feats-srd:PF8qHT4zd0loLQeJ", "feats-srd:4EgueMqUm0ebKV4J"}
    if owner not in {base, greater, acumen, book, keep, expand, tinkerer, swap, *paragon}:
        return
    seen = Counter()
    for row in pools:
        grant = row["grant"]
        rule = grant.get("effect", {}).get("rule", {})
        change = rule.get("operation", {}).get("kind")
        tradition = grant.get("tradition")
        guard = row.get("condition") or {}
        check = guard.get("value") if guard.get("kind") == "test" else {}
        if owner in {base, greater, acumen} and change == "choose_innate":
            seen[tradition] += 1
            if owner == base:
                valid = check.get("test", {}).get("restriction") == dict(
                    text=f"If this selection uses the {tradition} tradition.")
            else:
                witnesses = check.get("providers", [])
                # Independent pin witnesses. Counts alone allow an unrelated grant
                # to be substituted for an eligible earlier ancestry feat.
                elf = {"arcane": ["Pat4H0VbmApblZxc"], "divine": ["8aRa9VHoDKl9B1Z1"],
                       "occult": ["G8WgbujrrnMQUQ8E", "LRBzEzpS19z3Eghd"],
                       "primal": ["3NZSRyoulnzsi3sn", "af2fSePLvqMNNp0r", "c3FOqUTK6VJyuCzR",
                                  "va2ftf1UpJ01LXVD", "yMfZulJcoSomQ6dO"]}
                valid = (check.get("kind") == "prior_selection" and check.get("value") == tradition
                         and check.get("flag") == "innate-tradition" and
                         witnesses == ([base] if owner == greater else
                                       ["feats-srd:" + k for k in elf.get(tradition, [])]))
        elif owner in paragon:
            seen["extra_use"] += 1
            feat = dict(kind="test", value=dict(kind="option", family="feat", value="dracomancer", producer=None))
            # Legacy selects just one held upgrade. The remaster applies every held upgrade.
            if owner == "feats-srd:4EgueMqUm0ebKV4J":
                pick = dict(kind="test", value=dict(kind="prior_selection", providers=[owner],
                                                    flag="dragonbloodParagon", value="dracomancer"))
                valid = guard == dict(kind="all", value=[feat, pick])
            else:
                valid = guard == feat
        elif owner == book and change in ("choose_repertoire", "signature"):
            seen[change] += 1
            added = change == "choose_repertoire"
            amount = dict(kind="choose", minimum=1, maximum=1, distinct=True) if added else dict(kind="within", count=1)
            valid = (rule["operation"]["pool"] == "spellbook" and rule["operation"]["amount"] == amount
                     and rule["operation"]["limit"] == (dict(kind="missing_version") if added else "known_version")
                     and rule["duration"]["kind"] == "until_preparation")
        elif owner == expand and change == "learn_permission":
            skill = {"arcane": "Arcana", "divine": "Religion", "primal": "Nature"}[tradition]
            valid = guard == dict(kind="all", value=[
                dict(kind="test", value=dict(kind="prior_rank", subject=dict(kind="skill", name=skill),
                                             comparison="at_least", rank=dict(kind="ranked", rank="trained"))),
                dict(kind="test", value=dict(kind="option", family="feat", value="esoteric-polymath", producer=None)),
            ])
        elif owner in {keep, expand, swap}:
            seen["modifier"] += 1
            valid = (check.get("providers") == [tinkerer if owner == swap else book]
                     and check.get("flag") == "spell-choice"
                     and check.get("value") == ("a-cantrip" if owner == swap else "a-daily-spell")
                     and rule["duration"]["kind"] ==
                     ("until_preparation" if owner == expand else "lasting")
                     and (owner == swap or rule["operation"]["limit"]["kind"] ==
                          ("cannot_retain" if owner == expand else "retain_same_tradition")))
        elif owner == tinkerer:
            seen[tradition] += 1
            valid = (change == "choose_casting" and rule["operation"]["uses"]["kind"] == "at_will"
                     and check.get("test", {}).get("restriction") ==
                     dict(text=f"If this selection uses the {tradition} tradition.")
                     and rule["duration"] == dict(kind="item", condition="wayfinder"))
        else:
            continue
        if not valid:
            issues.append([owner, "wrong_spell_dependency", change, tradition])
    expected = {base: dict(divine=3, occult=3), greater: dict(divine=3, occult=3),
                **{key: dict(extra_use=1) for key in paragon},
                **{key: dict(modifier=1) for key in (keep, expand, swap)},
                book: dict(choose_repertoire=1, signature=1), acumen: dict(arcane=1, divine=1, occult=1, primal=1)}
    if seen != expected.get(acumen if owner == tinkerer else owner, {}):
        issues.append([owner, "wrong_choice_branches", dict(seen)])


def check_effects(owner, markup, declaration, pools, totals, issues):
    """Check operative pin cases independently before comparing explicit terms."""
    if owner.startswith("feats-srd:"):
        check_spell_dependencies(owner, pools, issues)
    grants = [row["grant"] for row in pools]
    conditions = [row.get("condition") for row in pools]
    if (owner.startswith("feats-srd:") and re.search(r"\bRefocus\b", markup, re.I)
            and re.search(r"regain all your focus points|completely refill your focus pool", markup, re.I)):
        totals["full_refocus"] += 1
        focused = [g["effect"]["rule"] for g in grants
                   if g.get("effect", {}).get("rule", {}).get("operation", {}).get("kind") == "refill_pool"]
        limit = "refocus_with_bond" if "bonded item is in your possession" in markup else "refocus"
        if (len(focused) != 1 or focused[0].get("trigger") != dict(kind="recovery")
                or focused[0].get("operation") != dict(kind="refill_pool", method=limit)):
            issues.append([owner, "wrong_refocus_benefit"])
    if owner == "feats-srd:DBWfPOYZaupwo3rz":
        expected = {"arcane", "divine", "occult", "primal"}
        branches, consequences, parts = [], [], set()
        for row in pools:
            grant = row["grant"]
            parts.add(row["address"][0])
            effect = grant["effect"]
            if effect.get("kind") != "adaptation":
                break
            operation = effect["effect"]["kind"]
            if operation == "choose_cantrip_or_first_from_prior":
                guard = dict(kind="prior_selection", providers=["feats-srd:X9tKWtQrAcmn26Nv"],
                             flag="alternate-tradition", value=grant["tradition"])
                if (grant["level"] is None and row.get("condition") == dict(kind="test", value=guard)
                        and row["timing"] == dict(trigger="acquisition", earliest_level=5)):
                    branches.append(grant["tradition"])
            else:
                consequences.append((operation, grant.get("mode")))
        if (declaration.get("adapted_from") != "feats-srd:X9tKWtQrAcmn26Nv"
                or len(parts) != 1 or len(pools) != 7 or set(branches) != expected
                or Counter(consequences) != Counter([
                    ("prepare_as_class", "prepared"), ("replace_same_rank", "repertoire"),
                    ("forbid_heightening_and_signature_at_first_rank", None)])):
            issues.append([owner, "wrong_adapted_spell_choice"])
    if focus := declaration.get("focus_pool"):
        expected = {
            "start": ("first_focus", dict(kind="start_pool", count=1, maximum=3)),
            "increase": ("acquisition", dict(kind="increase_pool", count=1, maximum=3)),
            "refocus": ("recovery", dict(kind="refill_pool", method="refocus")),
        }
        trigger, operation = expected[focus]
        kinds = {op["kind"] for _, op in expected.values()}
        actual = [g["effect"]["rule"] for g in grants
                  if g.get("effect", {}).get("rule", {}).get("operation", {}).get("kind") in kinds]
        if len(actual) != 1 or (actual[0]["trigger"], actual[0]["operation"]) != (dict(kind=trigger), operation):
            issues.append([owner, "wrong_focus_pool", focus])
    # Explicit terms check loss or alteration in the projection. Only the independent
    # pin controls above and in acceptance can detect missing declarations.
    for term in declaration.get("effects", []):
        if term["operation"]["kind"] == "unresolved":
            continue
        fields = {k: v for k, v in term.items() if k not in ("level", "text", "mode", "enhancement", "member", "trained", "operation")}
        matches = [i for i, g in enumerate(grants)
                   if g.get("level") == term.get("level")
                   and ("mode" not in term or g.get("mode") == term["mode"])
                   and (not term.get("enhancement") or
                        (conditions[i] or {}).get("value", {}).get("family") == "enhancement"
                        and conditions[i]["value"].get("label_token") == term["enhancement"])
                   and g.get("affected_spell") == (declaration["spells"][term["member"]-1]
                                                   if "member" in term else None)
                   and g.get("written") == term["text"]
                   and all(g.get("effect", {}).get("rule", {}).get(k) == v for k, v in fields.items())
                   and all(g["effect"].get("rule", {}).get("operation", {}).get(k) == v
                           for k, v in term["operation"].items())]
        if not matches:
            issues.append([owner, "missing_or_changed_effect", term])
        else:
            grants.pop(matches[0])
            conditions.pop(matches[0])


def check_controls(report):
    """Pinned public examples independent of TOML positions and semantic tags."""
    records = report["records"]
    problems = []
    # Acquisition level is only an earliest level for triggered benefits.
    for owner, event, effects in [
        ("feats-srd:bEdFgywri7fABhBT", dict(kind="absorb_spell"), {"casting", "substitution"}),
        ("feats-srd:S3hN7qK7aiCDTrpM", dict(kind="absorb_spell"), {"extend_casting", "substitution"}),
        ("feats-srd:vsSbYfsRTHveef24", dict(kind="psychic_duel_start"), {"cast_choice"}),
        ("feats-srd:6rGdm00nWbS267LF", dict(kind="domain_claim", maximum=4), {"prior_focus"}),
    ]:
        seen = []
        for row in records.get(owner, {}).get("symbolic", []):
            grant = row["grant"]
            rule = grant.get("effect", {}).get("rule", {})
            change = rule.get("operation", {}).get("kind")
            if change not in effects:
                continue
            seen.append(change)
            if rule.get("trigger") != event or row["timing"]["trigger"] != "event":
                problems.append([owner, "wrong_spell_event", change])
            if event["kind"] == "absorb_spell":
                extended = owner == "feats-srd:S3hN7qK7aiCDTrpM"
                mode = "prepared" if change == "substitution" else "repertoire"
                if (grant.get("mode") != mode or rule.get("duration") != dict(kind="minutes", minutes=10)
                        or extended and ((rule["operation"].get("count") if change == "extend_casting" else rule["operation"]["amount"].get("count")) != 3
                                         or rule.get("operation", {}).get("limit") != dict(kind="optional_extension", minutes=60, reuse_minutes=60))):
                    problems.append([owner, "wrong_absorption", change])
        if sorted(seen) != sorted(effects):
            problems.append([owner, "wrong_triggered_effects", seen])
    if report["controls"].get("full_refocus") != 14:
        problems.append(["full_refocus", report["controls"].get("full_refocus")])
    equipment = [r for k, r in records.items() if k.startswith("equipment-srd:") and r["receipts"]]
    if len(equipment) != 57 or sum(len(r["receipts"]) for r in equipment) != 86:
        problems.append(["named_equipment", len(equipment), sum(len(r["receipts"]) for r in equipment)])
    for owner, count, expected in [
        ("feats-srd:XhblStN7dwnWKmrO", 9, dict(learned_rank=dict(kind="blood_magic", base=3, surging=4, exultant=7),
                                              trigger=dict(kind="after_harvest_blood", per_hour=1),
                                              kind="repertoire_entry", grant=dict(kind="temporary_repertoire"))),
        ("equipment-srd:1bippAJ938UHQQQV", 5, dict(kind="prepare", permission=dict(kind="item", condition="worn_or_bonded",
                                                  cast_rank=dict(kind="half_level_up")))),
        ("equipment-srd:dP5OmTGy0NJl4a1D", 5, dict(kind="free_learning", condition="consultation")),
        ("feats-srd:blMeVamjGz4ODWxq", 1, dict(origin=dict(kind="innate", tradition="arcane"),
                                              kind="innate", uses=dict(kind="at_will"), duration=dict(kind="lasting"),
                                              cast_rank=dict(kind="arcana", base=1, master=3, legendary=4))),
        ("feats-srd:C2PmqTxQgWGTHluf", 2, dict(origin=dict(kind="innate", tradition="arcane"),
                                              kind="innate", uses=dict(kind="once_per_day_each"),
                                              cast_rank=dict(kind="exact", rank=2))),
    ]:
        receipts = records.get(owner, {}).get("receipts", [])
        if len(receipts) != count or any(
            terms.get(field) != value
            for r in receipts
            for benefit in [r["benefit"] or {}]
            for terms in [benefit]
            for field, value in expected.items()
        ):
            problems.append([owner, "wrong_spell_terms"])
    # The familiar's GrantItem is display evidence. Only its qualified
    # casting benefit is operative. Ritual GrantItems are direct receipts.
    for owner, spell, level, kind in [
        ("familiar-abilities:mKmBgQmPmiLOlEvw", "41TZEjhO6D1nWw2X", 8, "cast"),
        ("familiar-abilities:ReIgBsaM95BTvHpN", "rfZpqmj0AIIdkVIs", None, "cast"),
        ("feats-srd:IsQEDgcyM10kyHTq", "B4dDkYsHFo1H0CIF", 13, "ritual"),
        ("feats-srd:RDVkxam8T6khP1XX", "c3b6LdLlQDPngNIb", 2, "ritual"),
    ]:
        receipts = records.get(owner, {}).get("receipts", [])
        fixed = [r for r in receipts if r["role"] != "display_only"]
        if (len(fixed) != 1 or fixed[0]["target"] != "spells-srd:" + spell
                or fixed[0]["timing"] != dict(trigger="acquisition", earliest_level=level)
                or fixed[0]["role"] != "automatic" or fixed[0]["lane"] != "fixed"
                or (fixed[0]["benefit"] or {}).get("kind") != kind):
            problems.append([owner, "wrong_operative_receipt"])
        elif owner == "familiar-abilities:ReIgBsaM95BTvHpN":
            benefit = fixed[0]["benefit"]
            if (benefit["recipient"] != "familiar" or benefit["cast_rank"] != dict(kind="highest", offset=2)
                    or benefit["uses"] != dict(kind="daily_one_action_on_owner")
                    or not fixed[0]["condition"] or len(receipts) != 2):
                problems.append([owner, "wrong_familiar_cast"])
    return problems


def snapshot(db, root, catalog, terms=None):
    row = db.execute("SELECT context_json FROM artifact_context WHERE singleton=1").fetchone()
    if not row:
        raise ValueError("No reference publication available for this workspace")
    context = json.loads(row[0])
    source = context.get("source_revision") or context["source_fingerprint"]
    totals = Counter()
    strings = localization(root)
    printed = {}
    scanned = Counter()
    counts = Counter()
    index = defaultdict(set)
    literal_names = defaultdict(set)
    familiar_spells = set()
    rituals = set()
    ranks, owners, records = {}, {}, {}
    issues = []
    paths = set()
    for key, meta, data in admitted(db, root):
        paths.add(meta["path"])
        scanned[meta["kind"]] += 1
        if meta["kind"] == "spell":
            index[key.split(":")[1]].add(key)
            index[meta["name"]].add(key)
            literal_names[meta["name"].casefold()].add(key)
            system = data["system"]
            if isinstance(system.get("ritual"), dict):
                rituals.add(key)
            if (system["level"]["value"] in (1, 2)
                    and system["traits"]["rarity"] == "common"
                    and "focus" not in system["traits"]["value"]
                    and re.search(r"\bfamiliar\b", system["target"]["value"], re.IGNORECASE)):
                familiar_spells.add(key)
            ranks[key] = system["level"]["value"]
            printed[key] = 0 if "cantrip" in system.get("traits", {}).get("value", []) else ranks[key]
        owners[key] = meta, data
    if (root / "packs/pf2e").is_dir():
        raw = {str(path.relative_to(root)) for path in (root / "packs/pf2e").rglob("*.json")
               if path.name != "_folders.json"}
        if raw != paths:
            issues.append(["root_coverage", sorted(raw - paths), sorted(paths - raw)])
    controls = {key: scan(doc, strings, index, totals) for key, (_, doc) in owners.items()}
    check_references(db, controls, index, totals, issues)
    domains = domain_events(owners, index, ranks, issues)
    sources = source_terms(owners, terms or {}, index, printed, issues)
    receipts, pools, lists = published(db)
    minds = conscious_minds(owners, index, issues)
    for owner in sorted(set(catalog).union(receipts, OPEN, BOUNDARIES, PROVIDERS).difference(owners)):
        issues.append([owner, "missing_owner"])
    for key, (meta, data) in owners.items():
        system = data.get("system") or {}
        review = catalog.get(key)
        leads, structured = controls[key]
        if review and sha256(system["description"]["value"].encode()).hexdigest() != review["description"]:
            issues.append([key, DESCRIPTION, "changed_reviewed_wording"])
            review = None
        if key in minds:
            if not review or review["kind"] != "mind":
                issues.append([key, "missing_mind_review"])
            review = dict(kind="mind", roster=minds[key])
        elif review and review["kind"] == "mind":
            issues.append([key, "missing_mind_source"])
            review = None
        events = list(expected(key, review, minds, system, index, sources))
        if key == ORDER_MAGIC:
            events.extend(order_events(owners, index, issues))
        declaration = sources.get(key, {})
        check_effects(key, system.get("description", {}).get("value", ""), declaration, pools[key], totals, issues)
        if declaration.get("kind") == "domain":
            allowed = set(declaration.get("domains", []))
            if declaration.get("mystery_domains"):
                allowed = {slug for r in sources.values() if r["kind"] == "mystery"
                           for slug in r["domains"]}
            limit = declaration["domain_limit"]["kind"]
            events.extend(dict(row, level=declaration["threshold"],
                               class_name=declaration.get("class_name"),
                               restriction=declaration.get("requirement")) for row in domains[limit]
                          if not allowed or row["conditions"] in allowed)
        if not (leads or events or review or declaration or structured or receipts[key] or pools[key]):
            continue
        # Pirate’s Pet names Phase Familiar and restricts the ordinary alternatives
        # by target, rank and rarity. Resolve the latter independently of its roster.
        pet_choices = {target for target, role in zip(declaration.get("spells", []), declaration.get("roles", []))
                       if role["kind"] == "pet_spell" and not role["hourly"]}
        if pet_choices and pet_choices != familiar_spells:
            issues.append([key, "familiar_target_pool", sorted(pet_choices ^ familiar_spells)])
        for event in events:
            if event["target"] in pet_choices:
                continue
            if event["proposed"] == "learn_ritual" and (
                event["target"] not in rituals or event["level"] != system.get("level", {}).get("value")
            ):
                issues.append([key, event["target"], "wrong_ritual_or_level"])
            if event["proposed"] == "cleric_list":
                continue
            if name := declaration.get("written_names", {}).get(event["target"]):
                text = unescape(re.sub(r"<[^>]+>", "", system["description"]["value"]))
                if roster := declaration.get("journal_branch"):
                    meta_j, journal = owners["journals:vx5FGEG34AxI2dow"]
                    if sha256((root / meta_j["path"]).read_bytes()).hexdigest() != roster["digest"]:
                        issues.append([key, "changed_journal"])
                    page = next(page for page in journal["pages"] if page["_id"] == roster["page"])
                    prompt = next(rule for rule in owners[roster["producer"]][1]["system"]["rules"]
                                  if rule.get("flag") == declaration["branch"])
                    choices = {c["value"]["option"]: c["value"]["label"] for c in prompt["choices"]}
                    flag = declaration["branches"][declaration["spells"].index(event["target"])]
                    sections = {re.sub("<[^>]+>", "", s.split("</h3>")[0]): s.split("<h2>")[0]
                                for s in page["text"]["content"].split("<h3>")[1:]}
                    text = sections[choices[flag]]
                    links = [resolve(link, index) for link in LINK.findall(text)]
                    column = 0 if event["proposed"] == "named_fervor" else 1
                    if len(links) != 2 or links[column] != event["target"]:
                        issues.append([key, flag, "wrong_journal_column"])
                if name.casefold() not in text.casefold() or literal_names.get(name.casefold()) != {event["target"]}:
                    issues.append([key, event["target"], "wrong_literal_name"])
            elif event["target"] and not {"producer", "journal", "roster"}.intersection(event) and not any(
                row["field"] == event["field"] and row["target"] == event["target"] for row in leads
            ):
                issues.append([key, event["target"], "missing_written_reference"])
        reconcile(key, events, receipts[key], ranks, structured, issues)
        for lead in leads:
            lead["structured_overlap"] = [item["field"] for item in structured
                                          if lead["target"] and item["target"] == lead["target"]]
            if key in BOUNDARIES and lead["field"] == DESCRIPTION:
                lead.update(review="reviewed", disposition="symbolic", conditions=BOUNDARIES[key])
                continue
            if not lead["target"] or lead["field"] != DESCRIPTION or lead["proposed"] in ("example", "unresolved"):
                continue
            for event in events:
                if event["target"] != lead["target"]:
                    continue
                # The font prompt qualifies the two local spell links. Other
                # producers supply the spell through a separate source.
                if "producer" in event and not (event["proposed"] == "font_preparation"
                                                and event["field"] == lead["field"]):
                    continue
                lead.update(review=event["review"], disposition=event["disposition"])
                if "conditions" in event:
                    lead["conditions"] = event["conditions"]
                break
        counts.update(event.get("scope", event["proposed"]) for event in events)
        records[key] = dict(**meta, declaration=review and review["kind"], leads=leads,
                            terms=declaration.get("kind"), path_rule=declaration.get("path"),
                            unresolved=declaration.get("unresolved"),
                            structured=structured, reviewed=events, receipts=receipts[key],
                            symbolic=pools[key])
    dispositions = Counter(lead["disposition"] for record in records.values() for lead in record["leads"])
    return dict(format=2, source=source, scanned=scanned, controls=totals, counts=counts, dispositions=dispositions, records=records,
                spell_lists=lists, issues=issues)


def check_tiers(records):
    """Compare each guarded schedule with its own supplier and linked page."""
    milestones = {"basic": [(1, None), (2, 6), (3, 8)],
                  "expert": [(4, None), (5, 14), (6, 16)],
                  "master": [(7, None), (8, 20)]}
    tier_counts = Counter()
    linked = 0
    problems = []

    def published_effects(provider):
        for item in records.get(provider, {}).get("symbolic", []):
            grant = item["grant"]
            if "effect" in grant:
                yield grant["effect"]["kind"], grant, item["condition"]

    for owner, source in records.items():
        path = source.get("path_rule") or {}
        phase = path.get("phase")
        if phase not in milestones:
            continue
        tier_counts[phase] += 1
        linked += path.get("linked", True)
        slots = [(grant, guard) for role, grant, guard in published_effects(owner) if role == "spell_slot"]
        entry = records[path["entry"]]["path_rule"]
        traditions = entry["traditions"]
        if Counter((g["tradition"], g["effect"]["rank"], g["level"]) for g, _ in slots) != Counter(
                (t, rank, level) for t in traditions for rank, level in milestones[phase]):
            problems.append([owner, "tier_schedule"])
        for grant, guard in slots:
            if not grant["archetype"] or grant["effect"]["count"] != 1 or (
                    path and (grant["archetype"] != path["entry"] or grant["mode"] != ("repertoire" if entry["track"] == "repertoire" else "prepared"))):
                problems.append([owner, "wrong_slot_owner"])
            if bool(grant["journal"]) != path.get("linked", True):
                problems.append([owner, "schedule_evidence"])
            if len(traditions) > 1 and not guard:
                problems.append([owner, "missing_tradition_guard"])
            supplier = path.get("supplier")
            if not supplier:
                continue
            producers = [row for kind, row, condition in published_effects(supplier)
                         if kind == "rank_additions" and condition == guard and
                         row["effect"]["study"].get("store", row["effect"]["study"]["kind"])
                         == ({"book": "spellbook"}.get(entry["track"], entry["track"])) and
                         all(grant[k] == row[k] for k in ("archetype", "mode", "tradition"))]
            if len(producers) != 1:
                problems.append([owner, "slot_supplier", supplier, len(producers)])
    if tier_counts != {phase: 23 for phase in milestones} or linked != 59:
        problems.append(["tier_coverage", tier_counts, linked])
    return problems


def acceptance(report):
    """Independent release examples. A new pin can still be inventoried before review."""
    records = report["records"]
    problems = []
    rows = [(key, item) for key, record in records.items() for item in record["reviewed"]]
    if len({key for key, item in rows if item["proposed"] == "book"}) != 31:
        problems.append(["curriculum_owners"])
    counts = Counter()
    routes = defaultdict(set)
    for key, item in rows:
        if item["target"]:
            routes[key].add(item["target"])
        if item["proposed"] == "cleric_list":
            counts["lists"] += 1
            if item["rank"] != item["base_rank"]:
                counts["list_differences"] += 1
        elif key in PROVIDERS:
            counts[key] += 1
        elif item["proposed"] in ("psi_cantrip", "repertoire"):
            counts[item["proposed"]] += 1
    named = Counter(item["proposed"] for _, item in rows if item["proposed"] in
                    ("book", "muse_repertoire", "focus", "named_new_rituals"))
    if named != {"book": 550, "muse_repertoire": 6, "focus": 48, "named_new_rituals": 5}:
        problems.append(["spell_sources", dict(named)])
    rituals = [item for _, item in rows if item["proposed"] == "learn_ritual"]
    if (len(rituals) != 16 or len({key for key, item in rows if item["proposed"] == "learn_ritual"}) != 14
            or sum(bool(item["structured_overlap"]) for item in rituals) != 4):
        problems.append(["ritual_coverage", len(rituals)])
    for role, total in {"mystery_focus": 33, "mystery_repertoire": 44,
                        "apparition_focus": 14, "apparition_repertoire": 140}.items():
        if report["counts"].get(role) != total:
            problems.append([role, report["counts"].get(role), total])
    expected_counts = {"lists": 1478, "list_differences": 12, "psi_cantrip": 30, "repertoire": 54,
                       DEDICATION: 12, DEVELOPMENT: 18, PARALLEL: 18}
    if counts != expected_counts:
        problems.append(["review_counts", counts, expected_counts])
    if sum(report["scanned"].values()) != 30417:
        problems.append(["root_count", sum(report["scanned"].values())])
    if report["scanned"].get("class") != 29:
        problems.append(["class_count", report["scanned"].get("class")])
    orders = {item["target"]: item["roster"] for owner, item in rows if owner == ORDER_MAGIC
              and item["proposed"] == "order_magic"}
    if (len(orders) != 8 or sum(map(len, orders.values())) != 9
            or orders.get("spells-srd:ho1jSoYKrHUNnM90") != ["classfeatures:acqqlYmti8D9QJi0"]
            or records.get(ORDER_EXPLORER, {}).get("receipts")):
        problems.append([ORDER_MAGIC, "order_coverage"])
    for owner in BOUNDARIES:
        record = records.get(owner, {})
        if not record.get("leads") or any(row["role"] != "display_only" for row in record["receipts"]):
            problems.append([owner, "excluded_recipient"])
    for owner, targets in {
        HARROWER: ["ofAQyLtLEGnOIs3N"],
        "feats-srd:FXxVmdv9BRwkbgdU": ["XkDCzMIyc0YOjw05", "ZhJ8d9Uk4lwIx86b"],
        "feats-srd:G96zcEKvxtWLn701": ["gsYEuWv04XTDxe91", "7DN13ILADW2N9Z1t"],
        "feats-srd:vxHNj5PuYIdR5fEa": ["4ddJSjC9Zz5DX0oG", "gwOYh5zMVZB0HNcT", "2jB9eyX7YekwoCvA"],
        "backgrounds:90vPOBrSXY27k0bL": ["kcelf6IHl3L9VXXg"],
        "backgrounds:5lcDlcXKD8eji6n3": ["41TZEjhO6D1nWw2X"],
        "feats-srd:0UhGmal2reVQVhpQ": ["BBvV7qoXGdw09q1C", "qvwIwJ9QBihy8R0t",
                                       "YIMampGpij4Y30yE", "9F4qWQ1ITWFSNDiz"],
        # The other written references are an atonement ritual and a counterexample.
        "feats-srd:63L2iSAxkHyq6qEt": ["4bFxUA59xeq6Snhw"],
        "feats-srd:ncrNQcwm4gOQRAA3": ["SE0fbgBj7atuukdv"],
        "feats-srd:eBdajOzs8kiJDic2": ["zNN9212H2FGfM7VS"],
        "classfeatures:Q1VfQZp49hkhY0HY": ["ZL97DcoJ8us6EwAF", "zNN9212H2FGfM7VS", "jFmWSIpJGGebim6y"],
        "feats-srd:blMeVamjGz4ODWxq": ["gpzpAAAJ1Lza2JVl"],
    }.items():
        if routes[owner] != {"spells-srd:" + target for target in targets}:
            problems.append([owner, "reviewed_target_set"])
    ritual = records.get(HARROWER, {}).get("reviewed", [])
    if len(ritual) != 1 or ritual[0].get("structured_overlap") != ["/system/rules/1/uuid"]:
        problems.append([HARROWER, "literal_and_written_overlap"])
    standards = {"spells-srd:0zU8CPejjQFnhZFI", "spells-srd:TVKNbcgTee19PXZR"}
    surface = {"spells-srd:sUr5KCpeE6AXfvPp"}
    for owner in PROVIDERS:
        dream = {item["target"] for key, item in rows if key == owner and item["producer"] == DREAM}
        if dream != (standards if owner == DEDICATION else standards | surface):
            problems.append([owner, "dream_choices"])
    for owner, target, rank, base in [
        ("deities:BNycwu3I21dTh4D9", "spells-srd:sxQZ6yqTn0czJxVd", 3, 3),
        ("deities:7zyxg8TlXCDzHGMf", "spells-srd:PngDCmU0MXZkbu0v", 7, 9),
        ("deities:HtRxo4J3elFteIqu", "spells-srd:5BbU1V6wGSGbrmRD", 5, 6),
    ]:
        if not any(key == owner and item["target"] == target
                   and item.get("rank") == rank and item.get("base_rank") == base
                   for key, item in rows):
            problems.append([owner, "list_rank"])
    pools = records.get(EXPANSION, {}).get("symbolic", [])
    if not expansion_branches(pools):
        problems.append([EXPANSION, "cantrip_expansion_branches"])
    for owner, declaration in records.items():
        if declaration["terms"] != "arcane_cantrip":
            continue
        pools = records.get(owner, {}).get("symbolic", [])
        rule = pools[0]["grant"]["effect"].get("rule", {}) if len(pools) == 1 else {}
        if (rule.get("origin") != dict(kind="innate", tradition="arcane")
                or rule.get("operation", {}).get("kind") != "choose_innate"
                or rule["operation"].get("count") != 1
                or rule.get("operation", {}).get("learned_rank") != dict(kind="cantrip")
                or rule.get("operation", {}).get("cast_rank") != dict(kind="half_level_up")
                or rule.get("operation", {}).get("uses") != dict(kind="at_will")):
            problems.append([owner, "innate_at_will"])
    problems.extend(check_controls(report))
    problems.extend(check_tiers(records))
    problems.extend(check_spell_lists(report["spell_lists"], records))
    return problems


def check_spell_lists(lists, records):
    """Reconcile base lists, feature binding and activation separately from named spells."""
    fixed = {"animist": "divine", "bard": "occult", "cleric": "divine", "druid": "primal",
             "magus": "arcane", "necromancer": "occult", "oracle": "divine", "psychic": "occult",
             "wizard": "arcane"}
    variable = {"sorcerer": "bloodline", "summoner": "eidolon", "witch": "patron"}
    problems = []
    actual = {key: [row for row in record["symbolic"] if row["grant"].get("target", {}).get("kind") == "spell_list"]
              for key, record in records.items()}
    actual = {key: rows for key, rows in actual.items() if rows}
    if set(lists) != set(fixed) | set(variable):
        problems.append(["unexpected_casting_classes", sorted(lists)])
    for slug in fixed | variable:
        source = variable.get(slug)
        expected = {"Choice": source} if source else {"Fixed": fixed[slug].title()}
        schedule = lists.get(slug, {})
        feature = schedule.get("feature")
        if schedule.get("access") != expected or not feature:
            problems.append([slug, "spell_lists"])
        rows = actual.pop(feature, [])
        traditions = ["arcane", "divine", "occult", "primal"] if source else [fixed[slug]]
        if sorted(row["grant"]["target"]["tradition"] for row in rows) != traditions:
            problems.append([slug, feature, "spell_list_targets"])
        for row in rows:
            tradition = row["grant"]["target"]["tradition"]
            test = {"class_tradition": {"source": source, "tradition": tradition}}
            guard = {"kind": "test", "value": {"kind": "capability", "test": test}} if source else None
            if (row["condition"] != guard or row["grant"]["operation"] != {"kind": "grant"}
                    or row["timing"] != {"trigger": "acquisition", "earliest_level": 1}):
                problems.append([slug, feature, tradition, "spell_list_grant"])
    for key in actual:
        problems.append([key, "unexpected_spell_list"])
    return problems


def occurrences(records, kind):
    """A multiset preserves repeated grants to the same target from the same field."""
    result = defaultdict(Counter)
    for owner, record in records.items():
        for row in record[kind]:
            if kind == "leads":
                address = (owner, row["field"], row["paragraph"], row["occurrence"],
                           row["digest"], row["target"], tuple(row["signals"]))
                detail = row["disposition"]
            else:
                address = (owner, row["field"], row["target"], row["role"], row["lane"],
                           row["timing"]["trigger"], recipient(row.get("benefit") or {}))
                detail = json.dumps({k: v for k, v in row.items() if k not in ("address", "occurrence")}, sort_keys=True)
            result[address][detail] += 1
    return result


def compare_occurrences(left, right, kind):
    old, new = occurrences(left, kind), occurrences(right, kind)
    counts = Counter(unchanged=0, changed=0, removed=0, added=0)
    for address in old.keys() | new.keys():
        a, b = old[address], new[address]
        same = sum((a & b).values())
        before = sum(a.values())
        after = sum(b.values())
        counts["unchanged"] += same
        counts["changed"] += min(before, after) - same
        counts["removed"] += max(0, before - after)
        counts["added"] += max(0, after - before)
    return counts


def compare(before, after):
    if before["format"] != 2 or after["format"] != 2:
        raise ValueError("Regenerate snapshots with the same spell inventory format")
    left, right = before["records"], after["records"]
    changes = {}
    for key in sorted(left.keys() | right.keys()):
        old, new = left.get(key), right.get(key)
        if old != new:
            changes[key] = dict(before=old, after=new)
    return dict(before=before["source"], after=after["source"], changes=changes,
                occurrences={kind: compare_occurrences(left, right, kind) for kind in ("receipts", "leads")},
                summary={k: [before[k], after[k]] for k in ("counts", "scanned", "dispositions", "issues", "spell_lists")
                         if before[k] != after[k]})


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    scan = commands.add_parser("snapshot")
    scan.add_argument("workspace", type=Path)
    scan.add_argument("source", type=Path)
    scan.add_argument("--check", action="store_true")
    diff = commands.add_parser("compare")
    diff.add_argument("before", type=Path)
    diff.add_argument("after", type=Path)
    args = parser.parse_args()
    if args.command == "compare":
        result = compare(json.loads(args.before.read_bytes()), json.loads(args.after.read_bytes()))
    else:
        uri = args.workspace.resolve().as_uri() + "?mode=ro"
        with closing(sqlite3.connect(uri, uri=True)) as db:
            db.execute("BEGIN")
            result = snapshot(db, args.source, declarations(CATALOG), tomllib.loads(TERMS.read_text()))
        result["issues"].extend(acceptance(result))
    json.dump(result, sys.stdout, ensure_ascii=False, sort_keys=True, indent=2)
    print()
    if args.command == "snapshot" and args.check and result["issues"]:
        sys.exit(f"{len(result['issues'])} spell inventory issues. See 'issues' in the report.")


if __name__ == "__main__":
    main()
