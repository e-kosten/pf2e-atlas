//! Reviewed clauses with both build requirements and open-ended conditions.

use super::{
    ClauseParser, Expression, Fragment, Operator, PrerequisiteEvidence, ProficiencyRank,
    build_conditions::name_fragment, proficiency_subject, rank_requirement,
};
use crate::source_content::{
    ContentVisibilityRule, SourceContentLocator, standalone_labeled_paragraph,
};
use crate::source_record::{ItemSourceView, SourceBackedRecord};
use atlas_domain::RecordKey;

const CELESTIAL_LINEAGES: &[(&str, &str)] = &[
    ("Angelkin", "feats-srd:ydgCsYsgqSkFWEDK"),
    ("Lawbringer", "feats-srd:g3oJlWGHc74qX2z5"),
    ("Musetouched", "feats-srd:eSP2938INGUG9b3w"),
];
const FIENDISH_LINEAGES: &[(&str, &str)] = &[
    ("Grimspawn", "feats-srd:nyhQ9xB0rkoAoNbf"),
    ("Pitborn", "feats-srd:gxQheZ4xuDWwyzy4"),
    ("Hellspawn", "feats-srd:EXVHePH8alsTZ5TB"),
];
const AVOWED_INSIGHT_EDICTS: [(&str, &str, &str); 2] = [
    (
        "Deny the Firstborn Pursuit",
        "heritages:AWLcCe69nzxZzWQc",
        "confront cruel fey you encounter (as long as you have a reasonable chance of success)",
    ),
    (
        "Deny the Traitor's Rebirth",
        "heritages:YoDvQ5fvpbgcoG3V",
        "confront rakshasas and asuras you come across (as long as you have a reasonable chance of success); in the unlikely event you find a benevolent rakshasa or asura, you don't have to confront them",
    ),
];

pub(in crate::progression) fn supports_avowed_insight(
    record: &SourceBackedRecord,
    item: ItemSourceView<'_>,
) -> bool {
    if item.heritage_ancestry_uuid().value()
        != Some("Compendium.pf2e.ancestries.Item.k3zyr6du4gV0Ftuh")
    {
        return false;
    }
    let Some((_, _, edict)) = AVOWED_INSIGHT_EDICTS
        .iter()
        .find(|(_, key, _)| key.parse::<RecordKey>().ok().as_ref() == Some(record.key()))
    else {
        return false;
    };
    let locator = SourceContentLocator {
        record: record.key().clone(),
        owners: Vec::new(),
        field: "/system/description/value".into(),
    };
    let Some(description) = record.content_selection_at(&locator) else {
        return false;
    };
    let Some(markup) = description.text.value() else {
        return false;
    };
    description.visibility.value() == Some(ContentVisibilityRule::All)
        && standalone_labeled_paragraph(markup, "Additional Edict").as_deref() == Some(*edict)
}

impl ClauseParser<'_> {
    pub(super) fn reviewed_mixed_clause(
        &self,
        clause: Fragment<'_>,
        normalized: &str,
    ) -> Option<Expression> {
        match (self.owner.id().as_str(), normalized) {
            (
                "ne7nVluvvVXMvuB1",
                "arctic elf, cavern elf, desert elf, woodland elf, or any other elf heritage based on adapting to an environment",
            ) => self.named_alternatives(
                clause,
                &[
                    ("Arctic Elf", "heritages:1dYDucCIaZpCJqBc"),
                    ("Cavern Elf", "heritages:NfIAGatB1KIzt8G7"),
                    ("Desert Elf", "heritages:kiKxnKd7Dfegk9dM"),
                    ("Woodland Elf", "heritages:nW1gi13E62Feto2w"),
                ],
                "heritage",
                "any other elf heritage based on adapting to an environment",
            ),
            ("lXa8w9W4BIFkuagU", "dokkaebi goblin heritage or tian xia origin") => self
                .named_alternatives(
                    clause,
                    &[("Dokkaebi Goblin", "heritages:gf2CfXocpIQgRsCY")],
                    "heritage",
                    "tian xia origin",
                ),
            ("ky9jhAGOWGj8gAsO", "bakuwa lizardfolk heritage or tian xia origin") => self
                .named_alternatives(
                    clause,
                    &[("Bakuwa Lizardfolk", "heritages:OIW3UYrdaWLwUZCh")],
                    "heritage",
                    "tian xia origin",
                ),
            (
                "WWSwcvIjGUQOKKuD",
                "cel rau, straveika, svetocher, or another lineage from a vampire with the drink blood ability",
            ) => self.named_alternatives(
                clause,
                &[
                    ("Cel Rau", "feats-srd:keMP6xVg4fMloczj"),
                    ("Straveika", "feats-srd:PVkAEBlRSJHe3JCz"),
                    ("Svetocher", "feats-srd:P1dk0LTWkQ1LT1ai"),
                ],
                "feat",
                "another lineage from a vampire with the drink blood ability",
            ),
            (
                "esKk5XrnlqRayDPG" | "V6iJ4v15Qc8awVCH",
                "angelkin, lawbringer, musetouched, or another lineage feat associated with celestials",
            ) => self.named_alternatives(
                clause,
                CELESTIAL_LINEAGES,
                "feat",
                "another lineage feat associated with celestials",
            ),
            (
                "UKYO5kiOnCY1hgCD",
                "grimspawn, pitborn, hellspawn, or another lineage feat associated with fiends",
            ) => self.named_alternatives(
                clause,
                FIENDISH_LINEAGES,
                "feat",
                "another lineage feat associated with fiends",
            ),
            (
                "rCajlx2KjGxzabAJ",
                "grimspawn, pitborn, or hellspawn, or another lineage feat associated with fiends or the maelstrom",
            ) => self.named_alternatives(
                clause,
                FIENDISH_LINEAGES,
                "feat",
                "another lineage feat associated with fiends or the maelstrom",
            ),
            (
                "G0Iw8ltK3Dfav8B8",
                "yaksha heritage with an edict that requires you to confront a certain type of creature",
            ) => Some(self.avowed_insight()),
            (
                "MxNb97qr1yMhbjiP",
                "expert in arcana and crafting, or an ally with expert proficiency in those skills willing to augment you",
            ) => Some(Operator::Or.group(vec![
                    Operator::And.group(proficiencies(
                        ProficiencyRank::Expert,
                        &["Arcana", "Crafting"],
                    )?),
                    name_fragment(
                        clause,
                        "an ally with expert proficiency in those skills willing to augment you",
                    )?
                    .unresolved(),
                ])),
            (
                "Ze9vb0wlRmWWqnXC",
                "student of perfection dedication, or you've trained with a champion of the challenge of sky and heaven",
            ) => self.named_alternatives(
                clause,
                &[(
                    "Student of Perfection Dedication",
                    "feats-srd:eHjqNXgylSuvA887",
                )],
                "feat",
                "you've trained with a champion of the challenge of sky and heaven",
            ),
            (
                "oKjyD46NmkKx1OvO",
                "trained in belkzen lore, orc lore, orc pantheon lore, or (at the gm's discretion) a related lore skill",
            ) => {
                let mut children = proficiencies(
                    ProficiencyRank::Trained,
                    &["Belkzen Lore", "Orc Lore", "Orc Pantheon Lore"],
                )?;
                let rank = name_fragment(clause, "trained in")?.text;
                let related_lore =
                    name_fragment(clause, "(at the gm's discretion) a related lore skill")?.text;
                children.push(Expression::Unresolved {
                    text: format!("{rank} {related_lore}"),
                });
                Some(Operator::Or.group(children))
            }
            (
                "w9HxCfZLsFcwXJRS",
                "member of the ulfen guard, trained in athletics and intimidation",
            ) => {
                let mut children =
                    vec![name_fragment(clause, "member of the ulfen guard")?.unresolved()];
                children.extend(proficiencies(
                    ProficiencyRank::Trained,
                    &["Athletics", "Intimidation"],
                )?);
                Some(Operator::And.group(children))
            }
            _ => None,
        }
    }

    fn named_alternatives(
        &self,
        clause: Fragment<'_>,
        targets: &[(&str, &str)],
        family: &str,
        condition: &str,
    ) -> Option<Expression> {
        let mut children = targets
            .iter()
            .map(|(title, key)| {
                let name = name_fragment(clause, &title.to_ascii_lowercase())?;
                Some(
                    self.reviewed_mixed_record(title, key, Some(name), |candidate| {
                        candidate.family == family
                    })
                    .unwrap_or_else(|| name.unresolved()),
                )
            })
            .collect::<Option<Vec<_>>>()?;
        if children.iter().all(|child| child.linked_record().is_none()) {
            return Some(self.unresolved());
        }
        children.push(name_fragment(clause, condition)?.unresolved());
        Some(Operator::Or.group(children))
    }

    fn avowed_insight(&self) -> Expression {
        let mut children: Vec<_> = AVOWED_INSIGHT_EDICTS
            .iter()
            .filter_map(|(title, key, _)| {
                self.reviewed_mixed_record(title, key, None, |candidate| {
                    candidate.avowed_insight_heritage
                })
            })
            .collect();
        if children.is_empty() {
            return self.unresolved();
        }
        children.push(self.unresolved());
        Operator::Or.group(children)
    }

    fn reviewed_mixed_record(
        &self,
        title: &str,
        key: &str,
        name: Option<Fragment<'_>>,
        qualifies: impl FnOnce(&super::super::ProgressionCandidate) -> bool,
    ) -> Option<Expression> {
        let candidate = self.index.exact_title_key(title, &key.parse().ok()?)?;
        qualifies(candidate).then(|| Expression::Record {
            record_key: candidate.key.clone(),
            label: candidate.name.clone(),
            evidence: PrerequisiteEvidence::qualified(&candidate.key),
            text_range: name.map(Fragment::range),
        })
    }
}

fn proficiencies(rank: ProficiencyRank, subjects: &[&str]) -> Option<Vec<Expression>> {
    subjects
        .iter()
        .map(|subject| Some(rank_requirement(rank, proficiency_subject(subject)?)))
        .collect()
}
