use super::*;
mod priors;
mod spells;
use crate::{AppServiceRetrievalMode, AtlasAppService, ReadExecutionContext};
use ProgressionInputOperation::{Add, Clear, Remove, Set};
const AMBITION: &str = "feats-srd:PodajLVxqYSAqVox";
const PARAGON: &str = "feats-srd:m7KjpkAAh9PptJsY";
const PSI: &str = "feats-srd:HkbP5zbN2meRiP7w";
struct Atlas {
    app: AtlasAppService,
    generation: String,
}
impl Atlas {
    fn open() -> Self {
        let path = std::path::PathBuf::from(std::env::var_os("ATLAS_AUDIT_INDEX").unwrap());
        let runtime = atlas_runtime::AtlasRuntime::resolve(atlas_runtime::AtlasRuntimeOptions {
            overrides: atlas_runtime::AtlasPathOverrides {
                index_path: Some(path.clone()),
                ..Default::default()
            },
            ..Default::default()
        })
        .unwrap();
        let app = AtlasAppService::from_runtime(
            runtime.into(),
            AppServiceRetrievalMode::OnDemandNoQueryInference,
        )
        .unwrap();
        let generation = super::super::qualification_audit::audit_reader(path)
            .artifact_generation()
            .unwrap();
        Self { app, generation }
    }
    fn subject(
        &self,
        key: &str,
        scope: Option<&str>,
        read: ProgressionSubjectRead,
    ) -> AppServiceResult<ProgressionSubjectResult> {
        let r = self.app.progression_subject(
            ProgressionSubjectRequest {
                key: key.into(),
                visit_scope: scope.map(str::to_owned),
                artifact_generation: self.generation.clone(),
                include_build_choices: true,
                include_option_counts: true,
                read,
            },
            &ReadExecutionContext::uncancellable(),
        )?;
        assert_eq!(r.visit_scope.as_deref(), scope);
        Ok(r.result)
    }
    fn record(&self, key: &str, scope: Option<&str>, read: ProgressionRead) -> ProgressionResult {
        self.app
            .record_progression(
                ProgressionRequest {
                    record_key: key.into(),
                    visit_scope: scope.map(str::to_owned),
                    artifact_generation: self.generation.clone(),
                    include_build_choices: true,
                    include_option_counts: true,
                    omit_companion_acquisition: true,
                    browse_selections: true,
                    list_page: true,
                    include_prerequisite_branches: false,
                    read,
                },
                &ReadExecutionContext::uncancellable(),
            )
            .unwrap()
            .result
    }
    fn context(
        &self,
        key: &str,
        scope: Option<&str>,
        change: Option<(&str, ProgressionInputOperation, &str)>,
    ) -> AppServiceResult<Box<ProgressionPathContextView>> {
        let edit = change.map(|(input, operation, value)| ProgressionInputEdit {
            input: input.into(),
            operation,
            value: (operation != Clear).then(|| value.into()),
        });
        let subject = ProgressionSubject::Record {
            record_key: key.into(),
        };
        let ProgressionSubjectResult::PathContext { context } = self.subject(
            key,
            scope,
            ProgressionSubjectRead::PathContext {
                subject,
                edit,
                membership_offset: None,
            },
        )?
        else {
            unreachable!()
        };
        Ok(context)
    }
    fn verify(&self, key: &str, context: &ProgressionPathContextView, total: usize) {
        let scope = context.visit_scope.as_deref();
        assert_eq!(context.option_count, Some(total), "{key} {scope:?}");
        let ProgressionResult::GraphRoot {
            workspace_header, ..
        } = self.record(key, scope, ProgressionRead::GraphRoot {})
        else {
            unreachable!()
        };
        assert_eq!(workspace_header.option_count, Some(total));
        let ProgressionResult::Overview(view) = self.record(
            key,
            scope,
            ProgressionRead::Overview {
                include_entry_requirements: true,
                include_ancestry_evidence: true,
                include_first_pool: true,
                include_workspace_header: true,
            },
        ) else {
            unreachable!()
        };
        if key == AMBITION || key == PARAGON {
            assert_eq!(context.pools.len(), context.controls[0].selected.len());
            let page = view.pool_preview.unwrap().page;
            assert_eq!(page.entries.len(), total.min(super::super::LIST_PAGE_SIZE));
            let ProgressionResult::Graph { page: graph, .. } = self.record(
                key,
                scope,
                ProgressionRead::Graph {
                    direction: ProgressionPathDirection::Outgoing,
                    offset: 0,
                    scope: None,
                },
            ) else {
                unreachable!()
            };
            assert_eq!(graph.record_routes.len(), page.entries.len());
        }
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_path_selection() {
    let atlas = Atlas::open();
    let source = atlas.context(AMBITION, None, None).unwrap();
    atlas.verify(AMBITION, &source, 212);
    let wizard = atlas
        .context(
            AMBITION,
            None,
            Some(("own-class", Set, "classes:RwjIZzIxzPpUglnK")),
        )
        .unwrap();
    atlas.verify(AMBITION, &wizard, 5);
    let scope = wizard.visit_scope.as_deref();
    assert!(atlas.context(PARAGON, scope, None).is_err());
    assert!(
        atlas
            .context(AMBITION, scope, Some(("own-class", Set, "elf")))
            .is_err()
    );
    let fighter = atlas
        .context(
            AMBITION,
            scope,
            Some(("own-class", Set, "classes:8zn3cD6GSmoo1LW4")),
        )
        .unwrap();
    atlas.verify(AMBITION, &fighter, 10);
    let human = atlas
        .context(PARAGON, None, Some(("ancestry-access", Add, "human")))
        .unwrap();
    atlas.verify(PARAGON, &human, 19);
    let both = atlas
        .context(
            PARAGON,
            human.visit_scope.as_deref(),
            Some(("ancestry-access", Add, "elf")),
        )
        .unwrap();
    atlas.verify(PARAGON, &both, 41);
    let elf = atlas
        .context(
            PARAGON,
            both.visit_scope.as_deref(),
            Some(("ancestry-access", Remove, "human")),
        )
        .unwrap();
    atlas.verify(PARAGON, &elf, 22);
    let reset = atlas
        .context(
            PARAGON,
            elf.visit_scope.as_deref(),
            Some(("ancestry-access", Clear, "")),
        )
        .unwrap();
    assert!(reset.visit_scope.is_none());
    atlas.verify(PARAGON, &reset, 531);
    let spell = atlas
        .context("spells-srd:W69zswpj0Trdy5rj", None, None)
        .unwrap();
    assert!(!spell.memberships.is_empty());
    let psi = atlas.context(PSI, None, None).unwrap();
    atlas.verify(PSI, &psi, 18);
    for mind in &psi.controls[0].options {
        let context = atlas
            .context(PSI, None, Some(("dedication-mind", Set, &mind.key)))
            .unwrap();
        atlas.verify(PSI, &context, 3);
        let earlier = &context.controls[1].options;
        assert_eq!(earlier.len(), 2);
        if mind.title == "The Tangible Dream" {
            assert_eq!(
                earlier.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(),
                ["Figment", "Shield"]
            );
        }
        for cantrip in earlier {
            let picked = atlas
                .context(
                    PSI,
                    context.visit_scope.as_deref(),
                    Some(("first-cantrip", Set, &cantrip.key)),
                )
                .unwrap();
            atlas.verify(PSI, &picked, 2);
            let other = psi.controls[0]
                .options
                .iter()
                .find(|item| item.key != mind.key)
                .unwrap();
            let switched = atlas
                .context(
                    PSI,
                    picked.visit_scope.as_deref(),
                    Some(("dedication-mind", Set, &other.key)),
                )
                .unwrap();
            assert_eq!(switched.cleared, [cantrip.title.as_str()]);
        }
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_path_visits() {
    let atlas = Atlas::open();
    let open = |link: &ProgressionLinkView| {
        let key = id(&link.subject);
        let ProgressionSubjectResult::ChoiceOverview {
            node,
            sources,
            options,
            active,
        } = atlas
            .subject(
                key,
                link.visit_scope.as_deref(),
                ProgressionSubjectRead::ChoiceOverview {},
            )
            .unwrap_or_else(|e| panic!("{} {e:?}", link.title))
        else {
            unreachable!()
        };
        assert_eq!(node.visit_scope, link.visit_scope);
        assert_eq!(node.option_count, link.option_count, "{}", link.title);
        if let Some(active) = active {
            assert_eq!(active.choice.visit_scope, link.visit_scope);
        }
        (sources, options.unwrap())
    };
    for (source, count) in [
        ("classes:RwjIZzIxzPpUglnK", 62),
        ("feats-srd:DBsqWivnSaEo8jz5", 11),
        ("feats-srd:Tg3Iyq55xW9PTSW9", 62),
    ] {
        let ctx = atlas.context(source, None, None).unwrap();
        let link = ctx
            .pools
            .iter()
            .find(|p| p.title == "Wizard feats")
            .unwrap();
        assert_eq!(link.option_count, Some(count));
        let (_, options) = open(link);
        assert_eq!(options.entries.len(), count);
    }
    let druid = atlas
        .context("classfeatures:b8pnRxGuNzG0buuh", None, None)
        .unwrap();
    assert!(!druid.pools.iter().any(|p| p.title == "Primal spells"));
    let spells = atlas
        .context("feats-srd:oQ6EZRFXbHWCx08C", None, None)
        .unwrap();
    let cantrips = spells
        .pools
        .iter()
        .find(|p| p.title == "Arcane spells" && p.option_count == Some(50))
        .unwrap();
    let (_, options) = open(cantrips);
    assert_eq!(options.entries.len(), 50);
    let ProgressionSubjectResult::Overview { node, .. } = atlas
        .subject(
            id(&cantrips.subject),
            cantrips.visit_scope.as_deref(),
            ProgressionSubjectRead::Overview {},
        )
        .unwrap()
    else {
        unreachable!()
    };
    assert!(node.spell_search.is_some());
    let reach = atlas
        .context("feats-srd:BWomK7EVY0WXxWgh", None, None)
        .unwrap();
    let wizard = reach
        .memberships
        .iter()
        .find(|p| p.title == "Wizard feats")
        .unwrap();
    let (sources, members) = open(wizard);
    assert_eq!(members.entries.len(), 62);
    for title in ["Basic Arcana", "Advanced Arcana"] {
        assert!(
            sources.entries.iter().any(|r| r.provider.label == title),
            "{title}"
        );
    }
    let cleric = "feats-srd:smCDaPlpRDA47xjK";
    let ctx = atlas.context(cleric, None, None).unwrap();
    atlas.verify(cleric, &ctx, 7);
    let current = &ctx.controls[0];
    assert_eq!(current.placeholder, "Select a deity");
    assert!(current.selected.is_empty());
    assert_eq!(current.options[0].title, "No deity");
    // A mixed decision owns its collection one step down. Do not repeat
    // its candidates and condition as another destination on the provider.
    assert!(!ctx.pools.iter().any(|p| p.title == "Deities"));
    let decisions = atlas
        .graph(cleric, None, ProgressionPathDirection::Outgoing)
        .decisions
        .unwrap();
    let deity = decisions
        .choices
        .iter()
        .find(|l| id(&l.subject) == BuildChoice::Deity.id())
        .unwrap();
    let choice = atlas.follow(deity);
    let pool = choice.pools.iter().find(|p| p.title == "Deities").unwrap();
    assert_eq!(pool.option_count, Some(476));
    assert_eq!(pool.section.as_deref(), Some("direct_options"));
    let known = atlas
        .context(
            cleric,
            None,
            Some(("current-deity", Set, "deities:BNycwu3I21dTh4D9")),
        )
        .unwrap();
    atlas.verify(cleric, &known, 6);
    let absent = atlas
        .context(cleric, None, Some(("current-deity", Set, "none")))
        .unwrap();
    atlas.verify(cleric, &absent, 7);
    assert_eq!(absent.controls[0].selected[0].title, "No deity");
    let mind = "classfeatures:8dAm3ULUqaK4N5a7";
    let scope = ChoiceScope {
        choice: BuildChoice::ConsciousMind,
        provider: Some(RecordKey::parse("feats-srd:OW3W2vMARiojda7e").unwrap()),
        route: None,
        fact: None,
        member: Some(RecordKey::parse(mind).unwrap()),
        prior: None,
    }
    .encode()
    .unwrap();
    let ProgressionResult::Graph { page, .. } = atlas.record(
        mind,
        Some(&scope),
        ProgressionRead::Graph {
            direction: ProgressionPathDirection::Outgoing,
            offset: 0,
            scope: None,
        },
    ) else {
        unreachable!()
    };
    let visit = page
        .contributions
        .iter()
        .filter_map(|row| row.contribution.as_ref())
        .find(|c| id(&c.provider.subject) == PSI)
        .unwrap();
    let inherited = atlas
        .context(PSI, visit.provider.visit_scope.as_deref(), None)
        .unwrap();
    assert_eq!(
        inherited.controls[0].origin.as_deref(),
        Some("From Psychic Dedication")
    );
    assert_eq!(inherited.controls[0].selected[0].key, mind);
    atlas.verify(PSI, &inherited, 3);
    let changed = atlas
        .context(
            PSI,
            inherited.visit_scope.as_deref(),
            Some(("dedication-mind", Clear, "")),
        )
        .unwrap();
    assert!(changed.visit_scope.is_none());
    atlas.verify(PSI, &changed, 18);
}
#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn single_daily_feat_returns_to_its_only_slot() {
    let atlas = Atlas::open();
    let provider = "classfeatures:8g6HzARbhfcgilP8";
    let source = atlas.context(provider, None, None).unwrap();
    let [pool] = source.pools.as_slice() else {
        panic!("expected the single Combat Flexibility pool")
    };
    let (_, options) = atlas.pool(pool);
    let [pick] = options.entries[0].actions.as_slice() else {
        panic!("expected one daily pick")
    };
    let member = atlas.follow(pick);
    assert!(
        member
            .label
            .as_deref()
            .unwrap()
            .contains("Until next daily preparations")
    );
    let [back] = member.exits.as_slice() else {
        panic!("expected only a return to Combat Flexibility")
    };
    let returned = atlas.follow(back);
    assert_eq!(returned.target, source.target);
    assert_eq!(returned.visit_scope, None);
    assert!(!back.title.contains("second"));
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_path_slots() {
    let atlas = Atlas::open();
    let source = "classfeatures:W2rwudMNcAxs8VoX";
    let mut rows = BTreeMap::new();
    let mut offset = 0;
    loop {
        let ProgressionResult::Pool(pool) = atlas.record(
            source,
            None,
            ProgressionRead::Pool {
                pool: ProgressionPoolId::Access {
                    access_pool: ProgressionAccessPoolKind::Selectable,
                },
                offset,
                include_entry_requirements: true,
            },
        ) else {
            unreachable!()
        };
        for entry in pool.page.entries {
            assert!(
                rows.insert(entry.navigation.record_key.clone(), entry)
                    .is_none()
            );
        }
        let Some(next) = pool.page.next_offset else {
            break;
        };
        offset = next;
    }
    assert_eq!(rows.len(), 102);
    assert_eq!(rows.values().map(|r| r.actions.len()).sum::<usize>(), 171);
    let charge = &rows["feats-srd:qQt3CMrhLkUV1wCv"];
    assert_eq!(charge.actions.len(), 2);
    let a = &charge.actions[0];
    let b = &charge.actions[1];
    assert_ne!(a.visit_scope, b.visit_scope);
    assert_ne!(a.witness, b.witness);
    for action in [a, b] {
        let ctx = atlas
            .context(id(&action.subject), action.visit_scope.as_deref(), None)
            .unwrap();
        assert_eq!(ctx.exits.len(), 1);
        assert_eq!(
            ctx.exits[0].visit_scope.is_some(),
            action.title.starts_with("First daily feat")
        );
        if let Some(scope) = &ctx.exits[0].visit_scope {
            let ctx = atlas.context(source, Some(scope), None).unwrap();
            assert_eq!(ctx.controls[0].selected[0].title, "Sudden Charge");
            let [second] = ctx.pools.as_slice() else {
                panic!("consumed daily pick still offered")
            };
            assert_eq!(second.option_count, Some(101));
            let mut offset = 0;
            let mut members = BTreeSet::new();
            loop {
                let ProgressionSubjectResult::ChoiceOptions { page, .. } = atlas
                    .subject(
                        id(&second.subject),
                        second.visit_scope.as_deref(),
                        ProgressionSubjectRead::ChoiceOptions { offset },
                    )
                    .unwrap()
                else {
                    unreachable!()
                };
                for row in page.entries {
                    assert_ne!(row.title, "Sudden Charge");
                    assert!(members.insert(row.navigation.record_key.clone()));
                    let [next] = row.actions.as_slice() else {
                        panic!("expected second slot only")
                    };
                    assert!(next.title.starts_with("Second daily feat"));
                    if members.len() == 1 {
                        let visit = atlas.follow(next);
                        let back = atlas.follow(&visit.exits[0]);
                        // One independent prerequisite dependent remains outside the slot.
                        assert_eq!(back.option_count, ctx.option_count);
                        assert_eq!(back.option_count, Some(102));
                        assert_eq!(back.pools[0].option_count, Some(101));
                        assert_eq!(back.visit_scope.as_deref(), Some(scope.as_str()));
                        let trace = visit
                            .memberships
                            .iter()
                            .find(|l| l.title == "Fighter feats")
                            .unwrap();
                        let (sources, page) = atlas.pool(trace);
                        assert_eq!(trace.option_count, Some(101));
                        assert_eq!(
                            sources
                                .entries
                                .iter()
                                .filter(|s| id(&s.provider.subject) == source)
                                .count(),
                            2
                        );
                        assert!(!page.entries.iter().any(|e| e.title == "Sudden Charge"));
                    }
                    let path = Path::parse(&next.subject, next.visit_scope.as_deref()).unwrap();
                    assert_eq!(
                        path.arrival.unwrap().prior.as_deref(),
                        Some("feats-srd:qQt3CMrhLkUV1wCv")
                    );
                }
                let Some(next) = page.next_offset else { break };
                offset = next;
            }
            assert_eq!(members.len(), 101);
        }
    }
}

impl Atlas {
    fn graph(
        &self,
        key: &str,
        scope: Option<&str>,
        direction: ProgressionPathDirection,
    ) -> ProgressionGraphPageView {
        let ProgressionResult::Graph { page, .. } = self.record(
            key,
            scope,
            ProgressionRead::Graph {
                direction,
                offset: 0,
                scope: None,
            },
        ) else {
            panic!()
        };
        page
    }
    fn follow(&self, link: &ProgressionLinkView) -> Box<ProgressionPathContextView> {
        let ProgressionSubjectResult::PathContext { context } = self
            .subject(
                id(&link.subject),
                link.visit_scope.as_deref(),
                ProgressionSubjectRead::PathContext {
                    subject: link.subject.clone(),
                    edit: None,
                    membership_offset: None,
                },
            )
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(context.target, link.subject);
        assert_eq!(context.visit_scope, link.visit_scope);
        context
    }
    fn pool(
        &self,
        link: &ProgressionLinkView,
    ) -> (ProgressionChoiceSourcesView, ProgressionAccessPageView) {
        let ProgressionSubjectResult::ChoiceOverview {
            sources,
            options: Some(page),
            node,
            ..
        } = self
            .subject(
                id(&link.subject),
                link.visit_scope.as_deref(),
                ProgressionSubjectRead::ChoiceOverview {},
            )
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(node.option_count, link.option_count);
        (sources, page)
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_path_forward() {
    let atlas = Atlas::open();
    let provider = "feats-srd:OW3W2vMARiojda7e";
    let mind = "classfeatures:8dAm3ULUqaK4N5a7";
    let selected = atlas
        .context(provider, None, Some(("dedication-mind", Set, mind)))
        .unwrap();
    let shield = selected
        .controls
        .iter()
        .find(|c| c.key == "first-cantrip")
        .unwrap()
        .options
        .iter()
        .find(|o| o.title == "Shield")
        .unwrap()
        .key
        .clone();
    let picked = atlas
        .context(
            provider,
            selected.visit_scope.as_deref(),
            Some(("first-cantrip", Set, &shield)),
        )
        .unwrap();
    for (source, count) in [(&selected, 3), (&picked, 2)] {
        let graph = atlas.graph(
            provider,
            source.visit_scope.as_deref(),
            ProgressionPathDirection::Outgoing,
        );
        let chosen=graph.decisions.as_ref().unwrap().choices.iter().find(|l|matches!(&l.subject,ProgressionSubject::Choice{key} if key==BuildChoice::ConsciousMind.id())).unwrap();
        let options = atlas.pool(chosen).1;
        assert_eq!(options.entries.len(), 1);
        let intermediary = atlas.follow(&options.entries[0].actions[0]);
        let reverse = atlas
            .graph(
                mind,
                intermediary.visit_scope.as_deref(),
                ProgressionPathDirection::Incoming,
            )
            .decisions
            .unwrap()
            .choices
            .remove(0);
        assert_eq!(reverse.option_count, Some(1));
        assert_eq!(
            atlas.pool(&reverse).1.entries[0].navigation.record_key,
            mind
        );
        let inputs = atlas.follow(&reverse);
        assert_eq!(
            inputs
                .controls
                .iter()
                .find(|c| c.key == "dedication-mind")
                .unwrap()
                .selected[0]
                .key,
            mind
        );
        let earlier = inputs
            .controls
            .iter()
            .find(|c| c.key == "first-cantrip")
            .unwrap();
        assert_eq!(
            earlier.selected.first().map(|v| v.key.as_str()),
            (count == 2).then_some(shield.as_str())
        );
        let indirect = atlas.graph(
            mind,
            intermediary.visit_scope.as_deref(),
            ProgressionPathDirection::Outgoing,
        );
        let consumers = indirect
            .contributions
            .iter()
            .filter_map(|l| l.contribution.as_ref())
            .filter(|c| id(&c.provider.subject) == PSI)
            .collect::<Vec<_>>();
        assert_eq!(consumers.len(), count);
        assert!(
            consumers
                .iter()
                .all(|c| c.provider.option_count == Some(count))
        );
        let later = graph
            .record_routes
            .iter()
            .find(|e| e.navigation.record_key == PSI)
            .expect("later option");
        assert_eq!(later.option_count, Some(count));
        assert_eq!(consumers[0].provider.visit_scope, later.visit_scope);
        for selection in [
            ProgressionFeatGroupSelection::Any {},
            ProgressionFeatGroupSelection::Level { level: 6 },
        ] {
            let ProgressionResult::FeatGroups { page, .. } = atlas.record(
                provider,
                source.visit_scope.as_deref(),
                ProgressionRead::FeatGroups {
                    pool: ProgressionFeatGroupPool::Archetype {},
                    selection,
                    offset: 0,
                    include_entry_requirements: true,
                },
            ) else {
                panic!()
            };
            let row = page
                .groups
                .iter()
                .flat_map(|g| &g.entries)
                .find(|e| e.navigation.record_key == PSI)
                .unwrap();
            assert_eq!(row.actions[0].visit_scope, later.visit_scope);
            assert_eq!(row.option_count, Some(count));
        }
        let inherited = atlas
            .context(PSI, later.visit_scope.as_deref(), None)
            .unwrap();
        atlas.verify(PSI, &inherited, count);
        let offer = source
            .pools
            .iter()
            .find(|l| {
                matches!(
                    collections::key(id(&l.subject)).unwrap(),
                    Some(PoolKey::Archetype(_))
                )
            })
            .expect("archetype pool");
        let page = atlas.pool(offer).1;
        let member = page
            .entries
            .iter()
            .find(|e| e.navigation.record_key == PSI)
            .unwrap();
        assert_eq!(member.actions[0].visit_scope, later.visit_scope);
        assert_eq!(member.option_count, Some(count));
        let first = graph
            .links
            .iter()
            .find(|l| id(&l.neighbor.subject) == shield)
            .expect("direct Shield");
        let next = atlas
            .context(&shield, first.neighbor.visit_scope.as_deref(), None)
            .unwrap();
        let exit = next
            .exits
            .iter()
            .find(|e| id(&e.subject) == PSI)
            .expect("matched prior");
        assert_eq!(atlas.follow(exit).option_count, Some(2));
    }
    assert!(
        atlas
            .context(PSI, picked.visit_scope.as_deref(), None)
            .is_err()
    );
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_path_shortcuts() {
    let atlas = Atlas::open();
    use ProgressionPathDirection::{Incoming, Outgoing};
    for key in [
        "ancestries:PgKmsA2aKdbLU6O0",
        "classfeatures:8dAm3ULUqaK4N5a7",
        "deities:BNycwu3I21dTh4D9",
    ] {
        let mut seen = false;
        for link in atlas.graph(key, None, Incoming).decisions.unwrap().choices {
            if !matches!(link.subject, ProgressionSubject::Choice { .. }) {
                continue;
            }
            let context = atlas.follow(&link);
            assert!(context.pools.is_empty());
            assert!(context.controls.is_empty());
            seen = true;
        }
        assert!(seen, "{key}");
    }
    let gate = "classfeatures:IDBB44egwiQ4qZNh";
    let choices = atlas.graph(gate, None, Outgoing).decisions.unwrap();
    let link = choices
        .choices
        .iter()
        .find(|l| id(&l.subject) == BuildChoice::Gate.id())
        .unwrap();
    let (_, elements) = atlas.pool(link);
    let air = elements
        .entries
        .iter()
        .find(|e| e.title == "Air Gate")
        .unwrap();
    let path = atlas.follow(&air.actions[0]);
    let impulse = path
        .pools
        .iter()
        .find(|l| l.title == "Air impulses")
        .unwrap();
    let (_, page) = atlas.pool(impulse);
    assert_eq!(page.entries.len(), 4);
    assert!(page.entries.iter().all(|r| r.level == Some(1)));
    let cleric = atlas
        .context(
            "feats-srd:smCDaPlpRDA47xjK",
            None,
            Some(("current-deity", Set, "deities:BNycwu3I21dTh4D9")),
        )
        .unwrap();
    assert!(!cleric.pools.iter().any(|l| l.title == "Deities"));
    let adopted = atlas
        .graph("feats-srd:ihN8gkHSdPG9Trte", None, Outgoing)
        .decisions
        .unwrap();
    let options = adopted.direct_options.unwrap();
    let elf = &options
        .entries
        .iter()
        .find(|e| e.title == "Elf")
        .unwrap()
        .actions[0];
    let (sources, _) = atlas.pool(elf);
    let provider = sources
        .entries
        .iter()
        .find(|s| s.provider.label == "Adopted Ancestry")
        .unwrap();
    assert_eq!(provider.provider.option_count, Some(54));

    // Older links put the choice binding on the ancestry record itself.
    // Its shortcuts must honor exactly the same access as the current destination.
    let elf_key = &options
        .entries
        .iter()
        .find(|e| e.title == "Elf")
        .unwrap()
        .navigation
        .record_key;
    let ordinary = atlas.context(elf_key, None, None).unwrap();
    assert!(
        ordinary
            .pools
            .iter()
            .any(|link| link.title == "Elf heritages")
    );
    let legacy = collections::decision_scope(elf);
    let limited = atlas.context(elf_key, Some(&legacy), None).unwrap();
    let [feats] = limited.pools.as_slice() else {
        panic!("an adopted ancestry should only offer its feats")
    };
    assert_eq!(feats.subject, elf.subject);
    assert_eq!(feats.visit_scope, elf.visit_scope);
    assert_eq!(feats.option_count, Some(50));
    assert_eq!(atlas.pool(feats).1.entries.len(), 50);
    let key = "feats-srd:ihN8gkHSdPG9Trte";
    let human = options.entries.iter().find(|e| e.title == "Human").unwrap();
    let previous = atlas
        .context(
            key,
            None,
            Some(("own-ancestry", Set, &human.navigation.record_key)),
        )
        .unwrap();
    let reduced = atlas
        .graph(key, previous.visit_scope.as_deref(), Outgoing)
        .decisions
        .unwrap()
        .direct_options
        .unwrap();
    assert!(!reduced.entries.iter().any(|e| e.title == "Human"));
    let scoped = &reduced
        .entries
        .iter()
        .find(|e| e.title == "Elf")
        .unwrap()
        .actions[0];
    let opened = atlas.follow(scoped);
    assert_eq!(
        atlas.pool(scoped).1.entries.len(),
        atlas.pool(elf).1.entries.len()
    );
    let reverse = opened
        .exits
        .iter()
        .find(|l| matches!(&l.subject, ProgressionSubject::Choice { .. }))
        .unwrap();
    let history = atlas.follow(reverse);
    assert_eq!(
        history.controls[0].selected[0].key,
        human.navigation.record_key
    );
    assert!(
        !atlas
            .pool(reverse)
            .1
            .entries
            .iter()
            .any(|e| e.title == "Human")
    );
    let cultural = sources
        .entries
        .iter()
        .find(|e| e.provider.label == "Cultural Adaptability")
        .unwrap();
    let path = atlas.follow(&cultural.choice);
    assert!(
        path.exits
            .iter()
            .any(|e| e.title == "View full Elf progression")
    );
    let (_, page) = atlas.pool(&cultural.choice);
    assert_eq!(
        page.entries
            .iter()
            .filter(|e| e
                .qualifications
                .iter()
                .any(|q| q.contains("immediate pick")))
            .count(),
        22
    );
    let runtsage = "feats-srd:qUZnrueC2a0zf95N";
    let direct = atlas
        .graph(runtsage, None, Outgoing)
        .decisions
        .unwrap()
        .direct_options
        .unwrap();
    let mut witnesses = BTreeSet::new();
    for link in atlas.context(runtsage, None, None).unwrap().pools {
        let (_, options) = atlas.pool(&link);
        witnesses.extend(
            options
                .entries
                .into_iter()
                .flat_map(|e| e.routes)
                .map(|r| r.id),
        );
    }
    assert_eq!(direct.entries.len(), 41);
    for row in direct.entries {
        assert!(witnesses.contains(&row.routes[0].id), "{}", row.title);
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_path_empty_choice() {
    let atlas = Atlas::open();
    let key = "feats-srd:a898miJnjgD93ZsX";
    let link = atlas
        .graph(key, None, ProgressionPathDirection::Outgoing)
        .decisions
        .unwrap()
        .choices
        .remove(0);
    let mut context = atlas.follow(&link);
    let answers = context.controls[0].options.clone();
    assert_eq!(answers.len(), 6);
    let mut parent = atlas.context(key, None, None).unwrap();
    for answer in answers {
        parent = atlas
            .context(
                key,
                parent.visit_scope.as_deref(),
                Some(("muses", Add, &answer.key)),
            )
            .unwrap();
        let ProgressionSubjectResult::PathContext { context: next } = atlas
            .subject(
                id(&link.subject),
                context.visit_scope.as_deref(),
                ProgressionSubjectRead::PathContext {
                    subject: link.subject.clone(),
                    membership_offset: None,
                    edit: Some(ProgressionInputEdit {
                        input: "muses".into(),
                        operation: Add,
                        value: Some(answer.key),
                    }),
                },
            )
            .unwrap()
        else {
            panic!()
        };
        assert!(next.recovery.is_none());
        context = next;
    }
    let ProgressionSubjectResult::ChoiceOverview {
        node,
        active: Some(active),
        options: Some(page),
        ..
    } = atlas
        .subject(
            id(&link.subject),
            context.visit_scope.as_deref(),
            ProgressionSubjectRead::ChoiceOverview {},
        )
        .unwrap()
    else {
        panic!()
    };
    assert!(page.entries.is_empty() && !node.qualifications.is_empty());
    assert_eq!(node.option_count, None);
    assert_eq!(active.provider.visit_scope, None);
    assert_eq!(active.provider.option_count, Some(6));
    assert_eq!(context.controls[0].selected.len(), 6);
    assert!(parent.empty_reason.is_some() && parent.option_count.is_none());
    for (key, limit) in [
        ("classfeatures:Z8WpDAdAXyefLB7Q", 1),
        ("classfeatures:zxZzjN2T53wnH4vU", 2),
    ] {
        let visit = atlas.context(key, None, None).unwrap();
        let question = visit
            .controls
            .iter()
            .find(|c| c.key == "implements")
            .unwrap();
        assert_eq!(question.multiple, limit > 1);
        assert_eq!(question.max_selections.unwrap_or(1), limit);
    }
}

#[test]
fn addresses_reject_rebinding_truncation_and_duplicate_answers() {
    let target = ProgressionSubject::Record {
        record_key: AMBITION.into(),
    };
    let mut path = Path::parse(&target, None).unwrap();
    path.answers
        .insert("own-class".into(), BTreeSet::from(["wizard".into()]));
    let raw = path.encode().unwrap().unwrap();
    let other = ProgressionSubject::Record {
        record_key: PARAGON.into(),
    };
    assert!(Path::parse(&other, Some(&raw)).is_err());
    for malformed in [
        raw.replace("[\"wizard\"]", "[\"wizard\",\"wizard\"]"),
        raw.replace("\"base\":null", "\"unexpected\":null"),
        raw.replace("\"base\":null", "\"base\":\"path-v1:\""),
        format!("{raw} "),
        raw[..raw.len() - 1].to_owned(),
        "a".repeat(LIMIT + 1),
    ] {
        assert!(Path::parse(&target, Some(&malformed)).is_err());
    }
    let read = serde_json::json!({"kind":"path_context","subject":target,"edit":{"operation":"add","input":"role","value":"value"}});
    assert!(serde_json::from_value::<ProgressionSubjectRead>(read.clone()).is_ok());
    let mut forged = read;
    forged["edit"]["choices"] = serde_json::json!(["forged"]);
    assert!(serde_json::from_value::<ProgressionSubjectRead>(forged).is_err());
}

#[test]
fn independent_access_survives_a_stricter_selection() {
    use atlas_record::{
        progression::access::selectable::Pool, source_content::SourceContentLocator,
    };
    let id = |key: &str| RecordKey::parse(key).unwrap();
    let a = id("classes:RwjIZzIxzPpUglnK");
    let b = id("classes:Y8E72wVXm1ozDL4o");
    let left = id(AMBITION);
    let right = id(PARAGON);
    let common = id(PSI);
    let mut domain = SelectionDomain {
        source: SourceContentLocator {
            record: id(AMBITION),
            owners: vec![],
            field: "/test".into(),
        },
        mechanism: Pool::NaturalAmbition.mechanism(1),
        members: BTreeSet::from([left.clone(), right.clone(), common.clone()]),
        pools: BTreeMap::from([
            (
                PoolKey::Class(a.clone()),
                BTreeSet::from([left.clone(), common.clone()]),
            ),
            (
                PoolKey::Class(b.clone()),
                BTreeSet::from([right.clone(), common.clone()]),
            ),
        ]),
        providers: BTreeMap::new(),
        universal: BTreeSet::new(),
    };
    let evaluate = |domains: &[SelectionDomain], key: &RecordKey| {
        let mut result = Resolution::default();
        result.select(
            domains,
            &BTreeMap::from([("own-class".into(), BTreeSet::from([key.to_string()]))]),
        );
        result
    };
    let first = evaluate(std::slice::from_ref(&domain), &a);
    let second = evaluate(std::slice::from_ref(&domain), &b);
    assert_eq!(first.allowed.as_ref().unwrap().len(), 2);
    assert_eq!(second.allowed.as_ref().unwrap().len(), 2);
    assert_ne!(first.allowed, second.allowed);
    let mut independent = domain.clone();
    independent.mechanism = Pool::GeneralTraining.mechanism(1);
    independent.members = BTreeSet::from([right.clone()]);
    let both = evaluate(&[domain.clone(), independent], &a);
    assert!(both.excluded.is_empty());
    assert_eq!(both.allowed.unwrap(), domain.members);
    domain.pools.clear();
    assert_eq!(evaluate(&[domain], &a).allowed, Some(BTreeSet::new()));
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_path_integrity() {
    let atlas = Atlas::open();
    let champion = "feats-srd:0YjetnLVIUz9zQt5";
    let known = atlas
        .context(
            champion,
            None,
            Some(("current-deity", Set, "deities:BNycwu3I21dTh4D9")),
        )
        .unwrap();
    let absent = atlas
        .context(champion, None, Some(("current-deity", Set, "none")))
        .unwrap();
    for context in [known, absent] {
        let graph = atlas.graph(
            champion,
            context.visit_scope.as_deref(),
            ProgressionPathDirection::Outgoing,
        );
        for link in graph.decisions.unwrap().choices {
            let path = atlas.follow(&link);
            let (_, options) = atlas.pool(&link);
            assert_eq!(path.option_count, link.option_count);
            assert!(!options.entries.is_empty());
        }
    }
    let wizard = atlas
        .context(
            AMBITION,
            None,
            Some(("own-class", Set, "classes:RwjIZzIxzPpUglnK")),
        )
        .unwrap();
    let scope = wizard.visit_scope.as_deref();
    assert!(atlas.context(PSI, scope, None).is_err());
    for (key, operation, value) in [
        ("own-class", Add, "classes:RwjIZzIxzPpUglnK"),
        ("own-class", Set, PSI),
        ("muses", Set, AMBITION),
    ] {
        assert!(
            atlas
                .context(AMBITION, scope, Some((key, operation, value)))
                .is_err()
        );
    }
    let link = &wizard.pools[0];
    assert!(
        atlas
            .subject(
                id(&link.subject),
                link.visit_scope.as_deref(),
                ProgressionSubjectRead::PathContext {
                    subject: ProgressionSubject::Requirement {
                        key: id(&link.subject).into()
                    },
                    edit: None,
                    membership_offset: None
                }
            )
            .is_err()
    );
    assert!(
        atlas
            .subject(
                id(&link.subject),
                scope,
                ProgressionSubjectRead::ChoiceOverview {}
            )
            .is_err()
    );
    for offset in [1, 12, usize::MAX] {
        assert!(
            atlas
                .subject(
                    AMBITION,
                    scope,
                    ProgressionSubjectRead::InputOptions {
                        subject: wizard.target.clone(),
                        input: "own-class".into(),
                        query: "Wizard".into(),
                        offset
                    }
                )
                .is_err()
        );
        assert!(
            atlas
                .subject(
                    AMBITION,
                    scope,
                    ProgressionSubjectRead::PathContext {
                        subject: wizard.target.clone(),
                        edit: None,
                        membership_offset: Some(offset)
                    }
                )
                .is_err()
        );
    }
    let wrong = ProgressionSubject::Requirement {
        key: "invented".into(),
    };
    assert!(
        atlas
            .subject(
                "invented",
                Some("fact-v1:{}"),
                ProgressionSubjectRead::PathContext {
                    subject: wrong,
                    edit: None,
                    membership_offset: None
                }
            )
            .is_err()
    );
}

#[test]
fn retained_answers_follow_verified_roles_across_diamonds_and_cycles() {
    use atlas_record::{
        progression::access::selectable::Pool, source_content::SourceContentLocator,
    };
    let record = |key: &str| RecordKey::parse(key).unwrap();
    let wizard = record("classes:RwjIZzIxzPpUglnK");
    let other = record("classes:8zn3cD6GSmoo1LW4");
    let source = record("feats-srd:ihN8gkHSdPG9Trte");
    let left = record(PARAGON);
    let right = record(PSI);
    let offer = record(AMBITION);
    let member = record("feats-srd:BWomK7EVY0WXxWgh");
    // The real pin has no established own-class producer on this path.
    // This synthetic rule supplies an own class and independent ancestry
    // access. Merely browsing the same class does not supply either.
    let mut dependencies = dependencies::Dependencies::default();
    dependencies.through(&left, &offer);
    dependencies.through(&right, &offer);
    dependencies.through(&source, &left);
    dependencies.through(&source, &right);
    dependencies.through(&left, &source);
    dependencies.consumes(&offer, "own-class", wizard.to_string());
    dependencies.consumes(&offer, "ancestry-access", "elf".into());
    let supplied = Answers::from([
        ("own-class".into(), BTreeSet::from([wizard.to_string()])),
        ("ancestry-access".into(), BTreeSet::from(["elf".into()])),
        ("unrelated".into(), BTreeSet::from([other.to_string()])),
    ]);
    let carried = dependencies.project(&supplied);
    assert_eq!(carried[&source], carried[&left]);
    assert_eq!(carried[&source], carried[&right]);
    assert_eq!(carried[&source].len(), 2);
    let mut empty = dependencies::Dependencies::default();
    empty.through(&source, &left);
    empty.through(&left, &source);
    empty.consumes(&source, "own-class", wizard.to_string());
    assert!(empty.project(&Answers::new()).is_empty());
    let mut class = SelectionDomain {
        source: SourceContentLocator {
            record: offer.clone(),
            owners: vec![],
            field: "/choice/0".into(),
        },
        mechanism: Pool::NaturalAmbition.mechanism(1),
        members: BTreeSet::from([left.clone(), right.clone(), member.clone()]),
        pools: BTreeMap::from([
            (
                PoolKey::Class(wizard),
                BTreeSet::from([left.clone(), member.clone()]),
            ),
            (
                PoolKey::Class(other),
                BTreeSet::from([right.clone(), member.clone()]),
            ),
        ]),
        universal: BTreeSet::new(),
        providers: BTreeMap::new(),
    };
    let mut ancestry = class.clone();
    ancestry.source.field = "/choice/1".into();
    ancestry.mechanism = Pool::AncestralParagon.mechanism(1);
    ancestry.universal.insert(right.clone());
    ancestry.pools = BTreeMap::from([(
        PoolKey::Ancestry("elf".into()),
        BTreeSet::from([member.clone()]),
    )]);
    let mut result = Resolution::default();
    result.select(&[class.clone(), ancestry.clone()], &carried[&source]);
    assert_eq!(result.allowed.as_ref().unwrap(), &class.members);
    // Removing the class support leaves the second witness and the universal option.
    class.pools.clear();
    let mut reduced = Resolution::default();
    reduced.select(&[class, ancestry], &carried[&source]);
    assert_eq!(reduced.allowed.unwrap(), BTreeSet::from([member, right]));
    assert_eq!(reduced.excluded, BTreeSet::from([left]));
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_inherited_selection_and_reverse_visits() {
    let atlas = Atlas::open();
    let source = RecordKey::parse(PSI).unwrap();
    let neutral = RecordKey::parse(PARAGON).unwrap();
    let offer = RecordKey::parse(AMBITION).unwrap();
    let class = "classes:RwjIZzIxzPpUglnK";
    let mut rules = dependencies::Dependencies::default();
    rules.through(&source, &neutral);
    rules.through(&neutral, &offer);
    rules.consumes(&offer, "own-class", class.into());
    let inputs = rules.project(&Answers::from([(
        "own-class".into(),
        BTreeSet::from([class.into()]),
    )]));
    let address = Path {
        target: ProgressionSubject::Record {
            record_key: AMBITION.into(),
        },
        answers: inputs[&neutral].clone(),
        base: None,
        origin: None,
        trace: Answers::new(),
        arrival: None,
    }
    .encode()
    .unwrap();
    let inherited = atlas.context(AMBITION, address.as_deref(), None).unwrap();
    let explicit = atlas
        .context(AMBITION, None, Some(("own-class", Set, class)))
        .unwrap();
    assert_eq!(inherited, explicit);
    let wizard = &inherited.pools[0];
    let (_, members) = atlas.pool(wizard);
    let expected = BTreeSet::from([
        "Counterspell (Prepared)",
        "Familiar",
        "Reach Spell",
        "Spellbook Prodigy",
        "Widen Spell",
    ]);
    assert_eq!(
        members
            .entries
            .iter()
            .map(|r| r.title.as_str())
            .collect::<BTreeSet<_>>(),
        expected
    );
    for row in members.entries {
        let member = atlas
            .context(&row.navigation.record_key, None, None)
            .unwrap();
        let trace = member
            .memberships
            .iter()
            .find(|link| link.subject == wizard.subject)
            .unwrap();
        let (sources, _) = atlas.pool(trace);
        let reverse = sources
            .entries
            .iter()
            .find(|s| id(&s.provider.subject) == AMBITION)
            .unwrap();
        let traced = atlas.follow(&reverse.choice);
        assert_eq!(
            traced.traced_member.as_deref(),
            Some(row.navigation.record_key.as_str())
        );
        let (_, alternatives) = atlas.pool(&reverse.choice);
        assert_eq!(
            alternatives
                .entries
                .iter()
                .map(|r| r.title.as_str())
                .collect::<BTreeSet<_>>(),
            expected
        );
        let same = alternatives
            .entries
            .iter()
            .find(|entry| entry.title == row.title)
            .unwrap();
        assert_eq!(same.routes, row.routes);
    }
    // A trace to a later page must not replace the first page or manufacture
    // a source that does not actually offer that member.
    let spells = atlas
        .context("feats-srd:oQ6EZRFXbHWCx08C", None, None)
        .unwrap();
    let spell = spells
        .pools
        .iter()
        .find(|l| l.option_count == Some(50))
        .unwrap();
    let key = id(&spell.subject);
    let ProgressionSubjectResult::ChoiceOptions { page, .. } = atlas
        .subject(
            key,
            None,
            ProgressionSubjectRead::ChoiceOptions {
                offset: super::super::LIST_PAGE_SIZE,
            },
        )
        .unwrap()
    else {
        panic!()
    };
    let later = &page.entries[0].navigation.record_key;
    let context = atlas.context(later, None, None).unwrap();
    let trace = context
        .memberships
        .iter()
        .find(|l| l.subject == spell.subject)
        .unwrap();
    let reverse = atlas.follow(trace);
    assert_eq!(reverse.traced_member.as_ref(), Some(later));
    assert!(reverse.option_count.is_none());
    let (sources, first) = atlas.pool(trace);
    assert!(
        !first
            .entries
            .iter()
            .any(|row| &row.navigation.record_key == later)
    );
    for source in sources.entries {
        assert_eq!(
            atlas.follow(&source.choice).traced_member.as_ref(),
            Some(later)
        );
    }
}
