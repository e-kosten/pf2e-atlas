//! Replay through the public edit path. A prior answer may constrain later
//! prompts but never becomes a saved spell or a permanent grant.
use super::*;
use atlas_domain::{Advancement, Effect, SpellAdvancementEffect, SpellChange, SpellTradition};

fn notes(atlas: &Atlas, owner: &str, scope: Option<&str>) -> Vec<String> {
    atlas
        .graph(owner, scope, ProgressionPathDirection::Outgoing)
        .links
        .into_iter()
        .filter_map(|link| match link.route {
            ProgressionPathAccessView::Relation(route) => Some(route.notes),
            _ => None,
        })
        .flatten()
        .collect()
}

fn rules(
    atlas: &Atlas,
    owner: &str,
    scope: Option<&str>,
) -> Vec<(SpellChange, Option<ProgressionSpellInputView>)> {
    atlas
        .graph(owner, scope, ProgressionPathDirection::Outgoing)
        .links
        .iter()
        .filter_map(|link| {
            let ProgressionPathAccessView::Relation(route) = &link.route else {
                return None;
            };
            let ProgressionPathAccessKind::Effect { outcome } = &route.kind else {
                return None;
            };
            let Effect::Advancement(stage) = &outcome.effect else {
                return None;
            };
            let Advancement::Spell(spell) = stage.as_ref() else {
                return None;
            };
            let SpellAdvancementEffect::Rule { rule } = spell.effect else {
                return None;
            };
            Some((rule.change, outcome.spell_input.clone()))
        })
        .collect()
}

#[test]
#[ignore = "requires pinned full index"]
fn prior_preparation_sources_bind_only_the_archetypes_eligible_slots() {
    use atlas_domain::{
        SpellChange::{Capacity, Preparation},
        SpellPool::{BondedApparition, DeitySpells},
    };
    let atlas = Atlas::open();
    for (owner, change, pool) in [
        ("feats-srd:gc24C5CyWgqn1Lbl", Preparation, DeitySpells),
        ("feats-srd:l64p70oQ6a3AtMq9", Preparation, BondedApparition),
        ("feats-srd:rmmqfzs9XYR9XDok", Capacity, BondedApparition),
        ("feats-srd:5hFFM5TmhKYSQwtG", Preparation, BondedApparition),
    ] {
        let open = atlas.context(owner, None, None).unwrap();
        let question = open
            .controls
            .iter()
            .find(|q| q.key == "preparation-source")
            .unwrap_or_else(|| panic!("missing preparation choice at {owner}"));
        assert!(question.total > 1);
        let option = question.options.first().unwrap();
        let prior = atlas
            .context(owner, None, Some((&question.key, Set, &option.key)))
            .unwrap();
        assert_eq!(
            rules(&atlas, owner, prior.visit_scope.as_deref()),
            [(
                change,
                Some(ProgressionSpellInputView::PreparationSource {
                    source: RecordKey::parse(&option.key).unwrap(),
                    pool,
                })
            )]
        );
        assert_eq!(rules(&atlas, owner, None), [(change, None)]);
        assert!(
            notes(&atlas, owner, prior.visit_scope.as_deref())
                .iter()
                .any(|s| s.contains(&option.title))
        );
    }
}

#[test]
#[ignore = "requires pinned full index"]
fn eidolon_tradition_rebinds_the_spells_and_the_matching_skill() {
    let atlas = Atlas::open();
    let dragon = "classfeatures:JttI3raKFGG4C8up";
    let mut scope = None;
    for choice in ["arcane", "divine", "occult", "primal"] {
        let selected = atlas
            .context(
                dragon,
                scope.as_deref(),
                Some(("eidolon-tradition", Set, choice)),
            )
            .unwrap();
        scope = selected.visit_scope.clone();
        let page = atlas.graph(dragon, scope.as_deref(), ProgressionPathDirection::Outgoing);
        let mut spells = vec![];
        let mut skills = vec![];
        for link in &page.links {
            let ProgressionPathAccessView::Relation(route) = &link.route else {
                continue;
            };
            let ProgressionPathAccessKind::Effect { outcome } = &route.kind else {
                continue;
            };
            match &outcome.effect {
                atlas_domain::Effect::Advancement(stage) => {
                    if let atlas_domain::Advancement::Spell(spell) = stage.as_ref() {
                        spells.push(spell.tradition.unwrap().as_str());
                    }
                }
                atlas_domain::Effect::Proficiency(entry) => {
                    if let Some(atlas_domain::ProficiencyDecision::OptionLabel {
                        tradition: Some(tradition),
                        ..
                    }) = &entry.decision
                    {
                        skills.push(tradition.as_str());
                    }
                }
                _ => {}
            }
        }
        assert_eq!(spells, [choice]);
        assert_eq!(skills, [choice]);
        let feature = page
            .decisions
            .unwrap()
            .choices
            .into_iter()
            .find(|link| link.title == "Summoner Spellcasting")
            .unwrap();
        let known = atlas
            .context(id(&feature.subject), feature.visit_scope.as_deref(), None)
            .unwrap();
        assert_eq!(known.controls[0].selected[0].title, "Dragon Eidolon");
        assert_eq!(known.controls[1].selected[0].key, choice);
    }
    assert!(
        atlas
            .context(
                dragon,
                scope.as_deref(),
                Some(("eidolon-tradition", Set, "sonic"))
            )
            .is_err()
    );
}

#[test]
#[ignore = "requires pinned full index"]
fn off_list_and_innate_selections_are_bound_to_the_exact_previous_source() {
    let atlas = Atlas::open();
    let adapted = "feats-srd:X9tKWtQrAcmn26Nv";
    let pick = |scope: Option<&str>, input: &str, value: &str| {
        atlas.context(adapted, scope, Some((input, Set, value)))
    };
    let first = pick(None, "class-tradition", "divine").unwrap();
    assert!(
        pick(
            first.visit_scope.as_deref(),
            "alternate-tradition",
            "divine"
        )
        .is_err()
    );
    let second = pick(
        first.visit_scope.as_deref(),
        "alternate-tradition",
        "arcane",
    )
    .unwrap();
    let third = pick(
        second.visit_scope.as_deref(),
        "alternate-cantrip",
        "spells-srd:6DfLZBl8wKIV03Iq",
    )
    .unwrap();
    let witness = ProgressionSpellInputView::OtherTradition {
        source: RecordKey::parse(adapted).unwrap(),
        spell: RecordKey::parse("spells-srd:6DfLZBl8wKIV03Iq").unwrap(),
        from: SpellTradition::Arcane,
        cast_as: SpellTradition::Divine,
    };
    for (mode, expected, excluded) in [
        ("repertoire", SpellChange::Swap, SpellChange::Preparation),
        ("prepared", SpellChange::Preparation, SpellChange::Swap),
    ] {
        let active = pick(third.visit_scope.as_deref(), "spellcasting-mode", mode).unwrap();
        let rows = rules(&atlas, adapted, active.visit_scope.as_deref());
        let display = notes(&atlas, adapted, active.visit_scope.as_deref());
        let expected_text = if mode == "repertoire" {
            "Replace one cantrip in your repertoire with Ignition."
        } else {
            "You can prepare Ignition using the divine tradition."
        };
        assert!(display.iter().any(|s| s == expected_text), "{display:?}");
        assert!(
            rows.contains(&(expected, Some(witness.clone()))),
            "{rows:?}"
        );
        assert!(
            !rows.iter().any(|(change, _)| *change == excluded),
            "{rows:?}"
        );
    }
    let changed = pick(third.visit_scope.as_deref(), "class-tradition", "arcane").unwrap();
    assert!(changed.cleared.iter().any(|s| s == "Ignition"));
    for scope in [None, changed.visit_scope.as_deref()] {
        assert!(
            rules(&atlas, adapted, scope)
                .iter()
                .all(|(_, input)| input.is_none())
        );
    }
    let mage = "feats-srd:YNk0BekymS3bBvCT";
    let source = atlas
        .context(
            mage,
            None,
            Some(("innate-source", Set, "heritages:gf2CfXocpIQgRsCY")),
        )
        .unwrap();
    let chosen = atlas
        .context(
            mage,
            source.visit_scope.as_deref(),
            Some(("innate-spell", Set, "spells-srd:0zU8CPejjQFnhZFI")),
        )
        .unwrap();
    assert_eq!(
        rules(&atlas, mage, chosen.visit_scope.as_deref()),
        [(
            SpellChange::Repertoire,
            Some(ProgressionSpellInputView::AncestryInnate {
                source: RecordKey::parse("heritages:gf2CfXocpIQgRsCY").unwrap(),
                spell: RecordKey::parse("spells-srd:0zU8CPejjQFnhZFI").unwrap(),
                offer: None,
                condition: None
            })
        )]
    );
    // Figment occurs on both sources. Even an identical member needs a new witness.
    let same_member = atlas
        .context(
            mage,
            chosen.visit_scope.as_deref(),
            Some(("innate-source", Set, "heritages:kXp8qRh5AgtD4Izi")),
        )
        .unwrap();
    assert!(same_member.cleared.iter().any(|s| s == "Figment"));
    let switched = atlas
        .context(
            mage,
            chosen.visit_scope.as_deref(),
            Some(("innate-source", Set, "heritages:RXn2y7QVHVB0XHr8")),
        )
        .unwrap();
    assert!(switched.cleared.iter().any(|s| s == "Figment"));
    assert!(
        atlas
            .context(
                mage,
                switched.visit_scope.as_deref(),
                Some(("innate-spell", Set, "spells-srd:0zU8CPejjQFnhZFI"))
            )
            .is_err()
    );
}

#[test]
#[ignore = "requires pinned full index"]
fn chosen_school_keeps_inherited_and_new_options_in_one_allowance() {
    let atlas = Atlas::open();
    let feat = "feats-srd:UTgVD8LwSjFVMlqc";
    for (school, present, absent) in [
        (
            "classfeatures:Fh5Khtx5bgGpBeOu",
            "Duplicate Foe",
            "Indolent Haze",
        ),
        (
            "classfeatures:cz9fwc6KSkqxD3Nn",
            "Indolent Haze",
            "Duplicate Foe",
        ),
    ] {
        let answer = atlas
            .context(feat, None, Some(("chosen-sin", Set, school)))
            .unwrap();
        let options = super::dependent_spells::grants(&atlas, feat, answer.visit_scope.as_deref());
        for name in [present, "Contingency", "Spell Riposte", "Mystic Armor"] {
            assert!(
                options.iter().any(|title| title == name),
                "{name}: {options:?}"
            );
        }
        assert!(!options.iter().any(|title| title == absent), "{options:?}");
    }
    assert!(
        atlas
            .context(
                feat,
                None,
                Some(("chosen-sin", Set, "classfeatures:GI09dKNZVCPdSGZC"))
            )
            .is_err(),
        "Pride is not an Avenging Runelord option"
    );
}

#[test]
#[ignore = "requires pinned full index"]
fn ancestry_feat_can_supply_a_chosen_innate_cantrip_without_awarding_its_pool() {
    let atlas = Atlas::open();
    let mage = "feats-srd:YNk0BekymS3bBvCT";
    let studious_magic = "feats-srd:jNDjLsqpq13RqzD4";
    let ignition = "spells-srd:6DfLZBl8wKIV03Iq";
    let pool = atlas
        .context(mage, None, Some(("innate-source", Set, studious_magic)))
        .unwrap();
    let choose = |spell: &str| {
        atlas.context(
            mage,
            pool.visit_scope.as_deref(),
            Some(("innate-spell", Set, spell)),
        )
    };
    assert!(
        choose("spells-srd:b515AZlB0sridKSq").is_err(),
        "Calm is not a cantrip"
    );
    let selected = choose(ignition).unwrap();
    let display = notes(&atlas, mage, selected.visit_scope.as_deref());
    assert!(
        display
            .iter()
            .any(|s| s == "Add Ignition from Studious Magic to your repertoire."),
        "{display:?}"
    );
    let selected_rules = rules(&atlas, mage, selected.visit_scope.as_deref());
    assert!(
        matches!(selected_rules.as_slice(), [(SpellChange::Repertoire, Some(
        ProgressionSpellInputView::AncestryInnate { source, spell, offer:Some(_), .. }
    ))] if source.to_string() == studious_magic && spell.to_string() == ignition)
    );
    for scope in [None, pool.visit_scope.as_deref()] {
        assert_eq!(
            rules(&atlas, mage, scope),
            [(SpellChange::Repertoire, None)]
        );
    }
}

#[test]
#[ignore = "requires pinned full index"]
fn summoner_uses_the_selected_eidolon_in_search_and_on_the_return_path() {
    use atlas_app_model::{
        SearchCriteria, SearchPageRequest, SearchResultsRequest, SpellSearchScope,
    };
    let atlas = Atlas::open();
    let key = "classfeatures:gWcN75VNpSZ4FqNb";
    let open = atlas.context(key, None, None).unwrap();
    let prompt = open.controls.iter().find(|q| q.label == "Eidolon").unwrap();
    assert_eq!(prompt.total, 15);
    let choose = |who: &str, scope: Option<&str>| {
        let option = prompt.options.iter().find(|o| o.title == who).unwrap();
        atlas
            .context(key, scope, Some((&prompt.key, Set, &option.key)))
            .unwrap()
    };
    let dragon = choose("Dragon Eidolon", None);
    let nested = dragon
        .controls
        .iter()
        .find(|q| q.key == "eidolon-tradition")
        .unwrap();
    let mut counts = BTreeMap::new();
    for value in ["Arcane", "Divine", "Primal", "Fey"] {
        let selected = if value == "Fey" {
            choose("Fey Eidolon", dragon.visit_scope.as_deref())
        } else {
            let option = nested.options.iter().find(|o| o.title == value).unwrap();
            atlas
                .context(
                    key,
                    dragon.visit_scope.as_deref(),
                    Some((&nested.key, Set, &option.key)),
                )
                .unwrap()
        };
        let expected = if value == "Fey" {
            "primal".to_string()
        } else {
            value.to_lowercase()
        };
        let links = atlas.offers(key, selected.visit_scope.as_deref());
        let mut offers = links
            .iter()
            .filter_map(|link| Some((link, link.step.as_ref()?.spell.as_ref()?)));
        let (link, spell) = offers
            .clone()
            .find(|(_, s)| {
                matches!(s.source.effect, SpellAdvancementEffect::Rule { rule }
                if rule.learned_rank == atlas_domain::SpellRank::Exact{rank:1})
            })
            .expect("rank one");
        assert!(
            offers.all(|(_, s)| s.source.tradition.unwrap().as_str() == expected),
            "{value}"
        );
        let scope = SpellSearchScope {
            artifact_generation: atlas.generation.clone(),
            key: id(&link.subject).to_owned(),
            visit_scope: spell
                .offer_scope
                .clone()
                .or_else(|| link.visit_scope.clone())
                .unwrap(),
        };
        let result = atlas
            .app
            .search_page(
                SearchResultsRequest {
                    spell_offer: Some(scope),
                    include_journal_pages: Some(true),
                    include_summary_definitions: false,
                    result_detail: Default::default(),
                    connection_scope: None,
                    sort: None,
                    ranking: None,
                    search_profile: None,
                    criteria: SearchCriteria::ListRecords {
                        filter: Some(spell.browse.as_ref().unwrap().predicate.clone()),
                    },
                    page: SearchPageRequest {
                        number: 1,
                        size: 100,
                    },
                    expected_artifact_generation: None,
                },
                &ReadExecutionContext::uncancellable(),
            )
            .unwrap()
            .spell_offer
            .unwrap();
        assert_eq!(result.candidates, spell.structural_count);
        assert_eq!(result.source.provider.visit_scope, selected.visit_scope);
        let member = result.members.first().unwrap();
        let reverse = atlas.graph(
            &member.record_key,
            Some(&member.visit_scope),
            ProgressionPathDirection::Incoming,
        );
        let sources = reverse.decisions.unwrap().choices;
        assert_eq!(sources.len(), 1);
        assert_eq!(
            sources[0]
                .step
                .as_ref()
                .unwrap()
                .spell
                .as_ref()
                .unwrap()
                .source
                .tradition,
            spell.source.tradition
        );
        let link = &sources[0];
        let ProgressionSubjectResult::ChoiceOverview {
            active: Some(active),
            ..
        } = atlas
            .subject(
                id(&link.subject),
                link.visit_scope.as_deref(),
                ProgressionSubjectRead::ChoiceOverview { paths_only: false },
            )
            .unwrap()
        else {
            panic!("missing reverse source");
        };
        assert_eq!(active.provider.visit_scope, selected.visit_scope);
        counts.insert(value, result.candidates);
    }
    assert_ne!(counts["Arcane"], counts["Divine"]);
    assert!(counts["Fey"] > counts["Primal"]);
}

mod innate;

#[test]
#[ignore = "requires pinned full index"]
fn summoner_archetype_fey_options_share_the_primal_pick_and_require_the_initial_ability() {
    use atlas_domain::SpellLimit;
    let atlas = Atlas::open();
    for (provider, picks) in [
        ("feats-srd:YY7wmYQ9ccAO8fut", 4),
        ("feats-srd:s6y6JzPW2K8k4m8k", 3),
        ("feats-srd:kPsJIz19viZy8YjO", 2),
    ] {
        let prompt = atlas.context(provider, None, None).unwrap();
        let eidolon = prompt
            .controls
            .iter()
            .find(|q| q.label == "Eidolon")
            .unwrap();
        for (name, fey) in [("Fey Eidolon", true), ("Beast Eidolon", false)] {
            let option = eidolon.options.iter().find(|o| o.title == name).unwrap();
            let selected = atlas
                .context(provider, None, Some((&eidolon.key, Set, &option.key)))
                .unwrap();
            let mut normal = BTreeSet::new();
            let mut extended = BTreeSet::new();
            for link in atlas.offers(provider, selected.visit_scope.as_deref()) {
                let Some(spell) = link.step.and_then(|s| s.spell) else {
                    continue;
                };
                assert_eq!(spell.source.tradition, Some(SpellTradition::Primal));
                let SpellAdvancementEffect::Rule { rule } = spell.source.effect else {
                    panic!()
                };
                if rule.limit == SpellLimit::FeyGift {
                    assert!(
                        spell
                            .access_qualification
                            .unwrap()
                            .contains("Initial Eidolon Ability")
                    );
                    extended.insert(spell.address);
                } else {
                    normal.insert(spell.address);
                }
            }
            assert_eq!(normal.len(), picks, "{provider} {name}");
            if fey {
                assert_eq!(normal, extended);
            } else {
                assert!(extended.is_empty());
            }
        }
    }
}
