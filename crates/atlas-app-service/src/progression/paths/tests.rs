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
            ProgressionSubjectRead::PathContext { subject, edit },
        )?
        else {
            unreachable!()
        };
        Ok(context)
    }
    fn verify(&self, key: &str, context: &ProgressionPathContextView, total: usize) {
        let scope = context.visit_scope.as_deref();
        assert_eq!(context.option_count, Some(total), "{key} {scope:?}");
        self.verify_headers(key, context, total);
    }
    fn verify_headers(&self, key: &str, context: &ProgressionPathContextView, total: usize) {
        let scope = context.visit_scope.as_deref();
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
        assert!(view.workspace_header.unwrap().has_progression);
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
    assert!(spell.exits.is_empty());
    let psi = atlas.context(PSI, None, None).unwrap();
    atlas.verify(PSI, &psi, 18);
    for mind in &psi.controls[0].options {
        let context = atlas
            .context(PSI, None, Some(("dedication-mind", Set, &mind.key)))
            .unwrap();
        atlas.verify(PSI, &context, 3);
        assert_eq!(context.controls.len(), 1);
        assert!(
            atlas
                .context(
                    PSI,
                    context.visit_scope.as_deref(),
                    Some(("first-cantrip", Set, "spells-srd:TVKNbcgTee19PXZR"))
                )
                .is_err()
        );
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
            .find(|p| p.title == "Wizard class feats")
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
    let general = atlas
        .context("classes:RwjIZzIxzPpUglnK", None, None)
        .unwrap();
    let wizard = general
        .pools
        .iter()
        .find(|l| l.title == "Wizard class feats")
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
    atlas.verify_headers(cleric, &ctx, 7);
    assert!(ctx.option_count.is_none());
    assert!(ctx.controls.is_empty());
    // A mixed decision owns its collection one step down. Do not repeat
    // its candidates and condition as another destination on the provider.
    assert!(!ctx.pools.iter().any(|p| p.title == "Deities"));
    let subject = ProgressionSubject::Record {
        record_key: cleric.into(),
    };
    let mut retired = Path::parse(&subject, None).unwrap();
    retired
        .answers
        .insert("current-deity".into(), BTreeSet::from(["none".into()]));
    assert!(
        atlas
            .context(cleric, retired.encode().unwrap().as_deref(), None)
            .is_err()
    );
    assert!(
        atlas
            .subject(
                cleric,
                None,
                ProgressionSubjectRead::InputOptions {
                    subject,
                    input: "current-deity".into(),
                    query: String::new(),
                    offset: 0
                }
            )
            .is_err()
    );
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
    for value in ["deities:BNycwu3I21dTh4D9", "none"] {
        assert!(
            atlas
                .context(cleric, None, Some(("current-deity", Set, value)))
                .is_err()
        );
    }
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
fn audit_path_slots() {
    let atlas = Atlas::open();
    let provider = "classfeatures:W2rwudMNcAxs8VoX";
    let source = atlas.context(provider, None, None).unwrap();
    assert!(source.controls.is_empty());
    let overview = |include_entry_requirements| ProgressionRead::Overview {
        include_first_pool: true,
        include_ancestry_evidence: false,
        include_workspace_header: false,
        include_entry_requirements,
    };
    for full in [false, true] {
        let ProgressionResult::Overview(cli) = atlas
            .app
            .read_progression(
                super::super::ProgressionRecordInput::Key(RecordKey::parse(provider).unwrap()),
                overview(full),
                None,
                &ReadExecutionContext::uncancellable(),
            )
            .unwrap()
            .result
        else {
            panic!()
        };
        assert!(
            cli.access_pools
                .iter()
                .any(|p| p.label == "Possible choices")
        );
        // Graceful Poise depends on Double Slice but is outside either offer.
        let preview = cli.pool_preview.expect("CLI selection preview");
        assert!(
            preview
                .page
                .entries
                .iter()
                .any(|e| e.title == "Double Slice" && e.has_prerequisite_dependents)
        );
    }
    let ProgressionResult::Overview(finder) = atlas.record(provider, None, overview(true)) else {
        panic!()
    };
    assert!(
        !finder
            .access_pools
            .iter()
            .any(|p| p.label == "Possible choices")
    );
    let ProgressionResult::GraphRoot {
        workspace_header, ..
    } = atlas.record(provider, None, ProgressionRead::GraphRoot {})
    else {
        panic!()
    };
    assert_eq!(workspace_header.option_count, Some(3));
    let graph = atlas.graph(provider, None, ProgressionPathDirection::Outgoing);
    assert_eq!(
        graph
            .record_routes
            .iter()
            .map(|r| r.title.as_str())
            .collect::<Vec<_>>(),
        ["Ultimate Flexibility"]
    );
    let [first, second] = source.pools.as_slice() else {
        panic!("{:?}", source.pools)
    };
    assert_eq!(first.subject, second.subject);
    assert_ne!(first.visit_scope, second.visit_scope);
    let edit = |link: &ProgressionLinkView, maximum: Option<&str>| {
        let ProgressionSubjectResult::PathContext { context } = atlas.subject(
            id(&link.subject),
            link.visit_scope.as_deref(),
            ProgressionSubjectRead::PathContext {
                subject: link.subject.clone(),
                edit: Some(ProgressionInputEdit {
                    input: "maximum-level".into(),
                    operation: if maximum.is_some() { Set } else { Clear },
                    value: maximum.map(str::to_owned),
                }),
            },
        )?
        else {
            panic!()
        };
        Ok::<_, AppServiceError>(context)
    };
    for (link, cap, count) in [(first, 8, 69), (second, 14, 102)] {
        let ctx = atlas.follow(link);
        assert_eq!(ctx.maximum_level, Some(cap));
        assert_eq!(ctx.offer_maximum, Some(cap));
        assert_eq!(link.offer_maximum, Some(cap));
        assert_eq!(ctx.anchor.as_ref().unwrap().offer_maximum, Some(cap));
        assert_eq!(link.option_count, Some(count));
        assert_eq!(
            atlas.pool(link).1.entries.len(),
            count.min(super::super::LIST_PAGE_SIZE)
        );
        let general = edit(link, None).unwrap();
        assert!(general.visit_scope.is_none());
        assert_eq!(general.option_count, Some(117));
        assert!(general.maximum_level.is_none());
        assert!(general.anchor.as_ref().unwrap().offer_maximum.is_none());
        for bad in ["0", "21", "08", "a"] {
            assert!(edit(link, Some(bad)).is_err());
        }
    }
    for (record, cap) in [
        ("feats-srd:6tDIVv2gafdO6GV4", 2),
        ("classfeatures:k7M9jedvt31AJ5ZR", 1),
        ("feats-srd:TC6zELq2BOqVfgMh", 2),
    ] {
        let ctx = atlas.context(record, None, None).unwrap();
        let link = ctx
            .pools
            .iter()
            .find(|l| l.title.ends_with("class feats"))
            .expect(record);
        let scoped = atlas.follow(link);
        assert_eq!(scoped.maximum_level, Some(cap));
        assert!(
            scoped
                .exits
                .iter()
                .any(|e| e.title.starts_with("Browse all"))
        );
        let wider = edit(link, Some("12")).unwrap();
        assert_eq!(wider.maximum_level, Some(12));
        assert!(wider.offer_maximum.is_none());
        assert!(wider.anchor.unwrap().visit_scope.is_none());
        assert!(wider.option_count > scoped.option_count);
    }
    let lowered = edit(second, Some("8")).unwrap();
    assert_eq!(lowered.option_count, Some(69));
    assert_eq!(
        lowered.anchor.as_ref().unwrap().visit_scope,
        second.visit_scope
    );
    let lowered_page = ProgressionLinkView {
        proposition: None,
        step: None,
        visit_scope: lowered.visit_scope.clone(),
        option_count: lowered.option_count,
        ..second.clone()
    };
    let (sources, members) = atlas.pool(&lowered_page);
    assert_eq!(members.entries.len(), 69);
    assert_eq!(
        sources
            .entries
            .iter()
            .filter(|s| s.choice.visit_scope == lowered.visit_scope)
            .count(),
        1
    );
    let raised = edit(first, Some("14")).unwrap();
    assert_eq!(raised.option_count, Some(102));
    assert!(raised.offer_maximum.is_none());
    assert!(raised.anchor.unwrap().visit_scope.is_none());
    let single = "classfeatures:8g6HzARbhfcgilP8";
    let combat = atlas.context(single, None, None).unwrap();
    assert_eq!(combat.pools.len(), 1);
    assert_eq!(combat.pools[0].option_count, Some(69));
    let combat_step = combat.pools[0].step.as_ref().unwrap();
    let first_step = first.step.as_ref().unwrap();
    let second_step = second.step.as_ref().unwrap();
    assert_eq!(combat_step.pool, first_step.pool);
    assert_ne!(combat_step.offer, first_step.offer);
    assert_ne!(first_step.pool, second_step.pool);
    assert_ne!(first_step.purpose, second_step.purpose);
    let general = atlas
        .context("feats-srd:D3SuA5MaKucO1flE", None, None)
        .unwrap();
    let general = general
        .pools
        .iter()
        .find(|p| p.option_count == Some(99))
        .unwrap();
    let (sources, page) = atlas.pool(general);
    let human = sources
        .entries
        .iter()
        .find(|s| s.provider.label == "Versatile Human")
        .unwrap();
    assert_eq!(
        human.choice.step.as_ref().unwrap().pool,
        general.step.as_ref().unwrap().pool
    );
    assert_eq!(page.step, general.step);
    let limited = edit(first, Some("4")).unwrap();
    let key = atlas
        .pool(first)
        .1
        .entries
        .into_iter()
        .find(|e| e.level == Some(6))
        .unwrap()
        .navigation
        .record_key;
    let ProgressionSubjectResult::ChoiceMembers { page, .. } = atlas
        .subject(
            id(&first.subject),
            limited.visit_scope.as_deref(),
            ProgressionSubjectRead::ChoiceMembers { members: vec![key] },
        )
        .unwrap()
    else {
        panic!()
    };
    // Only a link renamed for a daily slot needs a separate pool title.
    let mut expected = first_step.clone();
    assert_eq!(
        expected.pool_title.take().as_deref(),
        Some("Fighter class feats")
    );
    assert_eq!(page.step, Some(expected));
    assert_eq!(page.entries.len(), 1);
    assert_eq!(
        atlas
            .graph(single, None, ProgressionPathDirection::Outgoing)
            .record_routes
            .len(),
        69
    );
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
    let shield = "spells-srd:TVKNbcgTee19PXZR".to_string();
    assert!(atlas.context(&shield, None, None).unwrap().exits.is_empty());
    let all = atlas.graph(provider, None, ProgressionPathDirection::Outgoing);
    let mut seen = BTreeSet::new();
    for link in all
        .links
        .iter()
        .filter(|l| id(&l.neighbor.subject).starts_with("spells-srd:"))
    {
        let spell = id(&link.neighbor.subject);
        let pick = atlas
            .context(spell, link.neighbor.visit_scope.as_deref(), None)
            .unwrap();
        let next = pick
            .exits
            .iter()
            .find(|e| id(&e.subject) == PSI)
            .expect(spell);
        let current = atlas.follow(next);
        atlas.verify(PSI, &current, 2);
        assert_eq!(current.controls.len(), 1);
        let graph = atlas.graph(
            PSI,
            current.visit_scope.as_deref(),
            ProgressionPathDirection::Outgoing,
        );
        assert!(graph.links.iter().all(|l| id(&l.neighbor.subject) != spell));
        seen.insert((current.controls[0].selected[0].key.clone(), spell));
    }
    assert_eq!(seen.len(), 12);
    let source = &selected;
    let count = 3;
    {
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
        assert_eq!(inputs.controls.len(), 1);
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
            .context(PSI, selected.visit_scope.as_deref(), None)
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
    let adopted = atlas
        .graph("feats-srd:ihN8gkHSdPG9Trte", None, Outgoing)
        .decisions
        .unwrap();
    assert!(adopted.direct_options.is_none());
    let [choice] = adopted.choices.as_slice() else {
        panic!("Expected one ancestry decision")
    };
    assert_eq!(choice.option_count, Some(54));
    let (_, options) = atlas.pool(choice);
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
    assert!(
        atlas
            .context(
                key,
                None,
                Some(("own-ancestry", Set, &human.navigation.record_key))
            )
            .is_err()
    );
    let opened = atlas.follow(elf);
    assert!(
        opened
            .exits
            .iter()
            .any(|l| l.title == "View full Elf progression")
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
    let initial = atlas.context(champion, None, None).unwrap();
    assert!(initial.controls.is_empty());
    atlas.verify_headers(champion, &initial, 8);
    for value in ["deities:BNycwu3I21dTh4D9", "none"] {
        assert!(
            atlas
                .context(champion, None, Some(("current-deity", Set, value)))
                .is_err()
        );
    }
    let choices = atlas
        .graph(champion, None, ProgressionPathDirection::Outgoing)
        .decisions
        .unwrap()
        .choices;
    let direct = choices
        .iter()
        .find(|l| id(&l.subject) == BuildChoice::Cause.id())
        .unwrap();
    assert!(atlas.follow(direct).controls.is_empty());
    assert_eq!(atlas.pool(direct).1.entries.len(), 7);
    let mut kinds = BTreeSet::new();
    let mut pools = BTreeSet::new();
    for (key, total) in [
        ("deities:BNycwu3I21dTh4D9", 5), // Sarenrae, holy
        ("deities:QRkcFciCOmFoxF1B", 5), // Asmodeus, unholy
        ("deities:d56paSkcwvll2OhR", 7), // Abadar, either
        ("deities:0xCttKr5oqjirGCe", 3), // Aakriti, neither
    ] {
        let mut scope = ChoiceScope::parse(direct.visit_scope.as_deref().unwrap()).unwrap();
        scope.prior = Some(RecordKey::parse(key).unwrap());
        let link = choices::link(&scope, None, Some(total)).unwrap();
        let path = atlas.follow(&link);
        assert!(path.controls.is_empty());
        assert_eq!(path.option_count, Some(total));
        assert_eq!(path.exits.len(), 1);
        assert_eq!(path.exits[0].visit_scope, direct.visit_scope);
        let names: BTreeSet<_> = atlas
            .pool(&link)
            .1
            .entries
            .into_iter()
            .map(|e| e.title)
            .collect();
        assert_eq!(names.len(), total);
        assert!(kinds.insert(names));
        assert!(pools.insert(atlas.pool(&link).1.step.unwrap().pool));
        assert!(
            atlas
                .subject(
                    id(&link.subject),
                    link.visit_scope.as_deref(),
                    ProgressionSubjectRead::InputOptions {
                        subject: link.subject.clone(),
                        input: "current-deity".into(),
                        query: String::new(),
                        offset: 0
                    }
                )
                .is_err()
        );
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
        let trace = &collections::trace(wizard, &row.navigation.record_key, Some(62));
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
    let trace = &collections::trace(spell, later, None);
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

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_shared_choice_identity() {
    let atlas = Atlas::open();
    let subject = ProgressionSubjectRead::ChoiceOverview {};
    let ProgressionSubjectResult::ChoiceOverview { sources, .. } =
        atlas.subject("deity", None, subject).unwrap()
    else {
        panic!()
    };
    let by = |title: &str| {
        sources
            .entries
            .iter()
            .find(|s| s.provider.label == title)
            .unwrap()
    };
    let step = |title: &str| by(title).choice.step.as_ref().unwrap();
    let champion = step("Champion");
    let cleric = step("Cleric Dedication");
    let avenger = step("Avenger");
    let vindicator = step("Vindicator");
    assert_eq!(champion.pool, cleric.pool);
    assert_eq!(avenger.pool, vindicator.pool);
    assert_ne!(avenger.offer, vindicator.offer);
    assert_ne!(avenger.pool, champion.pool);
    assert_eq!(avenger.purpose, champion.purpose);
    assert_ne!(step("Syncretism").purpose, champion.purpose);
    let member = "deities:JFyAEoCo32fl3b74";
    for title in [
        "Champion",
        "Cleric Dedication",
        "Avenger",
        "Vindicator",
        "Syncretism",
    ] {
        let source = by(title);
        let read = |members| {
            atlas.subject(
                "deity",
                source.choice.visit_scope.as_deref(),
                ProgressionSubjectRead::ChoiceMembers { members },
            )
        };
        let ProgressionSubjectResult::ChoiceMembers { page, .. } =
            read(vec![member.into()]).unwrap()
        else {
            panic!()
        };
        assert_eq!(page.step, source.choice.step);
        assert_eq!(page.entries.len(), 1);
        let selection = &page.entries[0].actions[0];
        let outgoing = atlas.graph(
            member,
            selection.visit_scope.as_deref(),
            ProgressionPathDirection::Outgoing,
        );
        let facts = outgoing.decisions.as_ref().unwrap();
        assert_eq!(
            facts.facts.iter().any(|f| f.title == "Trained in Nature"),
            matches!(title, "Champion" | "Cleric Dedication" | "Avenger"),
            "{title}"
        );
        let incoming = atlas.graph(
            member,
            selection.visit_scope.as_deref(),
            ProgressionPathDirection::Incoming,
        );
        assert!(
            incoming
                .decisions
                .unwrap()
                .choices
                .iter()
                .any(|c| c.step == source.choice.step)
        );
        assert!(read(vec![]).is_err());
        assert!(read(vec![member.into(), member.into()]).is_err());
        assert!(read(vec!["invalid".into()]).is_err());
        assert!(read(vec![member.into(); 73]).is_err());
    }
}
