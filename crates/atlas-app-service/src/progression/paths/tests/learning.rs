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
            let change = match spell.effect {
                SpellAdvancementEffect::Contribution { rule } => rule.operation.change(),
                SpellAdvancementEffect::Adaptation { effect } => effect.change(),
                _ => return None,
            };
            Some((change, outcome.spell_input.clone()))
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
    assert!(
        matches!(rules(&atlas, mage, chosen.visit_scope.as_deref()).as_slice(),
        [(SpellChange::Repertoire, Some(ProgressionSpellInputView::AncestryInnate {
             source,spell,receipt:Some(award),offer:None,condition:None
        }))] if source.to_string()=="heritages:gf2CfXocpIQgRsCY"
            && spell.to_string()=="spells-srd:0zU8CPejjQFnhZFI" && &award.target==spell && award.spell.is_some())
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
                matches!(s.source.effect.pick(), Some(rule)
                if rule.learned_rank == atlas_domain::SpellRank::Exact{rank:1})
            })
            .expect("rank one");
        assert!(
            offers.all(|(_, s)| s.source.tradition.unwrap().as_str() == expected),
            "{value}"
        );
        let members = super::spells::searched_members(&atlas, link);
        let member = members.first().unwrap();
        let reverse = atlas.graph(
            &member.navigation.record_key,
            member.actions[0].visit_scope.as_deref(),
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
        counts.insert(value, members.len());
    }
    assert_ne!(counts["Arcane"], counts["Divine"]);
    assert!(counts["Fey"] > counts["Primal"]);
}

mod innate;

#[test]
#[ignore = "requires pinned full index"]
fn summoner_archetype_fey_options_share_the_primal_pick_and_require_the_initial_ability() {
    use atlas_domain::SpellListFilter;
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
                let Some(rule) = spell.source.effect.pick() else {
                    panic!()
                };
                if rule.filter == SpellListFilter::FeyGift {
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

#[test]
#[ignore = "requires pinned full index"]
fn another_focus_spell_excludes_the_exact_prior_member() {
    let atlas = Atlas::open();
    let owner = "feats-srd:NM5a1tF0OW5mVYdR";
    let all = super::dependent_spells::grants(&atlas, owner, None);
    assert_eq!(all.len(), 2);
    for (prior, remaining) in [
        ("spells-srd:9BGEf9Sv5rgNBCk0", "Shadow Jump"),
        ("spells-srd:5ttAVJbWg2GVKmrN", "Dance of Darkness"),
    ] {
        let selected = atlas
            .context(owner, None, Some(("focus-spell", Set, prior)))
            .unwrap();
        let grants =
            super::dependent_spells::grants(&atlas, owner, selected.visit_scope.as_deref());
        assert_eq!(grants.len(), 1);
        assert!(grants.iter().any(|g| g == remaining));
    }
}
#[test]
#[ignore = "requires pinned full index"]
fn ancestry_innate_keeps_shared_uses_separate_from_lasting_grants() {
    use atlas_domain::{InnateUses, SpellBenefit, SpellDuration};
    let atlas = Atlas::open();
    let mage = "feats-srd:YNk0BekymS3bBvCT";
    let source = atlas
        .context(
            mage,
            None,
            Some(("innate-source", Set, "feats-srd:0UhGmal2reVQVhpQ")),
        )
        .unwrap();
    for (target, expected) in [
        ("spells-srd:BBvV7qoXGdw09q1C", InnateUses::AtWill),
        ("spells-srd:qvwIwJ9QBihy8R0t", InnateUses::SharedDaily),
        ("spells-srd:9F4qWQ1ITWFSNDiz", InnateUses::SharedDaily),
        ("spells-srd:YIMampGpij4Y30yE", InnateUses::SharedDaily),
    ] {
        let chosen = atlas
            .context(
                mage,
                source.visit_scope.as_deref(),
                Some(("innate-spell", Set, target)),
            )
            .unwrap();
        let rows = rules(&atlas, mage, chosen.visit_scope.as_deref());
        let [
            (
                _,
                Some(ProgressionSpellInputView::AncestryInnate {
                    receipt: Some(award),
                    ..
                }),
            ),
        ] = rows.as_slice()
        else {
            panic!("{rows:?}")
        };
        let cleared = atlas
            .context(
                mage,
                chosen.visit_scope.as_deref(),
                Some(("innate-source", Clear, "")),
            )
            .unwrap();
        assert!(
            rules(&atlas, mage, cleared.visit_scope.as_deref())
                .iter()
                .all(|(_, input)| input.is_none())
        );
        let resumed = atlas
            .context(
                mage,
                cleared.visit_scope.as_deref(),
                Some(("innate-source", Set, "feats-srd:0UhGmal2reVQVhpQ")),
            )
            .unwrap();
        let restored = atlas
            .context(
                mage,
                resumed.visit_scope.as_deref(),
                Some(("innate-spell", Set, target)),
            )
            .unwrap();
        assert_eq!(rules(&atlas, mage, restored.visit_scope.as_deref()), rows);
        assert_eq!(award.target.to_string(), target);
        let duration = if expected == InnateUses::SharedDaily {
            SpellDuration::OneCast
        } else {
            SpellDuration::Lasting
        };
        assert!(
            matches!(award.spell,Some(SpellBenefit::Innate{uses,duration:d,..}) if uses==expected&&d==duration)
        );
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn adaptive_adept_tracks_the_earlier_list_and_clears_a_conflicting_edit() {
    let atlas = Atlas::open();
    let owner = "feats-srd:DBWfPOYZaupwo3rz";
    let pick = |scope: Option<&str>, input: &str, value: &str| {
        atlas.context(owner, scope, Some((input, Set, value)))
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
    let changed = pick(third.visit_scope.as_deref(), "class-tradition", "arcane").unwrap();
    assert!(changed.cleared.iter().any(|s| s == "Ignition"));
    for partial in [&first, &changed] {
        assert_eq!(
            rules(&atlas, owner, partial.visit_scope.as_deref())
                .iter()
                .filter(|(change, _)| *change == SpellChange::LearnPermission)
                .count(),
            3
        );
    }
    let ProgressionResult::Overview(view) = atlas.record(
        owner,
        third.visit_scope.as_deref(),
        ProgressionRead::Overview {
            include_entry_requirements: true,
            include_ancestry_evidence: true,
            include_first_pool: false,
            include_workspace_header: true,
        },
    ) else {
        panic!()
    };
    let steps = view
        .choices
        .iter()
        .filter_map(|link| link.step.as_ref()?.spell.as_ref())
        .collect::<Vec<_>>();
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].source.tradition, Some(SpellTradition::Arcane));
    assert_eq!(third.option_count, Some(steps[0].structural_count));
    for (mode, allowed, excluded) in [
        ("prepared", SpellChange::Preparation, SpellChange::Swap),
        ("repertoire", SpellChange::Swap, SpellChange::Preparation),
    ] {
        let edited = pick(third.visit_scope.as_deref(), "spellcasting-mode", mode).unwrap();
        let result = rules(&atlas, owner, edited.visit_scope.as_deref());
        assert!(result.iter().any(|(kind, _)| *kind == allowed));
        assert!(!result.iter().any(|(kind, _)| *kind == excluded));
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn earlier_innate_tradition_binds_every_rank_and_excludes_repeats() {
    let atlas = Atlas::open();
    for (owner, input, answer, expected, list) in [
        (
            "feats-srd:YtfmSKoUFjnqEH0T",
            "innate-tradition",
            "divine",
            3,
            SpellTradition::Divine,
        ),
        (
            "feats-srd:YtfmSKoUFjnqEH0T",
            "previous-innate-tradition",
            "divine",
            3,
            SpellTradition::Occult,
        ),
        (
            "feats-srd:KgiYiDz1lWoBMRlF",
            "earlier-innate-feat",
            "feats-srd:Pat4H0VbmApblZxc",
            1,
            SpellTradition::Arcane,
        ),
        (
            "feats-srd:KgiYiDz1lWoBMRlF",
            "earlier-innate-feat",
            "feats-srd:3NZSRyoulnzsi3sn",
            1,
            SpellTradition::Primal,
        ),
    ] {
        let path = atlas
            .context(owner, None, Some((input, Set, answer)))
            .unwrap();
        let ProgressionResult::Overview(view) = atlas.record(
            owner,
            path.visit_scope.as_deref(),
            ProgressionRead::Overview {
                include_entry_requirements: true,
                include_ancestry_evidence: true,
                include_first_pool: false,
                include_workspace_header: true,
            },
        ) else {
            panic!()
        };
        let lists = view
            .choices
            .iter()
            .filter_map(|l| l.step.as_ref()?.spell.as_ref()?.source.tradition)
            .collect::<Vec<_>>();
        assert_eq!(lists, vec![list; expected]);
    }
    let greater = "feats-srd:cIClNoUqtX2SGWfz";
    let base = atlas
        .context(
            greater,
            None,
            Some(("base-innate-traditions", Add, "divine")),
        )
        .unwrap();
    assert!(
        atlas
            .context(
                greater,
                base.visit_scope.as_deref(),
                Some(("previous-innate-tradition", Set, "divine"))
            )
            .is_err()
    );
    let both = atlas
        .context(
            greater,
            base.visit_scope.as_deref(),
            Some(("base-innate-traditions", Add, "occult")),
        )
        .unwrap();
    let repeated = atlas
        .context(
            greater,
            both.visit_scope.as_deref(),
            Some(("previous-innate-tradition", Set, "divine")),
        )
        .unwrap();
    for (selection, list) in [
        (&base, SpellTradition::Divine),
        (&repeated, SpellTradition::Occult),
    ] {
        let ProgressionResult::Overview(view) = atlas.record(
            greater,
            selection.visit_scope.as_deref(),
            ProgressionRead::Overview {
                include_entry_requirements: true,
                include_ancestry_evidence: true,
                include_first_pool: false,
                include_workspace_header: true,
            },
        ) else {
            panic!()
        };
        let offers: Vec<_> = view
            .choices
            .iter()
            .filter(|l| l.step.as_ref().is_some_and(|s| s.spell.is_some()))
            .collect();
        assert_eq!(offers.len(), 3);
        for link in offers {
            assert_eq!(
                link.step
                    .as_ref()
                    .unwrap()
                    .spell
                    .as_ref()
                    .unwrap()
                    .source
                    .tradition,
                Some(list)
            );
            let opened = atlas
                .edit(link.subject.clone(), link.visit_scope.as_deref(), None)
                .unwrap();
            assert_eq!(opened.option_count, link.option_count);
        }
    }
    let owner = "feats-srd:KgiYiDz1lWoBMRlF";
    assert!(
        atlas
            .context(owner, None, Some(("earlier-innate-feat", Set, owner)))
            .is_err()
    );
}

#[test]
#[ignore = "requires pinned full index"]
fn excluding_a_focus_pick_preserves_an_independent_grant_of_the_same_spell() {
    use atlas_record::progression::SpellDependency;
    let reader = crate::progression::qualification_audit::audit_reader(
        std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into(),
    );
    let owner = RecordKey::parse("feats-srd:NM5a1tF0OW5mVYdR").unwrap();
    let mut grants = reader
        .checked_progression_grants(&owner, atlas_search::SourceRelationshipDirection::Outgoing)
        .unwrap();
    let prior = grants[0].award.receipt.clone();
    let key = prior.target.clone();
    // Same target and focus role. The second contribution belongs to a
    // different earlier decision, so it must survive this exclusion.
    let source = RecordKey::parse("feats-srd:tha0L3Z6608JrUwN").unwrap();
    let mut independent = grants[0].award.clone();
    independent.receipt.occurrence = Some("independent".into());
    let alternate = RecordKey::parse("feats-srd:Pat4H0VbmApblZxc").unwrap();
    independent
        .proof
        .spell_selection
        .as_mut()
        .unwrap()
        .suppliers = vec![alternate.clone()];
    use atlas_domain::{ActivationCondition as When, GuardTest};
    let Some(When::Not(guard)) = &mut independent.condition else {
        panic!()
    };
    let When::Test(GuardTest::PriorSelection { providers, .. }) = guard.as_mut() else {
        panic!()
    };
    *providers = vec![alternate.to_string()];
    let other = independent.receipt.clone();
    grants[1].award = independent;
    let input = SpellDependency::ExcludeEarlier {
        source,
        spells: vec![key.clone()],
    };
    assert!(input.governs(&grants[0].award));
    assert!(!input.governs(&grants[1].award));
    let mut filter = super::super::contributions::Contributions::default();
    let mut excluded = Default::default();
    filter.filter_named(grants, [(key.clone(), vec![&input])].into(), &mut excluded);
    assert!(!filter.permits_receipt(&prior));
    assert!(filter.permits_receipt(&other));
    assert!(!excluded.contains(&key));
}

#[test]
#[ignore = "requires pinned full index"]
fn independent_spell_offers_consume_only_their_own_prior_answers() {
    use super::super::offers::Inputs;
    use crate::progression::{choices::ChoiceProjection, qualification_audit::audit_reader};
    let db = audit_reader(std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into());
    let owner = RecordKey::parse("feats-srd:DBWfPOYZaupwo3rz").unwrap();
    let innate = RecordKey::parse("feats-srd:YtfmSKoUFjnqEH0T").unwrap();
    let bard = RecordKey::parse("classfeatures:fEOj0eOBe34qYdAa").unwrap();
    // Compose two real dependencies and one independent grant under a
    // single provider. Only their coexistence is synthetic.
    let mut visit = ChoiceProjection::focused(&db, Some(&owner), false).unwrap();
    let deps = db
        .spell_selector(&innate)
        .unwrap()
        .unwrap()
        .dependencies
        .clone();
    std::sync::Arc::make_mut(&mut visit.catalog.spells)
        .get_mut(&owner)
        .unwrap()
        .dependencies
        .extend(deps);
    let mut offers = db
        .immediate_spell_offers(&[owner.clone(), innate.clone(), bard.clone()].into())
        .unwrap();
    let mut seen = BTreeSet::new();
    for offer in &mut offers {
        let original = std::mem::replace(&mut offer.provider, owner.clone());
        let Advancement::Spell(stage) = &offer.spell.as_ref().unwrap().advancement else {
            continue;
        };
        let tradition = stage.tradition.unwrap();
        let capture =
            |visit: &ChoiceProjection<'_>| Inputs::from_offer(visit, offer, None).unwrap();
        visit.answers = [
            ("class-tradition".into(), ["divine".into()].into()),
            ("alternate-tradition".into(), ["arcane".into()].into()),
            ("innate-tradition".into(), ["divine".into()].into()),
        ]
        .into();
        let both = capture(&visit);
        if original == owner {
            assert_eq!(both.is_some(), tradition == SpellTradition::Arcane);
            visit.answers.remove("innate-tradition");
        } else if original == innate {
            assert_eq!(both.is_some(), tradition == SpellTradition::Divine);
            visit.answers.remove("class-tradition");
            visit.answers.remove("alternate-tradition");
        } else {
            assert!(both.as_ref().unwrap().empty());
            visit.answers.clear();
        }
        assert!(both == capture(&visit));
        if let Some(actual) = both {
            if original != bard {
                assert!(!actual.empty())
            }
            seen.insert(original);
        }
    }
    assert_eq!(seen, [owner, innate, bard].into());
}
