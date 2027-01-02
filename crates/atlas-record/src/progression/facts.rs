//! Checked consequences of choosing a member, for navigation only. This
//! relation cannot discharge a prerequisite or turn access into possession.
pub mod training;
use super::decisions::{Decision, Faith, FaithKind, Member, Terms};
use atlas_domain::{
    BuildChoice, BuildCondition, ConditionReference, DivineFont, DivineRequirement as Divine,
    Domain, Grant, GrantChoice, NecromancerSelector, ProficiencyRank, ProficiencySubject, Receipt,
    RecordKey, Sanctification, SelectionRequirement as Selection, SpellTradition,
    TraditionSelector,
};

impl Faith {
    pub fn offers_font(&self, font: DivineFont) -> bool {
        match font {
            DivineFont::Heal => self.heal,
            DivineFont::Harm => self.harm,
        }
    }

    pub fn chooses_font(&self) -> bool {
        self.heal && self.harm
    }
}

/// A restriction on an existing FollowsADeity occurrence, never a new subject.
pub const INDIVIDUAL: &str = "individual-deity";

/// A verified interpretation of the specific requirement on this record. With
/// missing evidence, do not turn this test into an unrestricted way to qualify.
pub const INDIVIDUAL_OWNER: &str = "feats-srd:XmvIQ4iJ2euOgLYb";
pub const INDIVIDUAL_LEAF: &str = "/requirements/0/expression";
pub const INDIVIDUAL_FIELD: &str = "/system/prerequisites/value/0/value";

/// PF2e defaults in src/module/actor/creature/values.ts, LANGUAGES_BY_RARITY.
/// A common-only selection cannot use permission to learn a rarer language.
pub fn common_language(language: &str) -> bool {
    matches!(
        language,
        "draconic"
            | "dwarven"
            | "elven"
            | "fey"
            | "gnomish"
            | "goblin"
            | "halfling"
            | "jotun"
            | "orcish"
            | "sakvroth"
            | "taldane"
    )
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Target {
    Condition(BuildCondition),
    Trained(String),
    Individual,
}

impl Target {
    pub fn key(&self) -> Result<String, serde_json::Error> {
        match self {
            Self::Condition(condition) => super::build_condition_key(condition.clone(), None),
            Self::Trained(name) => super::skill_rank_subject_key(
                ProficiencySubject::Skill { name: name.clone() },
                ProficiencyRank::Trained,
            ),
            Self::Individual => Ok(INDIVIDUAL.to_string()),
        }
    }

    /// Parse only representable operands. The route and member still need to
    /// witness the operand before it can be used for filtering or admission.
    pub fn from_key(key: &str) -> Option<Self> {
        if key == INDIVIDUAL {
            return Some(Self::Individual);
        }
        if let Some((condition, None)) = super::build_condition(key) {
            return Some(Self::Condition(condition));
        }
        match super::skill_rank(key)? {
            (ProficiencySubject::Skill { name }, ProficiencyRank::Trained) => {
                Some(Self::Trained(name))
            }
            _ => None,
        }
    }

    /// The unique picker for a selector or deity requirement. Skill ranks
    /// can have sources in several unrelated decisions.
    pub fn choice(&self) -> Option<BuildChoice> {
        use BuildCondition::{Divine as Faith, Selection as Selected};
        match self {
            Self::Condition(Faith(
                Divine::FollowsADeity
                | Divine::Worships { .. }
                | Divine::SelectedDeity { .. }
                | Divine::DeityOffersFont { .. }
                | Divine::DeityOffersBothFonts
                | Divine::DeityListsSanctification
                | Divine::HasFont { .. }
                | Divine::IsSanctified { .. },
            ))
            | Self::Individual => Some(BuildChoice::Deity),
            Self::Condition(Selected(s)) => match s {
                Selection::ClassOption { selector, .. } => BuildChoice::ALL
                    .iter()
                    .copied()
                    .find(|choice| choice.selector() == Some(*selector)),
                Selection::AnyOracleMystery => Some(BuildChoice::Mystery),
                Selection::NecromancerOption { selector, .. } => Some(match selector {
                    NecromancerSelector::FatalMethod => BuildChoice::FatalMethod,
                    NecromancerSelector::GrimFascination => BuildChoice::Fascination,
                }),
                Selection::Tradition { selector, .. } => Some(match selector {
                    TraditionSelector::SorcererBloodline => BuildChoice::Bloodline,
                    TraditionSelector::WitchPatron => BuildChoice::Patron,
                }),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn permits(&self, choice: BuildChoice) -> bool {
        match self {
            Self::Trained(_) => choice == BuildChoice::Deity || training::has_training(choice),
            _ => self.choice() == Some(choice),
        }
    }

    pub fn member(&self) -> Option<&RecordKey> {
        match self {
            Self::Condition(BuildCondition::Divine(
                Divine::Worships { deity } | Divine::SelectedDeity { deity },
            )) => Some(&deity.record_key),
            Self::Condition(BuildCondition::Selection(
                Selection::ClassOption { option, .. } | Selection::NecromancerOption { option, .. },
            )) => Some(&option.record_key),
            _ => None,
        }
    }
}

/// The same matcher drives the forward links on a candidate and the reverse
/// filter. It is called only after the route's own membership has been checked.
pub fn supports(
    target: &Target,
    provider: &RecordKey,
    route: &Decision,
    key: &RecordKey,
    data: Option<&Member>,
    published: &[training::Training],
) -> bool {
    let Some(choice) = route.choice else {
        return false;
    };
    if route.mode == Terms::SpellSource
        || !target.permits(choice)
        || target.member().is_some_and(|member| member != key)
    {
        return false;
    }
    let Some(data) = data.filter(|data| data.families.contains(&choice)) else {
        return false;
    };
    match target {
        Target::Condition(BuildCondition::Selection(s)) => match s {
            Selection::ClassOption { .. }
            | Selection::NecromancerOption { .. }
            | Selection::AnyOracleMystery => true,
            Selection::Tradition { any_of, .. } => {
                // Borrowing a blood magic effect does not confer the bloodline's spells.
                traditions(route, data, published).any(|value| any_of.contains(&value))
            }
            _ => false,
        },
        _ if choice == BuildChoice::Deity => {
            let Some(faith) = &data.faith else {
                return false;
            };
            faith_supports(target, provider, route, faith)
        }
        _ => false,
    }
}

fn faith_supports(target: &Target, provider: &RecordKey, route: &Decision, faith: &Faith) -> bool {
    let feature =
        |id: &str| provider.pack().as_str() == "classfeatures" && provider.id().as_str() == id;
    // A lookup of an existing deity or a secondary devotion is never a
    // source of the primary deity's class grants.
    if !matches!(
        route.mode,
        Terms::Patron | Terms::Champion | Terms::Devotion
    ) {
        return false;
    }
    match target {
        Target::Individual => faith.kind == FaithKind::Deity,
        Target::Condition(BuildCondition::Divine(d)) => match d {
            Divine::FollowsADeity | Divine::Worships { .. } | Divine::SelectedDeity { .. } => true,
            Divine::DeityOffersFont { font } => faith.offers_font(*font),
            Divine::DeityOffersBothFonts => faith.chooses_font(),
            Divine::DeityListsSanctification => faith.holy || faith.unholy,
            Divine::HasFont { font } => {
                // The full class needs a verified scheduled Divine Font grant.
                // The index checks that handoff before admitting this route.
                route.mode == Terms::Devotion
                    && provider.pack().as_str() == "classes"
                    && faith.offers_font(*font)
            }
            Divine::IsSanctified { sanctification } => {
                (matches!(route.mode, Terms::Champion | Terms::Devotion)
                    || feature("QOOwC3S41CKGkxlN"))
                    && match sanctification {
                        Sanctification::Holy => faith.holy,
                        Sanctification::Unholy => faith.unholy,
                    }
            }
            _ => false,
        },
        Target::Trained(name) => {
            // Avenger explicitly grants training in its divine skill. The
            // Vindicator adjustments do not. Both use the same deity pool.
            (matches!(route.mode, Terms::Champion | Terms::Devotion) || feature("ONKUKCdsbGwhVoUb"))
                && faith.skills.contains(name)
        }
        _ => false,
    }
}

fn tradition(value: &str) -> Option<SpellTradition> {
    Some(match value {
        "arcane" => SpellTradition::Arcane,
        "divine" => SpellTradition::Divine,
        "occult" => SpellTradition::Occult,
        "primal" => SpellTradition::Primal,
        _ => return None,
    })
}

/// A variable bloodline's exemplar prompt explicitly names its tradition.
/// Its skill alone cannot establish one. Never combine a fixed tradition
/// with unrelated options or transfer a borrowed blood magic effect.
fn traditions<'a>(
    route: &Decision,
    data: &'a Member,
    published: &'a [training::Training],
) -> impl Iterator<Item = SpellTradition> + 'a {
    let granted = matches!(route.mode, Terms::Standard | Terms::Reduced);
    let variable =
        granted && route.choice == Some(BuildChoice::Bloodline) && data.tradition.is_none();
    let fixed = data
        .tradition
        .as_deref()
        .filter(|_| granted)
        .and_then(tradition);
    fixed.into_iter().chain(
        published
            .iter()
            .filter_map(move |term| match &term.selection {
                training::Selection::Tradition(value)
                    if variable && term.family == BuildChoice::Bloodline =>
                {
                    tradition(value)
                }
                _ => None,
            }),
    )
}

/// Candidate-specific witnesses. Include exact operand keys even if no feat
/// currently consumes them. Alternative lists use actual checked subjects.
pub fn consequences(
    provider: &RecordKey,
    route: &Decision,
    key: &RecordKey,
    data: &Member,
    alternatives: &[Target],
    published: &[training::Training],
) -> Vec<Target> {
    let Some(choice) = route.choice else {
        return vec![];
    };
    let reference = || ConditionReference {
        record_key: key.clone(),
    };
    let mut result = Vec::new();
    let mut add = |target: Target| {
        if supports(&target, provider, route, key, Some(data), published)
            && !result.contains(&target)
        {
            result.push(target);
        }
    };
    if let Some(selector) = choice.selector() {
        add(Target::Condition(BuildCondition::Selection(
            Selection::ClassOption {
                selector,
                option: reference(),
            },
        )));
    }
    match choice {
        BuildChoice::Deity => {
            for condition in [
                Divine::Worships { deity: reference() },
                Divine::SelectedDeity { deity: reference() },
                Divine::FollowsADeity,
                Divine::DeityOffersFont {
                    font: DivineFont::Heal,
                },
                Divine::DeityOffersFont {
                    font: DivineFont::Harm,
                },
                Divine::DeityOffersBothFonts,
                Divine::DeityListsSanctification,
                Divine::IsSanctified {
                    sanctification: Sanctification::Holy,
                },
                Divine::IsSanctified {
                    sanctification: Sanctification::Unholy,
                },
            ] {
                add(Target::Condition(BuildCondition::Divine(condition)));
            }
            if let Some(faith) = &data.faith {
                for name in &faith.skills {
                    add(Target::Trained(name.clone()));
                }
            }
            for target in alternatives {
                add(target.clone());
            }
        }
        BuildChoice::Fascination | BuildChoice::FatalMethod => {
            let selector = if choice == BuildChoice::Fascination {
                NecromancerSelector::GrimFascination
            } else {
                NecromancerSelector::FatalMethod
            };
            add(Target::Condition(BuildCondition::Selection(
                Selection::NecromancerOption {
                    selector,
                    option: reference(),
                },
            )));
        }
        BuildChoice::Mystery => add(Target::Condition(BuildCondition::Selection(
            Selection::AnyOracleMystery,
        ))),
        BuildChoice::Patron | BuildChoice::Bloodline => {
            for value in traditions(route, data, published) {
                let selector = if choice == BuildChoice::Bloodline {
                    TraditionSelector::SorcererBloodline
                } else {
                    TraditionSelector::WitchPatron
                };
                add(Target::Condition(BuildCondition::Selection(
                    Selection::Tradition {
                        selector,
                        any_of: vec![value],
                    },
                )));
            }
            for target in alternatives {
                add(target.clone());
            }
        }
        _ => {}
    }
    result
}

/// A bound Assurance selection contributes to the same-skill prerequisite.
/// The separate Expert proficiency requirement is deliberately not inferred.
pub fn assurance_skills(grant: &Grant, receipt: &Receipt) -> Option<Vec<String>> {
    let mut skills = vec![];
    for choice in &receipt.declaration.as_ref()?.choices {
        let values = match choice {
            GrantChoice::Literal { flag, value } if flag == "assurance" => {
                std::slice::from_ref(value)
            }
            GrantChoice::FromChoice {
                flag,
                producer,
                values,
            } if flag == "assurance" => {
                let prompt = grant.prompts.iter().find(|p| p.producer == *producer)?;
                let Domain::Literals(literals) = &prompt.domain else {
                    return None;
                };
                if !values
                    .iter()
                    .all(|v| literals.iter().flatten().any(|x| x.value == *v))
                {
                    return None;
                }
                values.as_slice()
            }
            _ => continue,
        };
        for value in values {
            let name = super::STANDARD_SKILLS
                .iter()
                .find(|name| name.eq_ignore_ascii_case(value))?;
            if matches!(
                *name,
                "Arcana"
                    | "Crafting"
                    | "Medicine"
                    | "Nature"
                    | "Occultism"
                    | "Religion"
                    | "Society"
            ) {
                skills.push((*name).to_owned());
            }
        }
    }
    Some(skills)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(choice: BuildChoice, mode: Terms) -> Decision {
        Decision {
            choice: Some(choice),
            mode,
            positions: vec![0],
            picks: 1,
            via: None,
            level: None,
        }
    }

    fn faith(kind: FaithKind) -> Member {
        Member {
            families: vec![BuildChoice::Deity],
            faith: Some(Faith {
                kind,
                skills: vec!["Crafting".into()],
                heal: true,
                harm: false,
                holy: true,
                unholy: false,
                mandatory: false,
            }),
            ..Default::default()
        }
    }

    #[test]
    fn avenger_can_worship_torag_without_gaining_his_font_or_sanctification() {
        let torag = RecordKey::parse("deities:sZrdzh0ANQnZGXJb").unwrap();
        let angradd = RecordKey::parse("deities:Xb1N5YfxboJH26Jh").unwrap();
        let provider = RecordKey::parse("classfeatures:ONKUKCdsbGwhVoUb").unwrap();
        let avenger = route(BuildChoice::Deity, Terms::Patron);
        let data = faith(FaithKind::Deity);
        let links = consequences(&provider, &avenger, &torag, &data, &[], &[]);
        let religion = |requirement| Target::Condition(BuildCondition::Divine(requirement));
        let worship = |record_key| {
            religion(Divine::Worships {
                deity: ConditionReference { record_key },
            })
        };
        let font = DivineFont::Heal;
        assert!(links.contains(&worship(torag.clone())));
        assert!(links.contains(&religion(Divine::DeityOffersFont { font })));
        assert!(links.contains(&Target::Trained("Crafting".into())));
        assert!(!links.contains(&Target::Trained("Athletics".into())));
        assert!(!links.contains(&religion(Divine::HasFont { font })));
        assert!(!links.contains(&religion(Divine::IsSanctified {
            sanctification: Sanctification::Holy
        })));
        assert!(supports(
            &Target::Individual,
            &provider,
            &avenger,
            &torag,
            Some(&data),
            &[]
        ));
        assert!(!supports(
            &worship(angradd),
            &provider,
            &avenger,
            &torag,
            Some(&data),
            &[]
        ));
        for kind in [FaithKind::Pantheon, FaithKind::Covenant] {
            assert!(!supports(
                &Target::Individual,
                &provider,
                &avenger,
                &torag,
                Some(&faith(kind)),
                &[]
            ));
        }
        for link in links {
            assert_eq!(Target::from_key(&link.key().unwrap()), Some(link.clone()));
            assert!(supports(
                &link,
                &provider,
                &avenger,
                &torag,
                Some(&data),
                &[]
            ));
        }
        for mode in [Terms::ExistingDeity, Terms::Secondary] {
            assert!(
                consequences(
                    &provider,
                    &route(BuildChoice::Deity, mode),
                    &torag,
                    &data,
                    &[],
                    &[]
                )
                .is_empty()
            );
        }
    }

    #[test]
    fn necromancer_methods_and_fascinations_require_the_exact_selector() {
        let provider = RecordKey::parse("classes:Necromancer00001").unwrap();
        let member = RecordKey::parse("classfeatures:Method0000000001").unwrap();
        let method = route(BuildChoice::FatalMethod, Terms::Standard);
        let data = Member {
            families: vec![BuildChoice::FatalMethod],
            ..Default::default()
        };
        let target = |selector| {
            Target::Condition(BuildCondition::Selection(Selection::NecromancerOption {
                selector,
                option: ConditionReference {
                    record_key: member.clone(),
                },
            }))
        };
        let links = consequences(&provider, &method, &member, &data, &[], &[]);
        assert_eq!(links, [target(NecromancerSelector::FatalMethod)]);
        assert!(!supports(
            &target(NecromancerSelector::GrimFascination),
            &provider,
            &method,
            &member,
            Some(&data),
            &[]
        ));
    }

    #[test]
    fn only_the_class_with_a_separate_benefit_gets_a_font() {
        let torag = RecordKey::parse("deities:sZrdzh0ANQnZGXJb").unwrap();
        let class = RecordKey::parse("classes:EizrWvUPMS67Pahd").unwrap();
        let dedication = RecordKey::parse("feats-srd:smCDaPlpRDA47xjK").unwrap();
        let cleric = route(BuildChoice::Deity, Terms::Devotion);
        let member = faith(FaithKind::Deity);
        let possession = Target::Condition(BuildCondition::Divine(Divine::HasFont {
            font: DivineFont::Heal,
        }));
        for (provider, extra, expected) in [
            (&class, &[][..], false),
            (&dedication, std::slice::from_ref(&possession), false),
            (&class, std::slice::from_ref(&possession), true),
        ] {
            let links = consequences(provider, &cleric, &torag, &member, extra, &[]);
            assert_eq!(links.contains(&possession), expected);
            assert!(links.contains(&Target::Trained("Crafting".into())));
        }
    }

    #[test]
    fn one_bloodline_only_matches_verified_alternatives_for_that_selector() {
        let provider = RecordKey::parse("classfeatures:2goYo6VNbwC6aKF1").unwrap();
        let member = RecordKey::parse("classfeatures:Bloodline1234567").unwrap();
        let data = Member {
            families: vec![BuildChoice::Bloodline],
            tradition: Some("occult".into()),
            ..Default::default()
        };
        let bloodline = route(BuildChoice::Bloodline, Terms::Reduced);
        let selector = TraditionSelector::SorcererBloodline;
        let target = |selector, any_of| {
            Target::Condition(BuildCondition::Selection(Selection::Tradition {
                selector,
                any_of,
            }))
        };
        let single = target(selector, vec![SpellTradition::Occult]);
        let group = target(
            selector,
            vec![SpellTradition::Divine, SpellTradition::Occult],
        );
        let alternatives = [
            group.clone(),
            target(selector, vec![SpellTradition::Arcane]),
            target(TraditionSelector::WitchPatron, vec![SpellTradition::Occult]),
        ];
        let expected = [single, group];
        assert_eq!(
            consequences(&provider, &bloodline, &member, &data, &alternatives, &[]),
            expected
        );
        let borrowed = route(BuildChoice::Bloodline, Terms::Borrowed);
        assert!(consequences(&provider, &borrowed, &member, &data, &alternatives, &[]).is_empty());
        let variable = Member {
            tradition: None,
            ..data
        };
        let links = |route: &Decision, selection| {
            let term = training::Training {
                family: BuildChoice::Bloodline,
                name: "Occultism".into(),
                selection,
            };
            consequences(&provider, route, &member, &variable, &alternatives, &[term])
        };
        let named = training::Selection::Tradition("occult".into());
        assert_eq!(links(&bloodline, named.clone()), expected);
        assert!(links(&borrowed, named).is_empty());
        assert!(links(&bloodline, training::Selection::Fixed).is_empty());
        assert!(links(&bloodline, training::Selection::Tradition("unknown".into())).is_empty());
    }

    #[test]
    fn assurance_binds_the_producer_and_retains_only_recall_knowledge_options() {
        let mut grant:Grant=serde_json::from_value(serde_json::json!({
            "key":"receipt","steps":[],"prompts":[
                {"producer":0,"optional":false,"availability":null,"domain":{"literals":[{"value":"arcana"},{"value":"athletics"},{"value":"nature"}]}}
            ]
        })).unwrap();
        let receipt:Receipt=serde_json::from_value(serde_json::json!({
            "target":"feats-srd:W6Gl9ePmItfDHji0","field":"/system/rules/2/uuid","lane":"declared","role":"automatic",
            "declaration":{"evaluation":"on_grant","choices":[{"kind":"from_choice","flag":"assurance","producer":0,"values":["arcana","athletics","nature"]}]}
        })).unwrap();
        assert_eq!(
            assurance_skills(&grant, &receipt).unwrap(),
            ["Arcana", "Nature"]
        );
        grant.prompts[0].producer = 1;
        assert_eq!(assurance_skills(&grant, &receipt), None);
        grant.prompts[0].producer = 0;
        let Domain::Literals(values) = &mut grant.prompts[0].domain else {
            unreachable!()
        };
        values.pop();
        assert_eq!(assurance_skills(&grant, &receipt), None);
    }

    #[test]
    fn condition_keys_validate_canonical_form_and_context_owner() {
        use atlas_domain::CountRequirement;
        let owner = RecordKey::parse(INDIVIDUAL_OWNER).unwrap();
        let count = BuildCondition::Selection(Selection::KineticElementCount {
            count: CountRequirement::AtLeast { count: 2 },
        });
        assert!(super::super::build_condition_key(count.clone(), Some(owner.clone())).is_err());
        let key = super::super::build_condition_key(count.clone(), None).unwrap();
        assert_eq!(
            super::super::build_condition(&key),
            Some((count.clone(), None))
        );
        let relative = BuildCondition::Fact(atlas_domain::BuildFact::Count {
            subjects: atlas_domain::CountedBuildFacts::OtherArchetypeClassFeats {
                dedication: "feats-srd:Dedication000001".parse().unwrap(),
                candidate: owner.clone(),
            },
            count: CountRequirement::AtLeast { count: 2 },
        });
        assert!(super::super::build_condition_key(relative.clone(), None).is_err());
        let scoped =
            super::super::build_condition_key(relative.clone(), Some(owner.clone())).unwrap();
        assert_eq!(
            super::super::build_condition(&scoped),
            Some((relative, Some(owner.clone())))
        );
        assert_eq!(Target::from_key(&key), Some(Target::Condition(count)));
        assert!(Target::from_key(&scoped).is_none());
        assert!(super::super::build_condition(&format!(" {key}")).is_none());
        assert!(
            super::super::build_condition_key(
                BuildCondition::Divine(Divine::FollowsADeity),
                Some(owner)
            )
            .is_err()
        );
    }
}
