use super::{
    ClauseParser, Expression, Fragment, Operator, PrerequisiteEvidence, Qualification,
    build_conditions::{leaf, name_fragment},
    normalize_title,
};
use crate::progression::{
    BuildCondition, ConditionReference, ItemChoiceRequirement, KitsuneForm, SelectedClassOption,
    SelectionRequirement, SpellTradition, TraditionSelector,
};

impl ClauseParser<'_> {
    pub(super) fn build_selections(&self, clause: Fragment<'_>) -> Option<Expression> {
        use ItemChoiceRequirement as Choice;
        use SelectedClassOption as Selector;
        use SelectionRequirement as Selection;

        let text = normalize_title(clause.text);
        let expression = match text.as_str() {
            "you must be a gunslinger" if self.owner_has("gunslinger") => {
                self.qualified_record(clause, "gunslinger", "Gunslinger", "class")
            }
            "swimming animal heritage, aquatic" => self.item_choice(
                clause,
                "Swimming Animal",
                "heritage",
                Choice::SwimmingAnimalAquatic,
                true,
            )?,
            "iruxi armaments (fangs)" | "iruxi armaments (claws)" | "iruxi armaments (tail)" => {
                let choice = match text.as_str() {
                    "iruxi armaments (fangs)" => Choice::IruxiFangs,
                    "iruxi armaments (claws)" => Choice::IruxiClaw,
                    _ => Choice::IruxiTail,
                };
                self.item_choice(clause, "Iruxi Armaments", "feat", choice, true)?
            }
            "you have a metal or ceramic body" if self.owner_has("poppet") => self.item_choice(
                clause,
                "Tsukumogami Poppet",
                "heritage",
                Choice::TsukumogamiMetalOrCeramic,
                false,
            )?,
            "change shape with a fox alternate form"
            | "fox alternate form"
            | "tailless alternate form"
                if self.owner_has("kitsune") =>
            {
                let form = if text.starts_with("tailless") {
                    KitsuneForm::Tailless
                } else {
                    KitsuneForm::Fox
                };
                return Some(leaf(
                    BuildCondition::Selection(Selection::KitsuneAlternateForm { form }),
                    clause.text,
                ));
            }
            "any heritage except strong oak" if self.owner_has("ghoran") => {
                return self.heritage_exclusion(clause, "Strong Oak");
            }
            "any heritage except mitflit" if self.owner_has("gremlin") => {
                return self.heritage_exclusion(clause, "Mitflit Gremlin");
            }
            "nymph heritage" if self.owner_has("nymph") => {
                let ancestry = self
                    .index
                    .resolve("Nymph", Qualification::Family("ancestry"))?
                    .key
                    .clone();
                return Some(leaf(
                    BuildCondition::Selection(Selection::HeritageOfAncestry { ancestry }),
                    clause.text,
                ));
            }
            "leaf leshy heritage or cat fall skill feat" => Operator::Or.group(vec![
                self.qualified_record(clause, "leaf leshy", "Leaf Leshy", "heritage"),
                self.qualified_record(clause, "cat fall", "Cat Fall", "skill feat"),
            ]),
            "abyssal or carcharodon merfolk heritage" if self.owner_has("merfolk") => {
                self.heritage_options(clause, "Merfolk", ["abyssal", "carcharodon"])
            }
            "grimple or haniver gremlin heritage" if self.owner_has("gremlin") => {
                self.heritage_options(clause, "Gremlin", ["grimple", "haniver"])
            }
            "grimple or mitflit gremlin heritage" if self.owner_has("gremlin") => {
                self.heritage_options(clause, "Gremlin", ["grimple", "mitflit"])
            }
            "fuath or haniver gremlin heritage" if self.owner_has("gremlin") => {
                self.heritage_options(clause, "Gremlin", ["fuath", "haniver"])
            }
            "naiad or oceanid nymph heritage" if self.owner_has("nymph") => {
                self.heritage_options(clause, "Nymph", ["naiad", "oceanid"])
            }
            "dryad or lampad" if self.owner_has("nymph") => {
                self.heritage_options(clause, "Nymph", ["dryad", "lampad"])
            }
            "breath of the dragon" if self.owner_has("dragonblood") => self.qualified_record(
                clause,
                "breath of the dragon",
                "Breath of the Dragon (Dragonblood)",
                "feat",
            ),
            "bright lion background" if self.owner_archetype == Some("bright-lion") => {
                self.qualified_record(clause, "bright lion", "Bright Lion", "background")
            }
            "celebrity archetype" if self.owner_archetype == Some("celebrity") => {
                self.named_dedication(clause, "celebrity")
            }
            "celebrity or dandy" => Operator::Or.group(vec![
                self.named_dedication(clause, "celebrity"),
                self.named_dedication(clause, "dandy"),
            ]),
            "bomber's field discovery, directional bombs, or expanded splash"
                if self.owner_archetype == Some("demolitionist") =>
            {
                Operator::Or.group(vec![
                    self.qualified_record(
                        clause,
                        "bomber's field discovery",
                        "Field Discovery (Bomber)",
                        "feat",
                    ),
                    self.qualified_record(clause, "directional bombs", "Directional Bombs", "feat"),
                    self.qualified_record(clause, "expanded splash", "Expanded Splash", "feat"),
                ])
            }
            "seneschal witch" if self.owner_archetype == Some("seneschal") => {
                self.class_option(clause, "seneschal", "Seneschal", Selector::ClassArchetype)
            }
            "pickpocket skill feat" => {
                self.qualified_record(clause, "pickpocket", "Pickpocket", "skill feat")
            }
            "startling appearance" if self.owner_archetype == Some("vigilante") => self
                .qualified_record(
                    clause,
                    "startling appearance",
                    "Startling Appearance (Vigilante)",
                    "feat",
                ),
            "scampering sabotage or scurry!" if self.owner_has("gremlin") => {
                Operator::Or.group(vec![
                    self.qualified_record(
                        clause,
                        "scampering sabotage",
                        "Scampering Sabotage",
                        "feat",
                    ),
                    clause.resolved_operand(
                        "scurry!",
                        name_fragment(clause, "scurry!").and_then(|fragment| self.atom(fragment)),
                    ),
                ])
            }
            "flame stone storm or wave order" if self.owner_has("druid") => Operator::Or.group(
                ["flame", "stone", "storm", "wave"]
                    .into_iter()
                    .map(|order| {
                        self.class_option(
                            clause,
                            order,
                            &format!("{order} order"),
                            Selector::DruidOrder,
                        )
                    })
                    .collect(),
            ),
            "untamed form" if self.owner_has("druid") => {
                self.qualified_record(clause, "untamed form", "Untamed Form", "feat")
            }
            "leaf order or untamed form" if self.owner_has("druid") => Operator::Or.group(vec![
                self.class_option(clause, "leaf order", "Leaf Order", Selector::DruidOrder),
                self.qualified_record(clause, "untamed form", "Untamed Form", "feat"),
            ]),
            "ruffian rogue" if self.owner_has("rogue") => {
                self.class_option(clause, "ruffian", "Ruffian", Selector::RogueRacket)
            }
            "any oracle mystery" if self.owner_has("oracle") => {
                return Some(leaf(
                    BuildCondition::Selection(Selection::AnyOracleMystery),
                    clause.text,
                ));
            }
            _ => {
                if let Some(
                    cause @ ("grandeur" | "obedience" | "justice" | "desecration" | "liberation"
                    | "iniquity" | "redemption"),
                ) = text.strip_suffix(" cause")
                    && self.owner_has("champion")
                {
                    return Some(self.class_option(clause, cause, cause, Selector::ChampionCause));
                }
                return self.selected_tradition(clause, &text);
            }
        };
        Some(expression)
    }

    pub(super) fn owner_has(&self, trait_key: &str) -> bool {
        self.owner_traits.iter().any(|key| key == trait_key)
    }

    fn heritage_exclusion(&self, clause: Fragment<'_>, title: &str) -> Option<Expression> {
        let excluded = self
            .index
            .resolve(title, Qualification::Family("heritage"))?
            .key
            .clone();
        Some(leaf(
            BuildCondition::Selection(SelectionRequirement::HeritageExcept { excluded }),
            clause.text,
        ))
    }

    fn heritage_options<const N: usize>(
        &self,
        clause: Fragment<'_>,
        ancestry: &str,
        names: [&str; N],
    ) -> Expression {
        Operator::Or.group(
            names
                .into_iter()
                .map(|name| {
                    self.qualified_record(clause, name, &format!("{name} {ancestry}"), "heritage")
                })
                .collect(),
        )
    }

    fn named_dedication(&self, clause: Fragment<'_>, name: &str) -> Expression {
        clause.resolved_operand(
            name,
            name_fragment(clause, name).and_then(|fragment| self.shared_dedication(fragment)),
        )
    }

    fn item_choice(
        &self,
        clause: Fragment<'_>,
        item: &str,
        family: &'static str,
        choice: ItemChoiceRequirement,
        link: bool,
    ) -> Option<Expression> {
        let source = self.index.resolve(item, Qualification::Family(family))?;
        let name_range = if link {
            Some(name_fragment(clause, &item.to_ascii_lowercase())?.range())
        } else {
            None
        };
        source.item_choices.contains(&choice).then(|| {
            leaf(
                BuildCondition::Selection(SelectionRequirement::ItemChoice {
                    source: source.key.clone(),
                    choice,
                    name_range,
                }),
                clause.text,
            )
        })
    }

    pub(super) fn class_option(
        &self,
        clause: Fragment<'_>,
        written: &str,
        title: &str,
        selector: SelectedClassOption,
    ) -> Expression {
        let resolved = (|| {
            let option = self.index.unique_title(title, |candidate| {
                candidate.selected_class_options.contains(&selector)
            })?;
            let name = name_fragment(clause, written)?;
            let label = if normalize_title(clause.text).starts_with(written)
                && !clause.text.contains(',')
                && !normalize_title(clause.text).contains(" or ")
            {
                clause.text
            } else {
                &option.name
            };
            Some(leaf(
                BuildCondition::Selection(SelectionRequirement::ClassOption {
                    selector,
                    option: ConditionReference {
                        record_key: option.key.clone(),
                        name_range: name.range(),
                    },
                }),
                label,
            ))
        })();
        clause.resolved_operand(written, resolved)
    }

    pub(super) fn qualified_record(
        &self,
        clause: Fragment<'_>,
        written: &str,
        title: &str,
        family: &'static str,
    ) -> Expression {
        let resolved = (|| {
            let candidate = match family {
                "action" => self.index.unique_title(title, |candidate| {
                    candidate.key.pack().as_str() == "actionspf2e" && candidate.family == "action"
                })?,
                "skill feat" => self
                    .index
                    .unique_title(title, |candidate| candidate.skill_feat)?,
                _ => self.index.resolve(title, Qualification::Family(family))?,
            };
            let name = name_fragment(clause, written)?;
            (&candidate.key != self.owner).then(|| Expression::Record {
                record_key: candidate.key.clone(),
                label: candidate.name.clone(),
                evidence: PrerequisiteEvidence::QualifiedTitle,
                text_range: Some(name.range()),
            })
        })();
        clause.resolved_operand(written, resolved)
    }

    fn selected_tradition(&self, clause: Fragment<'_>, text: &str) -> Option<Expression> {
        use SpellTradition::{Arcane, Divine, Occult, Primal};
        use TraditionSelector::{SorcererBloodline, WitchPatron};

        let (selector, any_of): (_, &[_]) = match text {
            "bloodline that grants arcane spells" if self.owner_has("sorcerer") => {
                (SorcererBloodline, &[Arcane])
            }
            "bloodline that grants divine spells" if self.owner_has("sorcerer") => {
                (SorcererBloodline, &[Divine])
            }
            "bloodline that grants primal spells" if self.owner_has("sorcerer") => {
                (SorcererBloodline, &[Primal])
            }
            "bloodline that grants divine or occult spells" if self.owner_has("sorcerer") => {
                (SorcererBloodline, &[Divine, Occult])
            }
            "divine or occult patron" if self.owner_has("witch") => {
                (WitchPatron, &[Divine, Occult])
            }
            "arcane or primal patron" if self.owner_has("witch") => {
                (WitchPatron, &[Arcane, Primal])
            }
            _ => return None,
        };
        Some(leaf(
            BuildCondition::Selection(SelectionRequirement::Tradition {
                selector,
                any_of: any_of.to_vec(),
            }),
            clause.text,
        ))
    }
}
