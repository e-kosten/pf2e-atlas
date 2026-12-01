//! Owner-scoped requirements whose written form needs interpretation before title lookup.

use super::{
    ClauseParser, Expression, Fragment, Operator, PrerequisiteEvidence,
    build_conditions::{leaf, name_fragment},
    normalize_title, proficiency_subject, rank_requirement,
};
use crate::progression::{
    BuildCondition, ConditionReference, DivineFont, DivineRequirement, ItemChoiceRequirement,
    NamedSpellAccess, ProficiencyRank, SelectedClassOption, SelectionRequirement,
    SpellQualification,
};

impl ClauseParser<'_> {
    pub(super) fn reviewed_clause(&self, clause: Fragment<'_>) -> Option<Expression> {
        if self.owner.pack().as_str() != "feats-srd" {
            return None;
        }
        let text = normalize_title(clause.text);
        let expression = match (self.owner.id().as_str(), text.as_str()) {
            (
                "4nFsGmPdWvFrwjgF",
                "necromancer initial school spell or death initial domain spell",
            ) => Operator::Or.group(
                [
                    "necromancer initial school spell",
                    "death initial domain spell",
                ]
                .into_iter()
                .map(|written| {
                    let part = name_fragment(clause, written)?;
                    Some(
                        self.resolved_spell(
                            part,
                            part,
                            Some(SpellQualification::Focus),
                            None,
                            None,
                        )
                        .unwrap_or_else(|| part.unresolved()),
                    )
                })
                .collect::<Option<Vec<_>>>()?,
            ),
            (
                "uD8J9wAE3KB2w0Cf",
                "trained in diplomacy as well as either arcana, nature occultism, or religion",
            ) => {
                let proficiencies = |names: &[&str]| {
                    names
                        .iter()
                        .map(|name| {
                            Some(rank_requirement(
                                ProficiencyRank::Trained,
                                proficiency_subject(name)?,
                            ))
                        })
                        .collect::<Option<Vec<_>>>()
                };
                let mut requirements = proficiencies(&["diplomacy"])?;
                requirements.push(Operator::Or.group(proficiencies(&[
                    "arcana",
                    "nature",
                    "occultism",
                    "religion",
                ])?));
                Operator::And.group(requirements)
            }
            ("5Cm2TYHzoO2DbQNM", "able to cast animate dead with a spell slot") => self
                .resolved_spell(
                    clause,
                    name_fragment(clause, "animate dead")?,
                    None,
                    Some(NamedSpellAccess::FromSpellSlot),
                    Some(clause.text.to_owned()),
                )
                .unwrap_or_else(|| clause.unresolved()),
            ("k72W0qMXsX5ekJTF", "counterspell") => self.reviewed_alternatives([
                ("Counterspell (Prepared)", "feats-srd:EpBG4CFMNSZQx7vI"),
                ("Counterspell (Spontaneous)", "feats-srd:deoHKUzpzT7iwWhL"),
            ]),
            ("vFa9crHKkNkPUjFl", "soulsight") => self.reviewed_alternatives([
                ("Soulsight (Bard)", "feats-srd:DYc108IqRBP9N9W6"),
                ("Soulsight (Sorcerer)", "feats-srd:YGBPIpHaOgCsa2qO"),
            ]),
            ("56BMXlQlZtg39SMV", "redeemer cause") => {
                self.reviewed_cause(clause, "redeemer", "Redemption", "UyuwFp0jQqYL2AdF")
            }
            ("1JTEWgonWlmeCE3w", "liberator cause") => {
                self.reviewed_cause(clause, "liberator", "Liberation", "FCoMFUsth4xB4veC")
            }
            ("Fs9ZMHZNCBo7B5Zc", "paladin cause") => {
                self.reviewed_cause(clause, "paladin", "Justice", "peEXunfbSD8WcMFk")
            }
            ("T4Xm8vYtnGMOM0Cw", "embodiment of balance or cleric") => {
                let animist = name_fragment(clause, "embodiment of balance")?;
                Operator::Or.group(vec![
                    self.atom(animist).unwrap_or_else(|| animist.unresolved()),
                    self.identity_requirement(
                        "Cleric",
                        "classes:EizrWvUPMS67Pahd",
                        "class",
                        name_fragment(clause, "cleric"),
                    ),
                ])
            }
            (
                "PxBQ4JdaPS2KTAG7" | "wnrlBkwVr8BSVAZt" | "xSYkYRKlSyLzPrH1",
                "cleric with a negative font, oracle of bones, or necromancer wizard",
            ) => self.legacy_necromancy_routes(clause)?,
            ("lL2fQJ2oRyBgga8Q", "bloodline the grants occult spells") => leaf(
                BuildCondition::Selection(SelectionRequirement::Tradition {
                    selector: crate::progression::TraditionSelector::SorcererBloodline,
                    any_of: vec![crate::progression::SpellTradition::Occult],
                }),
                clause.text,
            ),
            (
                "PDFbfCrV2z0wfMz0" | "AWd7uZBfba5mNXeT" | "3xD4LtEgpGZU0MNx" | "2pglnWX8q5p3XcqR",
                "living hair",
            ) => {
                let choice = ItemChoiceRequirement::WitchLivingHair;
                let item = self.index.unique_title("Witch's Armaments", |candidate| {
                    candidate.item_choices.contains(&choice)
                })?;
                leaf(
                    BuildCondition::Selection(SelectionRequirement::ItemChoice {
                        source: item.key.clone(),
                        choice,
                        name_range: Some(clause.range()),
                    }),
                    "Living Hair choice from Witch's Armaments",
                )
            }
            ("ThoOsKjn5xCuZUqM", "connections or criminal connections") => {
                let connections = name_fragment(clause, "connections")?;
                Operator::Or.group(vec![
                    self.atom(connections)
                        .unwrap_or_else(|| connections.unresolved()),
                    self.identity_requirement(
                        "Criminal Connections",
                        "feats-srd:LDUWw2TeEEH0KA6M",
                        "skill feat",
                        name_fragment(clause, "criminal connections"),
                    ),
                ])
            }
            ("A3j9m1aKDb9nErrM", "master in crafting, quick repair") => Operator::And.group(vec![
                rank_requirement(ProficiencyRank::Master, proficiency_subject("crafting")?),
                self.identity_requirement(
                    "Quick Repair",
                    "feats-srd:ASy9AKEIRxPYUi5o",
                    "skill feat",
                    name_fragment(clause, "quick repair"),
                ),
            ]),
            _ => return self.reviewed_mixed_clause(clause, &text),
        };
        Some(expression)
    }

    fn reviewed_alternatives(&self, targets: [(&str, &str); 2]) -> Expression {
        Operator::Or.group(
            targets
                .into_iter()
                // A single written name represents both branches, even after one is unavailable.
                .map(|(title, key)| self.identity_requirement(title, key, "feat", None))
                .collect(),
        )
    }

    fn identity_requirement(
        &self,
        title: &str,
        key: &str,
        kind: &str,
        written: Option<Fragment<'_>>,
    ) -> Expression {
        let candidate = key.parse::<atlas_domain::RecordKey>().ok().and_then(|key| {
            self.index.unique_title(title, |candidate| {
                candidate.key == key
                    && if kind == "skill feat" {
                        candidate.skill_feat
                    } else {
                        candidate.family == kind
                    }
            })
        });
        candidate.map_or_else(
            || Expression::Unresolved {
                text: written.map_or(title, |part| part.text).to_owned(),
            },
            |candidate| Expression::Record {
                record_key: candidate.key.clone(),
                label: candidate.name.clone(),
                evidence: PrerequisiteEvidence::QualifiedTitle,
                text_range: written.map(Fragment::range),
            },
        )
    }

    fn reviewed_cause(
        &self,
        clause: Fragment<'_>,
        written: &str,
        title: &str,
        id: &str,
    ) -> Expression {
        self.reviewed_class_selection(
            clause,
            written,
            title,
            id,
            SelectedClassOption::ChampionCause,
        )
    }

    fn reviewed_class_selection(
        &self,
        clause: Fragment<'_>,
        written: &str,
        title: &str,
        id: &str,
        selector: SelectedClassOption,
    ) -> Expression {
        let resolved = (|| {
            let option = self.index.unique_title(title, |candidate| {
                candidate.key.id().as_str() == id
                    && candidate.selected_class_options.contains(&selector)
            })?;
            let name = name_fragment(clause, written)?;
            Some(leaf(
                BuildCondition::Selection(SelectionRequirement::ClassOption {
                    selector,
                    option: ConditionReference {
                        record_key: option.key.clone(),
                        name_range: name.range(),
                    },
                }),
                clause.text,
            ))
        })();
        resolved.unwrap_or_else(|| clause.unresolved())
    }

    fn legacy_necromancy_routes(&self, clause: Fragment<'_>) -> Option<Expression> {
        let bones = name_fragment(clause, "bones")?;
        Some(Operator::Or.group(vec![
            Operator::And.group(vec![
                self.identity_requirement(
                    "Cleric",
                    "classes:EizrWvUPMS67Pahd",
                    "class",
                    name_fragment(clause, "cleric"),
                ),
                leaf(
                    BuildCondition::Divine(DivineRequirement::HasFont {
                        font: DivineFont::Harm,
                    }),
                    "negative font",
                ),
            ]),
            Operator::And.group(vec![
                self.identity_requirement(
                    "Oracle",
                    "classes:pWHx4SXcft9O2udP",
                    "class",
                    name_fragment(clause, "oracle"),
                ),
                self.reviewed_class_selection(
                    bones,
                    "bones",
                    "Bones",
                    "IaxmCkdsPlA52spu",
                    SelectedClassOption::OracleMystery,
                ),
            ]),
            name_fragment(clause, "necromancer wizard")?.unresolved(),
        ]))
    }
}
