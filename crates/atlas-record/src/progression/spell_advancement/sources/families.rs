//! Tagged repertoire features declare their own lists. Check each heading
//! and its entries before pairing them with resolved description references.
use super::*;
use crate::progression::RuleInputs;
use scraper::{Element, ElementRef};
use std::collections::BTreeSet;

const SPELL: &str = "@UUID[Compendium.pf2e.spells-srd.Item.";
const RANKS: [&str; 10] = [
    "cantrip", "1st", "2nd", "3rd", "4th", "5th", "6th", "7th", "8th", "9th",
];

fn rank(label: &str) -> Option<u8> {
    RANKS
        .iter()
        .position(|v| label.eq_ignore_ascii_case(v))
        .map(|i| i as u8)
}

fn heading<'a>(html: &'a Html, names: &[&str]) -> Option<ElementRef<'a>> {
    let mut entries = html.root_element().child_elements().filter(|p| {
        p.value().name() == "p"
            && p.child_elements().next().is_some_and(|e| {
                e.value().name() == "strong" && names.iter().any(|&name| e.text().eq([name]))
            })
    });
    let p = entries.next()?;
    entries.next().is_none().then_some(p)
}

fn body(p: ElementRef<'_>) -> String {
    p.text().skip(1).collect::<String>().trim().to_owned()
}

pub(in crate::progression) fn domains(html: &Html) -> Option<Vec<String>> {
    let names = body(heading(html, &["Related Domains"])?);
    let domains: Vec<_> = names.split(',').map(|v| v.trim().to_owned()).collect();
    (domains.len() == 4
        && domains.iter().all(|s| !s.is_empty())
        && domains.iter().collect::<BTreeSet<_>>().len() == domains.len())
    .then_some(domains)
}

pub(in crate::progression) fn tradition(html: &Html) -> Option<SpellTradition> {
    match body(heading(html, &["Tradition", "Spell List"])?).trim_end_matches(';') {
        "arcane" => Some(SpellTradition::Arcane),
        "divine" => Some(SpellTradition::Divine),
        "occult" => Some(SpellTradition::Occult),
        "primal" => Some(SpellTradition::Primal),
        _ => None,
    }
}

// A list can be inline, separated by commas or semicolons, or use one
// li per rank. Attach only the label immediately preceding each UUID.
fn labels(text: &str) -> Option<Vec<&str>> {
    let mut labels = vec![];
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(SPELL) {
        let label = before
            .rsplit([',', ';'])
            .next()?
            .trim()
            .trim_end_matches(':')
            .trim_end();
        if label.is_empty() {
            return None;
        }
        labels.push(label);
        (_, rest) = after.split_once(']')?;
    }
    Some(labels)
}

fn entries(section: ElementRef<'_>) -> Option<Vec<String>> {
    let inline = body(section);
    if !inline.is_empty() {
        return Some(labels(&inline)?.into_iter().map(str::to_owned).collect());
    }
    let ul = section.next_sibling_element()?;
    if ul.value().name() != "ul" {
        return None;
    }
    ul.child_elements()
        .map(|li| {
            if li.value().name() != "li" {
                return None;
            }
            let text = li.text().collect::<String>();
            let [label] = labels(&text)?[..] else {
                return None;
            };
            Some(label.to_owned())
        })
        .collect()
}

fn row(html: &Html, kind: Kind, branch: Option<String>) -> Option<SourceRule> {
    let (class, titles, focus, gift) = match kind {
        Kind::Apparition => (
            "Animist",
            &["Apparition Spells"][..],
            "Vessel Spell",
            Member::Repertoire(Entry::AttunedSignature),
        ),
        Kind::Mystery => (
            "Oracle",
            &["Granted Spells"][..],
            "Revelation Spells",
            Member::Repertoire(Entry::MysteryGift),
        ),
        Kind::Roster => (
            "Sorcerer",
            &["Sorcerous Gifts", "Granted Spells"][..],
            "Bloodline Spells",
            Member::Repertoire(Entry::Gift),
        ),
        _ => return None,
    };
    let gifts = heading(html, titles)?;
    let focus = heading(html, &[focus])?;
    let mut order = html
        .root_element()
        .child_elements()
        .skip_while(|e| *e != gifts);
    if !order.any(|e| e == focus) {
        return None;
    }
    let mut ranks = entries(gifts)?
        .iter()
        .map(|label| rank(label))
        .collect::<Option<Vec<_>>>()?;
    if ranks.windows(2).any(|v| v[0] >= v[1]) {
        return None;
    }
    let mut roles = vec![gift; ranks.len()];
    let mut domains = vec![];
    let mut branches = vec![];
    let mut source_tradition = Some(SpellTradition::Divine);
    if kind == Kind::Apparition {
        if ranks != [0, 1, 2, 3, 4, 5, 6, 7, 8, 9] || !body(focus).starts_with(SPELL) {
            return None;
        }
        roles.push(Member::Focus(F::PrimaryApparition));
    } else {
        if entries(focus)? != ["initial", "advanced", "greater"] {
            return None;
        }
        if kind == Kind::Mystery {
            if ranks.len() != 4 || ranks[0] != 0 {
                return None;
            }
            roles.extend([
                Member::Focus(F::InitialRevelation),
                Member::Focus(F::AdvancedRevelation),
                Member::Focus(F::GreaterRevelation),
            ]);
            domains = self::domains(html)?;
        } else {
            source_tradition = tradition(html);
            if source_tradition.is_none()
                && !body(heading(html, &["Tradition"])?).starts_with("variable ")
            {
                return None;
            }
            let gaps: Vec<_> = (0..=9).filter(|r| !ranks.contains(r)).collect();
            roles.extend([
                Member::Focus(F::Bloodline),
                Member::Focus(F::AdvancedBloodline),
                Member::Focus(F::GreaterBloodline),
            ]);
            // Focus ranks are not a learned repertoire slot.
            ranks.resize(roles.len(), 0);
            if branch.is_some() {
                if gaps.is_empty() {
                    return None;
                }
                let mut seen = BTreeSet::new();
                for li in html
                    .root_element()
                    .child_elements()
                    .skip_while(|e| *e != focus)
                    .filter(|e| e.value().name() == "ul")
                    .flat_map(|ul| ul.child_elements())
                {
                    let text = li.text().collect::<String>();
                    if !text.contains(SPELL) {
                        continue;
                    }
                    let title = li
                        .descendent_elements()
                        .find(|e| e.value().name() == "strong")?
                        .text()
                        .next()?;
                    let name = title.split('—').next()?.to_ascii_lowercase();
                    let list = text
                        .split_once("Sorcerous Gifts")
                        .map_or(text.strip_prefix(title)?, |(_, tail)| tail);
                    let row = labels(list)?
                        .iter()
                        .map(|s| rank(s))
                        .collect::<Option<Vec<_>>>()?;
                    if row != gaps || !seen.insert(name.clone()) {
                        return None;
                    }
                    branches.extend(std::iter::repeat_n(name, row.len()));
                    roles.extend(std::iter::repeat_n(
                        Member::Repertoire(Entry::Gift),
                        row.len(),
                    ));
                    ranks.extend(row);
                }
                if seen.len() < 2 {
                    return None;
                }
            } else if !gaps.is_empty() || source_tradition.is_none() {
                return None;
            }
        }
    }
    let total = html
        .root_element()
        .text()
        .map(|s| s.matches(SPELL).count())
        .sum::<usize>();
    (roles.len() == total).then(|| SourceRule {
        kind,
        class_name: Some(class.into()),
        mode: Some(CastingMode::Repertoire),
        tradition: source_tradition,
        roles,
        ranks,
        domains,
        branch,
        branches,
        ..Default::default()
    })
}

// Only the labelled grant section supplies members. Other links in a
// study can illustrate its play style without granting those spells.
fn prepared_feature(html: &Html, class: &str) -> Option<SourceRule> {
    let mut row = SourceRule {
        kind: Kind::Roster,
        mode: Some(CastingMode::Prepared),
        ..Default::default()
    };
    fn spell_ids(text: &str) -> impl Iterator<Item = Option<&str>> {
        text.split(SPELL)
            .skip(1)
            .map(|s| s.split_once(']').map(|(id, _)| id))
    }
    let all = html
        .root_element()
        .text()
        .flat_map(spell_ids)
        .collect::<Option<Vec<_>>>()?;
    let (name, tradition) = match class {
        "druid" => {
            let spell = body(heading(html, &["Order Spell"])?);
            if all.len() != 1 || !spell.starts_with(SPELL) {
                return None;
            }
            row.role = Some(Member::Focus(F::Order));
            ("Druid", SpellTradition::Primal)
        }
        "magus" => {
            let conflux = body(heading(html, &["Conflux Spell"])?);
            let studious = heading(html, &["Studious Spells"])?;
            if !conflux.starts_with(SPELL) || entries(studious)? != ["7th", "11th", "13th"] {
                return None;
            }
            let section = format!("{} {}", conflux, body(studious));
            let suffix = all.len().checked_sub(4)?;
            if !spell_ids(&section).eq(all[suffix..].iter().copied().map(Some)) {
                return None;
            }
            row.positions = (suffix + 1..=all.len()).collect();
            row.roles = vec![
                Member::Focus(F::Conflux),
                Member::Study(StudyGrant::StudiousSpell),
                Member::Study(StudyGrant::StudiousSpell),
                Member::Study(StudyGrant::StudiousSpell),
            ];
            ("Magus", SpellTradition::Arcane)
        }
        "witch" => {
            let mut lessons = html.root_element().child_elements().filter(|e| {
                e.value().name() == "p"
                    && e.child_elements().next().is_some_and(|h| {
                        h.value().name() == "strong" && h.text().any(|s| s.starts_with("Lesson "))
                    })
            });
            let text = body(lessons.next()?);
            let (hex, learned) = text.split_once("your familiar learns ")?;
            if lessons.next().is_some()
                || hex.matches(SPELL).count() != 1
                || !hex.contains(" hex")
                || text.matches(SPELL).count() != all.len()
            {
                return None;
            }
            row.roles = match learned.matches(SPELL).count() {
                1 => vec![Member::Focus(F::Hex), Member::Study(StudyGrant::Familiar)],
                2 if learned.contains(" or ") => vec![
                    Member::Focus(F::Hex),
                    Member::Study(StudyGrant::FamiliarChoice),
                    Member::Study(StudyGrant::FamiliarChoice),
                ],
                _ => return None,
            };
            ("Witch", tradition(html)?)
        }
        _ => return None,
    };
    row.tradition = Some(tradition);
    row.class_name = Some(name.into());
    Some(row)
}

fn lesson_roles(html: &Html) -> Option<Vec<Member>> {
    let mut paragraphs = html.root_element().child_elements();
    let p = paragraphs.next()?;
    if p.value().name() != "p" || paragraphs.next().is_some() {
        return None;
    }
    let text = p.text().collect::<String>();
    let (intro, gain) = text.split_once("You gain the ")?;
    if intro.contains(SPELL) {
        return None;
    }
    let spell = |s: &str| {
        s.strip_prefix(SPELL)
            .is_some_and(|v| v.ends_with(']') && v.matches(']').count() == 1)
    };
    let (hex, rest) = gain.split_once(" hex")?;
    if !spell(hex) {
        return None;
    }
    let learned = [
        ", and your familiar learns ",
        "; your familiar learns ",
        ". Your familiar learns ",
    ]
    .iter()
    .find_map(|prefix| rest.strip_prefix(prefix))?
    .strip_suffix('.')?;
    if spell(learned) {
        return Some(vec![
            Member::Focus(F::Hex),
            Member::Study(StudyGrant::Familiar),
        ]);
    }
    let (head, last) = learned
        .strip_prefix("your choice of ")?
        .rsplit_once(", or ")?;
    let mut choices = head.split(", ");
    (spell(last) && choices.clone().count() == 3 && choices.all(spell)).then(|| {
        vec![
            Member::Focus(F::Hex),
            Member::Study(StudyGrant::FamiliarChoice),
            Member::Study(StudyGrant::FamiliarChoice),
            Member::Study(StudyGrant::FamiliarChoice),
            Member::Study(StudyGrant::FamiliarChoice),
        ]
    })
}

#[test]
fn lessons_require_the_actual_learning_clause() {
    let link = format!("{SPELL}Spell]");
    let lesson = |tail: &str| {
        lesson_roles(&Html::parse_fragment(&format!(
            "<p>You gain the {link} hex, and your familiar learns {tail}.</p>"
        )))
    };
    assert_eq!(
        lesson(&link),
        Some(vec![
            Member::Focus(F::Hex),
            Member::Study(StudyGrant::Familiar)
        ])
    );
    assert!(lesson("").is_none());
    assert!(lesson(&format!("nothing. For example {link}")).is_none());
    assert!(
        lesson(&format!(
            "your choice of {link}, {link}, or {link}.</p><p>Also {link}"
        ))
        .is_none()
    );
}

pub(super) fn read(rules: &RuleInputs<'_>, hash: &str) -> Result<Option<SourceRule>, String> {
    let record = rules.record();
    let key = record.key();
    let Some((tags, classes)) = crate::progression::access::native_option(record) else {
        return Ok(None);
    };
    let mut matches = [
        ("druid-order", "druid", Kind::Roster),
        ("magus-hybrid-study", "magus", Kind::Roster),
        ("witch-patron", "witch", Kind::Roster),
        ("witch-lesson", "witch", Kind::Roster),
        ("animist-apparition", "animist", Kind::Apparition),
        ("oracle-mystery", "oracle", Kind::Mystery),
        ("sorcerer-bloodline", "sorcerer", Kind::Roster),
    ]
    .into_iter()
    .filter(|(tag, ..)| tags.iter().any(|t| t == tag));
    let Some((tag, class, kind)) = matches.next() else {
        return Ok(None);
    };
    let error = || format!("Check tagged {class} spell sections on {key}");
    if matches.next().is_some() || !classes.iter().any(|c| c == class) {
        return Err(error());
    }
    if tag == "witch-lesson" {
        let (_, html) = rules.declaration_text().ok_or_else(error)?;
        let roles = lesson_roles(html).ok_or_else(error)?;
        return Ok(Some(SourceRule {
            kind,
            source_hash: hash.into(),
            class_name: Some("Witch".into()),
            mode: Some(CastingMode::Prepared),
            roles,
            ..Default::default()
        }));
    }
    if matches!(class, "druid" | "magus" | "witch") {
        let mut row = prepared_feature(&rules.declaration_text().ok_or_else(error)?.1, class)
            .ok_or_else(error)?;
        row.source_hash = hash.into();
        return Ok(Some(row));
    }
    // The three variable bloodlines have different choice producers and
    // qualifications. Retain the reviewed flag and passage digest only.
    let branch = if let Some(evidence) = review(key) {
        let flag = evidence.branch.as_ref().ok_or_else(error)?;
        if kind != Kind::Roster || evidence.source_hash != hash || rules.prompt(flag).is_none() {
            return Err(error());
        }
        Some(flag.clone())
    } else {
        None
    };
    let mut entry =
        row(&rules.declaration_text().ok_or_else(error)?.1, kind, branch).ok_or_else(error)?;
    entry.source_hash = hash.into();
    Ok(Some(entry))
}

/// Different branches can name the same gift at the same rank. Keep all
/// supporting answers while emitting one award for the shared spell.
pub(super) fn resolve(row: &mut SourceRule, links: &[RecordKey]) -> Result<(), String> {
    if row.roles.len() != links.len() {
        return Err("Unresolved spell in a tagged class list".into());
    }
    let first = links.len() - row.branches.len();
    let mut seen = BTreeMap::new();
    for (i, key) in links.iter().enumerate() {
        if let Some(&prev) = seen.get(key) {
            if prev < first
                || row.ranks[prev] != row.ranks[i]
                || row.branches[prev - first] == row.branches[i - first]
            {
                return Err("Conflicting gift references".into());
            }
            row.resolved
                .additional_branches
                .entry(key.clone())
                .or_default()
                .push(row.branches[i - first].clone());
            continue;
        }
        seen.insert(key, i);
        row.resolved.spells.push(key.clone());
    }
    if row.resolved.spells.len() == links.len() {
        return Ok(());
    }
    for key in &row.resolved.spells {
        row.positions.push(seen[key] + 1);
        row.resolved.mentions.push(
            1 + row
                .resolved
                .additional_branches
                .get(key)
                .map_or(0, Vec::len),
        );
    }
    for i in (first..links.len()).rev() {
        if seen[&links[i]] != i {
            row.branches.remove(i - first);
            row.ranks.remove(i);
            row.roles.remove(i);
        }
    }
    Ok(())
}

#[test]
fn hybrid_study_ignores_examples_before_its_spell_sections() {
    let text = format!(
        "<p>For example, {SPELL}example].</p>
         <p><strong>Conflux Spell</strong> {SPELL}focus]</p>
         <p><strong>Studious Spells</strong> 7th {SPELL}one], 11th {SPELL}two], 13th {SPELL}three]</p>"
    );
    let malformed = Html::parse_fragment(&text.replace("example]", "example"));
    assert!(prepared_feature(&malformed, "magus").is_none());
    let source = prepared_feature(&Html::parse_fragment(&text), "magus").unwrap();
    assert_eq!(source.positions, [2, 3, 4, 5]);
    assert_eq!(source.roles[0], Member::Focus(F::Conflux));
    assert_eq!(
        source.roles[1..],
        [Member::Study(StudyGrant::StudiousSpell); 3]
    );
}
