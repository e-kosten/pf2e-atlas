use super::super::build_conditions::name_fragment;
use super::super::{ClauseParser, Expression, Fragment, Operator, normalize_title};
use crate::progression::EntryTest;
use crate::progression::{
    CastingCriterion as Criterion, CastingMode, CastingRequirement, InnateSpellOrigin,
    NamedSpellAccess, ProficiencyRank, Qualification, RankComparison, SpellGrant,
    SpellQualification, SpellTradition,
};
use atlas_domain::TraitKey;

impl ClauseParser<'_> {
    pub(in crate::progression::parse) fn qualified_casting(
        &self,
        fragment: Fragment<'_>,
    ) -> Option<Expression> {
        if fragment.text.contains(['>', '@', '[', ']', '{', '}', ';']) {
            return None;
        }
        let text = normalize_title(fragment.text);
        match text.as_str() {
            "budding speaker centaur heritage or the ability to cast a divine or primal spell"
            | "kijimuna gnome heritage or at least one primal innate spell from a gnome heritage or feat"
            | "wis +2 or ability to cast divine spells"
            | "spell repertoire or ability to prepare spells" => {
                return Some(
                    self.qualified_alternative(fragment)
                        .unwrap_or_else(|| self.unresolved()),
                );
            }
            _ => {}
        }
        if let Some(criterion) = casting_criterion(&text).or_else(|| self.granted_spell(&text)) {
            return Some(qualified(fragment, criterion));
        }
        let (title, qualification, access) = self.qualified_spell_parts(&text)?;
        let Some(name) = name_fragment(fragment, title) else {
            // Normalization can recognize a phrase without a safe written name span.
            return Some(self.unresolved());
        };
        // A reserved mapping and an excluded exact spell each prevent inference.
        Some(if self.has_reviewed_mapping(name) {
            self.unresolved()
        } else {
            self.resolved_spell(
                fragment,
                name,
                qualification,
                access,
                Some(fragment.text.to_owned()),
            )
            .unwrap_or_else(|| self.unresolved())
        })
    }

    fn qualified_alternative(&self, fragment: Fragment<'_>) -> Option<Expression> {
        let split = fragment.text.to_ascii_lowercase().find(" or ")?;
        let first = fragment.sub(0, split);
        let second = fragment.sub(split + " or ".len(), fragment.text.len());
        use SpellTradition::{Divine, Primal};
        let (left, criterion) = match normalize_title(first.text).as_str() {
            "budding speaker centaur heritage" => (
                self.heritage_alternative(first),
                Criterion::CastTradition {
                    traditions: vec![Divine, Primal],
                },
            ),
            "kijimuna gnome heritage" => (
                self.heritage_alternative(first),
                innate(vec![Primal], Some(origin("gnome", true)?)),
            ),
            "wis +2" => (
                self.atom(first)?,
                Criterion::CastTradition {
                    traditions: vec![Divine],
                },
            ),
            "spell repertoire" => (
                qualified(
                    first,
                    Criterion::Mode {
                        mode: CastingMode::Repertoire,
                    },
                ),
                Criterion::Mode {
                    mode: CastingMode::Prepared,
                },
            ),
            _ => return None,
        };
        // Only complete, known alternatives are split. Shared qualifiers remain within a leaf.
        Some(Operator::Or.group(vec![
            self.casting_operand_mapping(first, left),
            self.casting_operand_mapping(second, qualified(second, criterion)),
        ]))
    }

    fn casting_operand_mapping(&self, fragment: Fragment<'_>, parsed: Expression) -> Expression {
        if self.has_reviewed_mapping(fragment) {
            self.named_reference(fragment)
                .unwrap_or_else(|| fragment.unresolved())
        } else {
            parsed
        }
    }

    fn heritage_alternative(&self, fragment: Fragment<'_>) -> Expression {
        let (name, _) = fragment
            .text
            .rsplit_once(' ')
            .unwrap_or((fragment.text, ""));
        let name = fragment.sub(0, name.len());
        if self.has_reviewed_mapping(name) {
            return self
                .named_reference(name)
                .unwrap_or_else(|| fragment.unresolved());
        }
        // Exclude a wrong kind even when it shares the authored title.
        self.index
            .resolve(name.text, Qualification::Family("heritage"))
            .filter(|candidate| {
                candidate.key.pack().as_str() == "heritages" && &candidate.key != self.owner
            })
            .map_or_else(
                || fragment.unresolved(),
                |candidate| {
                    Expression::Test(EntryTest::Record {
                        record_key: candidate.key.clone(),
                        label: fragment.text.to_owned(),
                        evidence: crate::progression::PrerequisiteEvidence::qualified(
                            &candidate.key,
                        ),
                        text_range: Some(name.range()),
                    })
                },
            )
    }

    fn has_class(&self, expected: &str) -> bool {
        self.owner_class_traits.iter().any(|name| name == expected)
    }

    fn granted_spell(&self, text: &str) -> Option<Criterion> {
        let grant = match text {
            "one or more domain spells" if self.has_class("cleric") => SpellGrant::Domain,
            "initial revelation spell" if self.has_class("oracle") => SpellGrant::InitialRevelation,
            "bloodline spell" if self.has_class("sorcerer") => SpellGrant::Bloodline,
            "curriculum spells" if self.has_class("wizard") => SpellGrant::Curriculum,
            _ => return None,
        };
        Some(Criterion::GrantedSpell { grant })
    }

    fn qualified_spell_parts(
        &self,
        text: &str,
    ) -> Option<(
        &'static str,
        Option<SpellQualification>,
        Option<NamedSpellAccess>,
    )> {
        use SpellGrant::{Bloodline, Devotion, Order, Warden};
        use SpellQualification::{Cantrip, Focus};

        let dragon_disciple = self.owner_archetype == Some("dragon-disciple");
        let champion = self.has_class("champion");
        let (name, qualification, grant) = match text {
            "dragon wings sorcerer bloodline spell" if dragon_disciple => {
                ("dragon wings", Some(Focus), Some(Bloodline))
            }
            "dragon breath sorcerer bloodline spell" if dragon_disciple => {
                ("dragon breath", Some(Focus), Some(Bloodline))
            }
            "courageous anthem" if self.has_class("bard") => {
                ("courageous anthem", Some(Cantrip), None)
            }
            "devotion spell (lay on hands)" if champion => {
                ("lay on hands", Some(Focus), Some(Devotion))
            }
            "lay on hands" if champion => ("lay on hands", Some(Focus), None),
            "touch of the void" if champion => ("touch of the void", Some(Focus), None),
            "shields of the spirit" if champion => ("shields of the spirit", Some(Focus), None),
            "tempest surge order spell" if self.has_class("druid") => {
                ("tempest surge", Some(Focus), Some(Order))
            }
            "inner upheaval" if self.has_class("monk") => ("inner upheaval", Some(Focus), None),
            "animal feature warden spell" if self.has_class("ranger") => {
                ("animal feature", Some(Focus), Some(Warden))
            }
            "dispel magic in your spell repertoire" if self.has_class("sorcerer") => {
                return Some(("dispel magic", None, Some(NamedSpellAccess::InRepertoire)));
            }
            _ => return None,
        };
        Some((
            name,
            qualification,
            grant.map(|grant| NamedSpellAccess::Granted { grant }),
        ))
    }
}

fn casting_criterion(text: &str) -> Option<Criterion> {
    use SpellTradition::{Arcane, Divine, Occult, Primal};

    Some(match text {
        "you must have a spellcasting class feature that chooses spells from the arcane or primal spell list" => {
            Criterion::ClassSpellList {
                traditions: [Arcane, Primal],
            }
        }
        "you have a spellcasting class feature with the divine or primal tradition" => {
            Criterion::ClassCastingTradition {
                traditions: [Divine, Primal],
            }
        }
        "you must have a class that casts spells with a spell repertoire" => {
            Criterion::ClassRepertoire
        }
        "you must have a class, such as clerics, druids, witches, and wizards, that prepares spells in spell slots using the same number of prepared spells per day" => {
            Criterion::UniformDailyPreparation
        }
        "can cast 3rd rank spells" => Criterion::CastRank {
            rank: 3,
            comparison: RankComparison::Exact,
            from_slots: false,
        },
        "ability to cast 6th-rank or higher spells from spell slots" => Criterion::CastRank {
            rank: 6,
            comparison: RankComparison::AtLeast,
            from_slots: true,
        },
        "ability to cast divine spells" | "divine spells" => Criterion::CastTradition {
            traditions: vec![Divine],
        },
        "ability to cast at least one spell with the darkness trait" => cast_traits(["darkness"])?,
        "ability to cast at least one polymorph spell" => cast_traits(["polymorph"])?,
        "at least one spell with the air, cold, earth, fire, plant, or water trait" => {
            cast_traits(["air", "cold", "earth", "fire", "plant", "water"])?
        }
        "can cast at least one spell with the vitality trait" => cast_traits(["vitality"])?,
        "at least one innate spell gained from an elf ancestry feat" => {
            innate(vec![], Some(origin("elf", false)?))
        }
        "at least one arcane or occult innate spell gained from a gnome heritage or gnome ancestry feat" => {
            innate(vec![Arcane, Occult], Some(origin("gnome", true)?))
        }
        "at least one primal innate spell" => innate(vec![Primal], None),
        "at least one innate spell from a kitsune heritage or ancestry feat" => {
            innate(vec![], Some(origin("kitsune", true)?))
        }
        "at least one innate spell from a nagaji heritage or ancestry feat" => {
            innate(vec![], Some(origin("nagaji", true)?))
        }
        "at least one innate spell from a gnome heritage or ancestry feat that shares a tradition with at least one of your focus spells" => {
            Criterion::InnateSharesFocusTradition {
                origin: origin("gnome", true)?,
            }
        }
        "at least one innate spell from a kashrishi heritage or ancestry feat that shares a tradition with at least one of your focus spells" => {
            Criterion::InnateSharesFocusTradition {
                origin: origin("kashrishi", true)?,
            }
        }
        "ability to cast a ritual" => Criterion::CanLeadKnownRitual,
        "spellbook" => Criterion::HasSpellbook,
        "master in spell attack rolls and spell dcs" => Criterion::SpellAttackAndDcProficiency {
            minimum: ProficiencyRank::Master,
        },
        "at least one summon spell in your spellbook or repertoire" => {
            Criterion::SummonInSpellbookOrRepertoire
        }
        _ => return None,
    })
}

fn qualified(fragment: Fragment<'_>, criterion: Criterion) -> Expression {
    Expression::Test(EntryTest::Casting {
        requirement: CastingRequirement::Qualified { criterion },
        evidence: crate::progression::CastingEvidence::Authored {
            label: fragment.text.to_owned(),
        },
    })
}

fn cast_traits<const N: usize>(traits: [&str; N]) -> Option<Criterion> {
    let any_of = traits
        .into_iter()
        .map(TraitKey::new)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    Some(Criterion::CastWithTrait { any_of })
}

fn origin(ancestry: &str, heritage_allowed: bool) -> Option<InnateSpellOrigin> {
    Some(InnateSpellOrigin {
        ancestry: TraitKey::new(ancestry).ok()?,
        heritage_allowed,
    })
}

fn innate(traditions: Vec<SpellTradition>, origin: Option<InnateSpellOrigin>) -> Criterion {
    Criterion::InnateSpell { traditions, origin }
}
