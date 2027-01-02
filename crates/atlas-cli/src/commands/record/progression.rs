//! CLI transport for focused, generation-bound progression reads.
mod offers;
use crate::{
    client::{ClientOptions, connect},
    commands::{
        followup::{shell_command, workspace_args},
        product::{app_result, report_app_error},
    },
};
use atlas_app_model::{
    AppError, AppErrorCode, ProgressionAccessEntryView, ProgressionAccessMechanismView,
    ProgressionAccessOccurrenceView, ProgressionAccessPageView, ProgressionAccessPoolKind,
    ProgressionAvailableThroughView, ProgressionEntryView, ProgressionGrantView,
    ProgressionGraphLinkView, ProgressionGraphPageView, ProgressionOutcomeSection,
    ProgressionPageView, ProgressionPathDirection, ProgressionPoolId, ProgressionPoolPageView,
    ProgressionRead, ProgressionRelatedSubjectView, ProgressionRequirementBody,
    ProgressionRequirementView, ProgressionResult, ProgressionRouteLevelView,
    ProgressionRoutePrerequisitePolicy, ProgressionSelectorView, ProgressionSubject,
    ProgressionView,
};
use atlas_app_service::{ProgressionRecordInput, ReadExecutionContext};
use atlas_cli_support::{CliPathMode, write_json_data};
use clap::{Args, ValueEnum};
use serde_json::{Value, json};
use std::{ffi::OsStr, ops::ControlFlow, path::PathBuf, process::ExitCode};

#[derive(Debug, Args)]
#[command(
    after_help = "Examples:\n  atlas record progression 'Medic Dedication'\n  atlas record progression 'Battle Medicine' --direction required-by --json\n  atlas record progression 'Medic Dedication' --direction pool --pool archetype-feats\n  atlas record progression 'Apparition Attunement' --json\n\nFor spell paths, follow the printed command or JSON open_args on a choice, path control or selected member. Use remove_args to withdraw a selection and next_args to continue a page."
)]
pub(crate) struct ProgressionOptions {
    #[arg(add = clap_complete::ArgValueCompleter::new(crate::commands::completions::record_keys), help = "Canonical record key or an exact unambiguous name")]
    record: String,
    #[arg(long,requires="artifact_generation", conflicts_with_all=["pool","access_section","include_entry_requirements"], help="Replay a spell choice or path returned in open_args")]
    follow: Option<String>,
    #[arg(long, requires = "follow", help = "Filter potential options by name")]
    spell_name: Option<String>,
    #[arg(
        long,
        requires = "follow",
        help = "Filter potential options by printed rank"
    )]
    spell_rank: Option<String>,
    #[arg(long, requires = "follow", help = "Filter potential options by trait")]
    spell_trait: Option<String>,
    #[arg(long, requires = "follow", help = "Filter potential options by rarity")]
    spell_rarity: Option<String>,
    #[arg(
        long,
        value_enum,
        default_value = "overview",
        help = "Choose the overview or a focused progression read"
    )]
    direction: Direction,
    #[arg(long, value_parser = parse_pool, add = clap_complete::ArgValueCompleter::new(complete_pool), help = "Pool from the overview, such as archetype-feats or ancestry:elf")]
    pool: Option<ProgressionPoolId>,
    #[arg(long, value_enum, help = "Read one section of available-through")]
    access_section: Option<AccessSection>,
    #[arg(
        long,
        requires = "artifact_generation",
        help = "Continue a focused read at its returned page offset using the canonical record key"
    )]
    offset: Option<usize>,
    #[arg(
        long,
        help = "Read only the artifact generation from the previous result"
    )]
    artifact_generation: Option<String>,
    #[arg(
        long,
        requires = "json",
        help = "Include ordinary prerequisites and matching evidence for each embedded access entry"
    )]
    include_entry_requirements: bool,
    #[arg(long, help = "Override the SQLite workspace path")]
    index: Option<PathBuf>,
    #[arg(long, value_enum, default_value_t = CliPathMode::Global, help = "Use global runtime paths or checkout-local repo paths")]
    path_mode: CliPathMode,
    #[arg(long, help = "Emit the standard JSON envelope")]
    pub(crate) json: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Direction {
    Overview,
    Prerequisites,
    RequiredBy,
    AvailableThrough,
    IncomingConnections,
    OutgoingConnections,
    Pool,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum AccessSection {
    Providers,
    Ancestry,
}

use ProgressionAccessPoolKind as PoolKind;

const ACCESS_POOLS: [PoolKind; 9] = [
    PoolKind::ClassFeats,
    PoolKind::ClassFeatures,
    PoolKind::ClassChoices,
    PoolKind::ClassArchetypeEntries,
    PoolKind::ClassArchetypeDedication,
    PoolKind::FixedGrants,
    PoolKind::ArchetypeFeats,
    PoolKind::MulticlassFeats,
    PoolKind::Selectable,
];

fn access_pool_name(kind: PoolKind) -> &'static str {
    match kind {
        PoolKind::ClassFeats => "class-feats",
        PoolKind::ClassFeatures => "class-features",
        PoolKind::ClassChoices => "class-choices",
        PoolKind::ClassArchetypeEntries => "class-archetype-entries",
        PoolKind::ClassArchetypeDedication => "class-archetype-dedication",
        PoolKind::FixedGrants => "fixed-grants",
        PoolKind::ArchetypeFeats => "archetype-feats",
        PoolKind::MulticlassFeats => "multiclass-feats",
        PoolKind::Selectable => "selectable",
    }
}

fn parse_pool(token: &str) -> Result<ProgressionPoolId, String> {
    if let Some(trait_key) = token.strip_prefix("ancestry:").filter(|v| !v.is_empty()) {
        return Ok(ProgressionPoolId::Ancestry {
            trait_key: trait_key.into(),
        });
    }
    ACCESS_POOLS
        .into_iter()
        .find(|kind| access_pool_name(*kind) == token)
        .map(|access_pool| ProgressionPoolId::Access { access_pool })
        .ok_or_else(|| format!("Unknown pool {token:?}. Use a pool returned by the overview."))
}

fn complete_pool(prefix: &OsStr) -> Vec<clap_complete::CompletionCandidate> {
    let Some(prefix) = prefix.to_str() else {
        return Vec::new();
    };
    ACCESS_POOLS
        .into_iter()
        .map(access_pool_name)
        .chain(["ancestry:"])
        .filter(|name| name.starts_with(prefix))
        .map(clap_complete::CompletionCandidate::new)
        .collect()
}

fn pool_arg(pool: &ProgressionPoolId) -> String {
    match pool {
        ProgressionPoolId::Ancestry { trait_key } => format!("ancestry:{trait_key}"),
        ProgressionPoolId::Access { access_pool } => access_pool_name(*access_pool).into(),
    }
}

impl ProgressionOptions {
    fn spell_filters(&self) -> impl Iterator<Item = (&'static str, &String)> {
        [
            ("spell_name", &self.spell_name),
            ("spell_rank", &self.spell_rank),
            ("spell_trait", &self.spell_trait),
            ("spell_rarity", &self.spell_rarity),
        ]
        .into_iter()
        .filter_map(|(key, value)| value.as_ref().map(|value| (key, value)))
    }

    fn read(&self) -> Result<ProgressionRead, String> {
        if self.pool.is_some() && self.direction != Direction::Pool {
            return Err("--pool requires --direction pool.".into());
        }
        if self.access_section.is_some() && self.direction != Direction::AvailableThrough {
            return Err("--access-section requires --direction available-through.".into());
        }
        let include_entry_requirements = self.include_entry_requirements;
        if include_entry_requirements
            && !matches!(
                self.direction,
                Direction::Overview | Direction::AvailableThrough | Direction::Pool
            )
        {
            return Err(
                "--include-entry-requirements requires overview, available-through or pool.".into(),
            );
        }
        let offset = self.offset.unwrap_or_default();
        Ok(match self.direction {
            Direction::Overview if self.offset.is_none() || self.follow.is_some() => {
                ProgressionRead::Overview {
                    include_entry_requirements,
                    include_first_pool: true,
                    include_ancestry_evidence: false,
                    include_workspace_header: false,
                }
            }
            Direction::Prerequisites if self.offset.is_none() => ProgressionRead::Prerequisites {},
            Direction::RequiredBy => ProgressionRead::RequiredBy { offset },
            Direction::AvailableThrough => match self.access_section {
                Some(AccessSection::Providers) => ProgressionRead::AccessProviders {
                    include_entry_requirements,
                    offset,
                },
                Some(AccessSection::Ancestry) => ProgressionRead::AncestryRoutes {
                    include_entry_requirements,
                    offset,
                    include_ancestry_evidence: false,
                },
                None if self.offset.is_none() => ProgressionRead::AvailableThrough {
                    include_entry_requirements,
                    include_ancestry_evidence: false,
                },
                None => return Err("Paging available-through requires --access-section.".into()),
            },
            Direction::IncomingConnections | Direction::OutgoingConnections => {
                ProgressionRead::Graph {
                    direction: if self.direction == Direction::IncomingConnections {
                        ProgressionPathDirection::Incoming
                    } else {
                        ProgressionPathDirection::Outgoing
                    },
                    offset,
                    scope: None,
                }
            }
            Direction::Pool => ProgressionRead::Pool {
                include_entry_requirements,
                pool: self
                    .pool
                    .clone()
                    .ok_or("--direction pool requires --pool.")?,
                offset,
            },
            _ => return Err("Choose a pageable direction with --offset.".into()),
        })
    }

    fn subject(&self) -> Result<ProgressionRecordInput, String> {
        if self.offset.is_some() || self.follow.is_some() {
            let key = atlas_domain::RecordKey::parse(&self.record).map_err(
                |_| "Use the canonical record key from the original result with --offset.",
            )?;
            Ok(ProgressionRecordInput::Key(key))
        } else {
            Ok(ProgressionRecordInput::Reference(self.record.clone()))
        }
    }
}

pub(crate) fn run(options: ProgressionOptions) -> Result<ExitCode, String> {
    let (read, subject) = match options
        .read()
        .and_then(|read| Ok((read, options.subject()?)))
    {
        Ok(pair) => pair,
        Err(message) => {
            return report_app_error(
                AppError::new(AppErrorCode::InvalidRequest, message),
                options.json,
            );
        }
    };
    let workspace = workspace_args(options.path_mode, options.index.as_deref());
    let service = match connect(ClientOptions {
        search_profile: None,
        path_mode: crate::cli::runtime_path_mode(options.path_mode),
        index: options.index.clone(),
        embedding_cache: None,
        retrieval_mode: atlas_app_service::AppServiceRetrievalMode::OnDemandNoQueryInference,
    }) {
        Ok(service) => service,
        Err(error) => return report_app_error(error, options.json),
    };
    // Answer continuations carry a canonical key and generation. Their
    // service read checks both without materializing an unused overview.
    if let (Some(token), Some(generation)) = (&options.follow, &options.artifact_generation)
        && options.direction == Direction::Overview
        && token.starts_with(&format!("v3/{generation}/"))
    {
        let followup = Followup {
            key: &options.record,
            generation,
            workspace: workspace.as_deref().ok(),
            json: options.json,
            include_entry_requirements: options.include_entry_requirements,
        };
        return offers::inputs::follow(&service, &followup, token, &options);
    }
    let mut view = match app_result(
        service.read_progression(
            subject,
            read,
            options.artifact_generation.clone(),
            &ReadExecutionContext::uncancellable(),
        ),
        options.json,
    )? {
        ControlFlow::Continue(view) => view,
        ControlFlow::Break(exit) => return Ok(exit),
    };
    let followup = Followup {
        key: &view.record.navigation.record_key,
        generation: &view.artifact_generation,
        workspace: workspace.as_deref().ok(),
        json: options.json,
        include_entry_requirements: options.include_entry_requirements,
    };
    if let Some(token) = &options.follow {
        return offers::follow(&service, &view, &options, &followup, token);
    }
    let path = if options.direction == Direction::Overview {
        match app_result(offers::inputs::initial(&service, &followup), options.json)? {
            ControlFlow::Continue(context) => context,
            ControlFlow::Break(exit) => return Ok(exit),
        }
    } else {
        None
    };
    if options.json {
        let mut output = serde_json::to_value(&view).map_err(|error| error.to_string())?;
        remove_graph_metadata(&mut output);
        super::navigation::bind_nested(&mut output, &view.artifact_generation);
        followup.bind_json(&view.result, &mut output["result"]);
        offers::present(&view.result, &followup, Some(&mut output["result"]));
        if let Some(path) = path {
            offers::inputs::present(&path, &followup, Some(&mut output));
        }
        if let Err(reason) = workspace {
            output["followup_unavailable"] = json!(reason);
        }
        write_json_data(output)?;
    } else {
        omit_previewed_spells(&mut view.result);
        print_view(&view, &followup);
        offers::present(&view.result, &followup, None);
        if let Some(path) = path {
            offers::inputs::present(&path, &followup, None);
        }
        if let Err(reason) = workspace {
            println!("{reason}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub(super) fn open_args(
    key: &str,
    generation: &str,
    workspace: &[String],
    json: bool,
) -> Vec<String> {
    let mut args = progression_args(generation, workspace, json);
    args.extend(["--".into(), key.into()]);
    args
}

fn remove_graph_metadata(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            fields.remove("subject_key");
            for child in fields.values_mut() {
                remove_graph_metadata(child);
            }
        }
        Value::Array(items) => {
            for item in items {
                remove_graph_metadata(item);
            }
        }
        _ => {}
    }
}

fn progression_args(generation: &str, workspace: &[String], json: bool) -> Vec<String> {
    let mut args = vec![
        "atlas".into(),
        "record".into(),
        "progression".into(),
        format!("--artifact-generation={generation}"),
    ];
    args.extend_from_slice(workspace);
    if json {
        args.push("--json".into());
    }
    args
}

#[derive(Clone, Copy)]
enum PageRead<'a> {
    Prerequisites,
    RequiredBy,
    Providers,
    Ancestry,
    Connections(ProgressionPathDirection),
    Pool(&'a ProgressionPoolId),
}

struct Followup<'a> {
    key: &'a str,
    generation: &'a str,
    workspace: Option<&'a [String]>,
    json: bool,
    include_entry_requirements: bool,
}

impl Followup<'_> {
    fn command(&self, read: PageRead<'_>, offset: Option<usize>) -> Option<Vec<String>> {
        let mut args = progression_args(self.generation, self.workspace?, self.json);
        match read {
            PageRead::Prerequisites => args.push("--direction=prerequisites".into()),
            PageRead::RequiredBy => args.push("--direction=required-by".into()),
            PageRead::Providers | PageRead::Ancestry => {
                args.push("--direction=available-through".into());
                args.push(match read {
                    PageRead::Providers => "--access-section=providers".into(),
                    _ => "--access-section=ancestry".into(),
                });
            }
            PageRead::Connections(direction) => args.push(
                match direction {
                    ProgressionPathDirection::Incoming => "--direction=incoming-connections",
                    ProgressionPathDirection::Outgoing => "--direction=outgoing-connections",
                }
                .into(),
            ),
            PageRead::Pool(pool) => {
                args.extend([
                    "--direction=pool".into(),
                    format!("--pool={}", pool_arg(pool)),
                ]);
            }
        }
        if self.include_entry_requirements
            && matches!(
                read,
                PageRead::Pool(_) | PageRead::Providers | PageRead::Ancestry
            )
        {
            args.push("--include-entry-requirements".into());
        }
        if let Some(offset) = offset {
            args.push(format!("--offset={offset}"));
        }
        args.extend(["--".into(), self.key.into()]);
        Some(args)
    }

    fn next_json(&self, node: &mut Value, read: PageRead<'_>, offset: Option<usize>) {
        if let Some(args) = offset.and_then(|offset| self.command(read, Some(offset))) {
            node["next_args"] = json!(args);
        }
    }

    fn next_text(&self, read: PageRead<'_>, offset: Option<usize>) {
        if let Some(args) = offset.and_then(|offset| self.command(read, Some(offset))) {
            println!("  Next page: {}", shell_command(&args));
        }
    }

    fn bind_available_json(&self, view: &ProgressionAvailableThroughView, node: &mut Value) {
        self.next_json(
            &mut node["access_providers"],
            PageRead::Providers,
            view.access_providers.next_offset,
        );
        self.next_json(
            &mut node["ancestry_routes"],
            PageRead::Ancestry,
            view.ancestry_routes.next_offset,
        );
    }

    fn bind_pool_json(&self, view: &ProgressionPoolPageView, node: &mut Value) {
        self.next_json(
            &mut node["page"],
            PageRead::Pool(&view.pool),
            view.page.next_offset,
        );
    }

    fn bind_json(&self, view: &ProgressionResult, node: &mut Value) {
        match view {
            ProgressionResult::Overview(overview) => {
                self.next_json(
                    &mut node["required_by"],
                    PageRead::RequiredBy,
                    overview.required_by.next_offset,
                );
                self.bind_available_json(
                    &overview.available_through,
                    &mut node["available_through"],
                );
                if let Some(preview) = &overview.pool_preview {
                    self.bind_pool_json(preview, &mut node["pool_preview"]);
                }
                for (index, pool) in overview.ancestry_feat_pools.iter().enumerate() {
                    let id = ProgressionPoolId::Ancestry {
                        trait_key: pool.trait_key.clone(),
                    };
                    if let Some(args) = self.command(PageRead::Pool(&id), None) {
                        node["ancestry_feat_pools"][index]["open_args"] = json!(args);
                    }
                }
                for (index, pool) in overview.access_pools.iter().enumerate() {
                    let id = ProgressionPoolId::Access {
                        access_pool: pool.kind,
                    };
                    if let Some(args) = self.command(PageRead::Pool(&id), None) {
                        node["access_pools"][index]["open_args"] = json!(args);
                    }
                }
                for (field, direction, page) in [
                    (
                        "incoming",
                        ProgressionPathDirection::Incoming,
                        overview.incoming.as_ref(),
                    ),
                    (
                        "outgoing",
                        ProgressionPathDirection::Outgoing,
                        overview.outgoing.as_ref(),
                    ),
                ] {
                    if page.is_some_and(has_connections)
                        && let Some(args) = self.command(PageRead::Connections(direction), None)
                    {
                        node[field]["open_args"] = json!(args);
                    }
                }
            }
            ProgressionResult::Prerequisites { .. }
            | ProgressionResult::GraphRoot { .. }
            | ProgressionResult::SearchMatches(_)
            | ProgressionResult::DirectOptions { .. } => {}
            ProgressionResult::RequiredBy { page } => {
                self.next_json(&mut node["page"], PageRead::RequiredBy, page.next_offset);
            }
            ProgressionResult::AvailableThrough(available) => {
                self.bind_available_json(available, node)
            }
            ProgressionResult::AccessProviders { page } => {
                self.next_json(&mut node["page"], PageRead::Providers, page.next_offset);
            }
            ProgressionResult::AncestryRoutes { page } => {
                self.next_json(&mut node["page"], PageRead::Ancestry, page.next_offset);
            }
            ProgressionResult::Graph {
                direction, page, ..
            } => {
                self.next_json(
                    &mut node["page"],
                    PageRead::Connections(*direction),
                    page.next_offset,
                );
                if let Some(args) = self.command(requirements_read(*direction), None) {
                    node["requirement_args"] = json!(args);
                }
            }
            ProgressionResult::Pool(pool) => self.bind_pool_json(pool, node),
        }
    }
}

fn has_connections(page: &ProgressionGraphPageView) -> bool {
    page.casting.is_some()
        || !page.source_notes.is_empty()
        || !page.grants.is_empty()
        || !page.contributions.is_empty()
        || !page.links.is_empty()
        || !page.record_routes.is_empty()
        || !page.dependents.is_empty()
        || page.next_offset.is_some()
}

fn requirements_read(direction: ProgressionPathDirection) -> PageRead<'static> {
    match direction {
        ProgressionPathDirection::Incoming => PageRead::Prerequisites,
        ProgressionPathDirection::Outgoing => PageRead::RequiredBy,
    }
}

fn connection_heading(direction: ProgressionPathDirection) -> &'static str {
    match direction {
        ProgressionPathDirection::Incoming => "Incoming connections",
        ProgressionPathDirection::Outgoing => "Outgoing connections",
    }
}

// A page can carry one neighbor through multiple route families. Keep their
// first-seen order and collect later evidence even when the preview is full.
struct Connections<'a> {
    grants: Vec<&'a ProgressionGrantView>,
    contributions: Vec<Vec<&'a ProgressionGraphLinkView>>,
    neighbors: Vec<Neighbor<'a>>,
}

struct Neighbor<'a> {
    spell_search: Option<&'a atlas_app_model::ReferenceFilterActionView>,
    identity: Option<&'a atlas_app_model::ProgressionRecordIdentityView>,
    level: Option<u8>,
    subject: ProgressionSubject,
    label: &'a str,
    routes: Vec<&'a ProgressionAccessOccurrenceView>,
    relations: Vec<&'a ProgressionRelatedSubjectView>,
    records: Vec<&'a ProgressionEntryView>,
    dependents: Vec<&'a ProgressionEntryView>,
}

impl<'a> Neighbor<'a> {
    /// The normal-entry offer already prints these exact clauses. Only the
    /// service can decide whether the witnessed provider can be omitted.
    fn offer_covers_tree(&self) -> bool {
        let ([route], [entry]) = (self.routes.as_slice(), self.records.as_slice()) else {
            return false;
        };
        let (Some(matched), Some(qualification)) = (
            entry.condensable_match.as_deref(),
            route.qualification.as_deref(),
        ) else {
            return false;
        };
        if route.kind != atlas_app_model::ProgressionAccessRole::Offer
            || route.target != entry.navigation.record_key
            || qualification.prerequisite_policy != ProgressionRoutePrerequisitePolicy::Applies
            || !qualification.waived_requirements.is_empty()
        {
            return false;
        }
        let atlas_app_model::ProgressionResidualView::Required { requirements } =
            qualification.at_normal_entry()
        else {
            return false;
        };
        let leaves = witnessed_leaves(&entry.requirements);
        let Some(provider) = leaves.iter().find(|leaf| leaf.path == matched) else {
            return false;
        };
        if !matches!(
            &provider.body,
            ProgressionRequirementBody::Record { record_key, qualification }
                if record_key == &route.provider && qualification.is_identity()
        ) {
            return false;
        }
        // Removing one witness can leave an AllOf around several siblings.
        // Unwrap only the same group, with the same source and navigation.
        let requirements = match requirements.as_slice() {
            [group] if matches!(group.body, ProgressionRequirementBody::AllOf { .. }) => {
                let [root] = entry.requirements.as_slice() else {
                    return false;
                };
                if !matches!(root.body, ProgressionRequirementBody::AllOf { .. })
                    || root.path != group.path
                    || root.subject_key != group.subject_key
                    || root.source_location != group.source_location
                    || root.navigation != group.navigation
                    || root.label_is_summary
                    || group.label_is_summary
                {
                    return false;
                }
                group.children()
            }
            nodes => nodes,
        };
        let others = leaves.iter().filter(|leaf| leaf.path != matched);
        !requirements.is_empty()
            && others.clone().count() == requirements.len()
            && others.zip(requirements).all(|(other, required)| {
                other.path == required.path
                    && other.body == required.body
                    && other.subject_key == required.subject_key
                    && other.source_location == required.source_location
                    && other.navigation == required.navigation
            })
    }

    fn add_route(&mut self, route: &'a ProgressionAccessOccurrenceView) {
        if !self.routes.iter().any(|other| other.id == route.id) {
            self.routes.push(route);
        }
    }
}

impl<'a> Connections<'a> {
    fn neighbor(
        &mut self,
        subject: &ProgressionSubject,
        label: &'a str,
        limit: usize,
    ) -> Option<&mut Neighbor<'a>> {
        if let Some(i) = self.neighbors.iter().position(|n| &n.subject == subject) {
            return Some(&mut self.neighbors[i]);
        }
        if self.grants.len() + self.contributions.len() + self.neighbors.len() >= limit {
            return None;
        }
        self.neighbors.push(Neighbor {
            spell_search: None,
            subject: subject.clone(),
            label,
            routes: Vec::new(),
            relations: Vec::new(),
            identity: None,
            level: None,
            records: Vec::new(),
            dependents: Vec::new(),
        });
        self.neighbors.last_mut()
    }

    fn collect(page: &'a ProgressionGraphPageView, incoming: bool, limit: usize) -> Self {
        use atlas_app_model::ProgressionPathAccessView::{Access, Relation};
        let mut seen = std::collections::BTreeSet::new();
        let grants = page
            .grants
            .iter()
            .filter(|g| seen.insert(&g.id))
            .take(limit)
            .collect();
        let mut rows = Self {
            grants,
            contributions: vec![],
            neighbors: Vec::new(),
        };
        for group in decision_groups(&page.contributions) {
            if rows.grants.len() + rows.contributions.len() >= limit {
                break;
            }
            rows.contributions.push(group);
        }
        for link in &page.links {
            // A grant owns all its rank destinations, including cells in its table.
            if !incoming
                && let Relation(r) = &link.route
                && r.outcome()
                    .and_then(|o| o.grant_id.as_ref())
                    .is_some_and(|id| seen.contains(id))
            {
                continue;
            }
            let Some(row) = rows.neighbor(&link.neighbor.subject, &link.neighbor.label, limit)
            else {
                continue;
            };
            row.identity = link.neighbor.identity.as_ref();
            row.spell_search = link.neighbor.spell_search.as_ref();
            row.level = link.neighbor.level;
            match &link.route {
                Access(route) => row.add_route(route),
                Relation(r) => {
                    if !row.relations.iter().any(|other| other.id == r.id) {
                        row.relations.push(r);
                    }
                }
            }
        }
        for (entries, dependent) in [(&page.record_routes, false), (&page.dependents, true)] {
            for entry in entries {
                let subject = ProgressionSubject::Record {
                    record_key: entry.navigation.record_key.clone(),
                };
                let Some(row) = rows.neighbor(&subject, &entry.title, limit) else {
                    continue;
                };
                row.identity = entry.identity.as_ref();
                row.level = entry.level;
                for route in &entry.routes {
                    row.add_route(route);
                }
                if dependent {
                    row.dependents.push(entry);
                } else if entry.routes.is_empty() || !entry.witnesses.is_empty() {
                    row.records.push(entry);
                }
            }
        }
        rows
    }
}

fn decision_groups(links: &[ProgressionGraphLinkView]) -> Vec<Vec<&ProgressionGraphLinkView>> {
    let mut groups = Vec::<Vec<&ProgressionGraphLinkView>>::new();
    let mut ids = std::collections::BTreeMap::new();
    for link in links {
        let Some(c) = &link.contribution else {
            continue;
        };
        let idx = *ids.entry(&c.decision_id).or_insert_with(|| {
            groups.push(vec![]);
            groups.len() - 1
        });
        groups[idx].push(link);
    }
    groups
}

fn contributed_rows(links: &[&ProgressionGraphLinkView], source: bool) {
    let Some(first) = links.first().and_then(|l| l.contribution.as_ref()) else {
        return;
    };
    if source {
        line(4, &first.provider.label);
    }
    let level = match &links[0].route {
        atlas_app_model::ProgressionPathAccessView::Relation(r) => r.level,
        _ => None,
    };
    let mut heading = title_at_level(first.instruction.trim_end_matches('.'), level);
    if let Some(rank) = first.rank {
        heading.push_str(&format!(" · Rank {rank}"));
    }
    line(4, &heading);
    if !first.guidance.is_empty() {
        line(4, &first.guidance);
    }
    for group in links.chunk_by(|a, b| {
        a.contribution.as_ref().map(|c| &c.group_id) == b.contribution.as_ref().map(|c| &c.group_id)
    }) {
        let Some(input) = &group[0].contribution else {
            continue;
        };
        line(6, &input.input.label);
        for members in group.chunk_by(|a, b| {
            let (Some(a), Some(b)) = (&a.contribution, &b.contribution) else {
                return false;
            };
            a.member_label == b.member_label && a.restriction == b.restriction
        }) {
            let Some(c) = &members[0].contribution else {
                continue;
            };
            let names = members
                .iter()
                .map(|l| l.neighbor.label.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            if let Some(role) = &c.member_label {
                line(8, &format!("{role} · {names}"));
            } else {
                line(8, &names);
            }
            if let Some(rule) = &c.restriction {
                line(10, rule);
            }
        }
    }
}

fn rule_command(
    navigation: &atlas_app_model::RecordNavigationView,
    followup: &Followup<'_>,
) -> Option<String> {
    let mut args = vec![
        "atlas".into(),
        "record".into(),
        "get".into(),
        "--navigation".into(),
        super::navigation::Locator::new(followup.generation, navigation)
            .compact()
            .to_string(),
    ];
    args.extend_from_slice(followup.workspace?);
    Some(shell_command(&args))
}

// Keep ranks in columns, including the marked top slot and ranks with no slots.
fn daily_table(table: &atlas_app_model::ProgressionGrantTableView) -> Vec<String> {
    let headers = table
        .columns
        .iter()
        .map(|label| label.strip_prefix("Rank ").unwrap_or(label))
        .collect::<Vec<_>>();
    let mut widths = headers
        .iter()
        .map(|text| text.chars().count())
        .collect::<Vec<_>>();
    for row in &table.rows {
        for (cell, width) in row.cells.iter().zip(&mut widths) {
            *width = (*width).max(cell.text.chars().count());
        }
    }
    let format = |values: Vec<&str>| {
        values
            .iter()
            .zip(&widths)
            .map(|(value, width)| format!("{value:>width$}"))
            .collect::<Vec<_>>()
            .join("  ")
    };
    std::iter::once(format(headers))
        .chain(
            table
                .rows
                .iter()
                .map(|row| format(row.cells.iter().map(|cell| cell.text.as_str()).collect())),
        )
        .collect()
}

// Only serialize the editable predicates used by spell browsing. An
// unsupported branch suppresses the whole command, not just that clause.
fn spell_search_command(
    filter: &atlas_domain::QueryPredicate,
    workspace: &[String],
) -> Option<String> {
    use atlas_domain::{QueryCompare, QueryExpression as Expr, QueryLiteral as Lit, QuerySetMatch};

    fn term(filter: &atlas_domain::QueryPredicate) -> Option<String> {
        Some(match &filter.expression {
            Expr::AllOf { children } | Expr::AnyOf { children } if !children.is_empty() => {
                let op = if matches!(filter.expression, Expr::AllOf { .. }) {
                    " && "
                } else {
                    " || "
                };
                let terms = children.iter().map(term).collect::<Option<Vec<_>>>()?;
                format!("({})", terms.join(op))
            }
            Expr::Not { predicate } => format!("!({})", term(predicate)?),
            Expr::In { field, values }
                if matches!(
                    field.as_str(),
                    "kind" | "source.pack.id" | atlas_domain::query::RECORD_KEY
                ) =>
            {
                format!("{field} in {}", json!(values))
            }
            Expr::Compare {
                field,
                op: QueryCompare::Eq,
                value,
            } if matches!(
                field.as_str(),
                "kind" | "spell.focus" | "spell.rank" | "spell.deals_damage" | "rarity"
            ) =>
            {
                format!("{field} == {}", json!(value))
            }
            Expr::Compare {
                field,
                op: QueryCompare::Lte,
                value,
            } if field == "spell.rank" => format!("{field} <= {}", json!(value)),
            Expr::SetMatch {
                field,
                op: QuerySetMatch::IncludesAny,
                values,
            } if matches!(field.as_str(), "spell.traditions" | "traits") && !values.is_empty() => {
                let terms = values
                    .iter()
                    .map(|v| format!("{} in {field}", json!(v)))
                    .collect::<Vec<_>>();
                let expression = terms.join(" || ");
                if terms.len() == 1 {
                    expression
                } else {
                    format!("({expression})")
                }
            }
            _ => return None,
        })
    }

    let Expr::AllOf { children } = &filter.expression else {
        return None;
    };
    let mut args = vec!["atlas".into(), "search".into()];
    let mut clauses = children.as_slice();
    // A kind inside one side of a union cannot constrain the whole search.
    if let Some((first, rest)) = clauses.split_first()
        && let Expr::In { field, values } = &first.expression
        && field == "kind"
    {
        if values.is_empty() {
            return None;
        }
        for kind in values {
            let Lit::String(kind) = kind else { return None };
            args.extend(["--kind".into(), kind.clone()]);
        }
        clauses = rest;
    }
    let expression = clauses
        .iter()
        .map(term)
        .collect::<Option<Vec<_>>>()?
        .join(" && ");
    atlas_index::parse_where(&expression).ok()?;
    args.extend(["--where".into(), expression]);
    args.extend_from_slice(workspace);
    Some(shell_command(&args))
}

fn casting_rows(casting: &atlas_app_model::ClassCastingView, followup: &Followup<'_>) {
    let feature = &casting.feature;
    if followup.key != feature.record_key {
        line(
            2,
            &record_label(&feature.title, None, None, &feature.record_key),
        );
    }
    for table in &casting.tables {
        line(4, &format!("{} · Daily slots by rank", table.label));
        for text in daily_table(table) {
            line(6, &text);
        }
    }
    for note in &casting.notes {
        let title = record_label(&note.rule.title, None, None, &note.rule.record_key);
        line(4, &format!("{title} · {}", note.text));
    }
    if let Some(command) = rule_command(&casting.source, followup) {
        println!("    Read the class table with {command}");
    } else {
        line(4, &format!("Class table [{}]", casting.source.record_key));
    }
}

fn connection_rows(
    page: &ProgressionGraphPageView,
    direction: ProgressionPathDirection,
    limit: usize,
    followup: &Followup<'_>,
) {
    use atlas_app_model::ProgressionOutcomeLayout as Layout;
    let incoming = direction == ProgressionPathDirection::Incoming;
    if let Some(casting) = &page.casting
        && limit > 0
    {
        casting_rows(casting, followup);
    }
    let rows = Connections::collect(page, incoming, limit);
    let mut current = None;
    let mut section = |heading: Option<&ProgressionOutcomeSection>| {
        if let Some(title) = heading
            && current != Some(title.kind)
        {
            line(2, &title.label);
        }
        current = heading.map(|title| title.kind);
    };
    for grant in rows.grants {
        section(Some(&grant.heading));
        let members = page
            .links
            .iter()
            .filter(|link| {
                link.contribution.is_some()
                    && grant.destinations.iter().any(|id| id == link.route.id())
            })
            .collect::<Vec<_>>();
        if !members.is_empty() && grant.table.is_none() {
            contributed_rows(&members, false);
            continue;
        }
        if let Some(summary) = &grant.summary {
            line(4, summary);
        }
        if let Some(inheritance) = &grant.inheritance {
            let subject = inheritance
                .subject
                .as_ref()
                .map(|s| format!("{s} · "))
                .unwrap_or_default();
            let title = &inheritance.source.label;
            line(4, &format!("{subject}Through {title}"));
        }
        if let Some(table) = &grant.table {
            line(4, &table.columns.join(" · "));
            for row in &table.rows {
                line(
                    4,
                    &row.cells
                        .iter()
                        .map(|cell| cell.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" · "),
                );
            }
        }
        for id in &grant.destinations {
            if let Some(link) = page.links.iter().find(|l| l.route.id() == id) {
                line(4, &link.neighbor.label);
            }
        }
        for note in &grant.notes {
            line(4, note);
        }
        if let Some(key) = &grant.grant.inherited_from
            && let Some(args) = (Followup {
                key: &key.to_string(),
                ..*followup
            })
            .command(
                PageRead::Connections(ProgressionPathDirection::Outgoing),
                None,
            )
        {
            println!("      {}", shell_command(&args));
        }
    }
    if !rows.contributions.is_empty() {
        section(None);
        line(2, "Contributes to");
        for group in &rows.contributions {
            contributed_rows(group, true);
        }
    }
    let mut seen_notes = std::collections::BTreeSet::new();
    for note in &page.source_notes {
        if !seen_notes.insert((note.heading.kind, &note.text)) {
            continue;
        }
        section(Some(&note.heading));
        line(4, &note.text);
    }
    let context = match direction {
        ProgressionPathDirection::Incoming => RouteContext::Independent,
        ProgressionPathDirection::Outgoing => RouteContext::NormalEntry,
    };
    let shared = if incoming {
        Vec::new()
    } else {
        shared_instructions(
            rows.neighbors
                .iter()
                .flat_map(|row| row.routes.iter().copied()),
            line,
        )
    };
    for neighbor in rows.neighbors {
        let title = neighbor
            .relations
            .iter()
            .find_map(|r| r.outcome())
            .map(|o| {
                if incoming {
                    &o.presentation.reverse_heading
                } else {
                    &o.presentation.heading
                }
            });
        section(title);
        if !title.is_some_and(|t| t.label == neighbor.label) {
            match &neighbor.subject {
                ProgressionSubject::Record { record_key } => {
                    let level =
                        heading_level(record_key, neighbor.level, neighbor.routes.first().copied());
                    line(
                        2,
                        &record_label(neighbor.label, level, neighbor.identity, record_key),
                    );
                }
                _ => line(2, neighbor.label),
            }
        }
        let covered = !incoming && neighbor.offer_covers_tree();
        print_routes(neighbor.routes.into_iter(), context, followup, &shared);
        for relation in neighbor.relations {
            if let Some(c) = page
                .links
                .iter()
                .find(|l| l.route.id() == relation.id)
                .and_then(|l| l.contribution.as_ref())
            {
                let action = match c.role {
                    atlas_domain::query::ContributionRole::Offers => "Offered by",
                    atlas_domain::query::ContributionRole::ConditionalGrants => {
                        "Conditionally granted by"
                    }
                };
                line(
                    4,
                    &title_at_level(
                        &format!("{action} {} with {}", c.provider.label, c.input.label),
                        relation.level,
                    ),
                );
                line(4, &c.instruction);
                if let Some(role) = &c.member_label {
                    line(4, &format!("{role} · {}", c.input_label));
                } else {
                    line(4, &c.input_label);
                }
                if let Some(restriction) = &c.restriction {
                    line(4, restriction);
                }
                continue;
            }
            if let atlas_app_model::ProgressionPathAccessKind::CompanionAccess {
                companion_provider,
            } = &relation.kind
            {
                line(4, &relation.label);
                for context in &companion_provider.contexts {
                    line(4, &context.label);
                }
                if let Some(label) = &companion_provider.label {
                    line(4, label);
                }
                continue;
            }
            if let Some(view) = relation.outcome().map(|o| &o.presentation)
                && let Layout::Schedule { stage } = &view.layout
            {
                line(4, stage);
            } else if relation.outcome().is_none() {
                line(4, &title_at_level(&relation.label, relation.level));
            } else if let Some(level) = relation.level {
                line(4, &format!("Level {level}"));
            }
            for note in &relation.notes {
                if !relation
                    .outcome()
                    .is_some_and(|o| seen_notes.contains(&(o.presentation.heading.kind, note)))
                {
                    line(4, note);
                }
            }
            if let Some(search) = relation
                .outcome()
                .and_then(|o| o.spell_search.as_ref())
                .or(neighbor.spell_search)
            {
                line(4, &search.label);
                if let Some(workspace) = followup.workspace
                    && let Some(command) = spell_search_command(&search.predicate, workspace)
                {
                    println!("      {command}");
                }
            }
        }
        for connection in neighbor.records {
            if connection.routes.is_empty() && incoming {
                line(4, "Named prerequisite");
            }
            if !covered {
                requirements(&connection.requirements, None, 4);
            }
        }
        for dependent in neighbor.dependents {
            requirements(
                &dependent.requirements,
                dependent.condensable_match.as_deref(),
                4,
            );
        }
    }
}

// Routes always describe the target's printed level, including on reverse
// reads. Keep the provider's own level even if it happens to be the same.
fn heading_level(
    key: &str,
    level: Option<u8>,
    first: Option<&ProgressionAccessOccurrenceView>,
) -> Option<u8> {
    level.filter(|n| {
        first.is_none_or(|route| route.target != key || route.printed_level != Some(*n))
    })
}

struct DecisionNotes<'a> {
    route: &'a ProgressionAccessOccurrenceView,
    notes: Vec<&'a String>,
}

impl DecisionNotes<'_> {
    fn matches(&self, route: &ProgressionAccessOccurrenceView) -> bool {
        self.route.provider == route.provider && self.route.mechanism == route.mechanism
    }
}

// Compare only the choices actually printed on this page, including a
// truncated overview. Leave exceptions beside their own destinations.
fn shared_instructions<'a>(
    routes: impl Iterator<Item = &'a ProgressionAccessOccurrenceView>,
    mut emit: impl FnMut(usize, &str),
) -> Vec<DecisionNotes<'a>> {
    let mut groups: Vec<DecisionNotes<'a>> = Vec::new();
    for route in routes {
        if !matches!(
            route.mechanism,
            ProgressionAccessMechanismView::Selectable { .. }
        ) {
            continue;
        }
        if let Some(group) = groups.iter_mut().find(|group| group.matches(route)) {
            group.notes.retain(|note| route.notes.contains(note));
        } else {
            groups.push(DecisionNotes {
                route,
                notes: route.notes.iter().collect(),
            });
        }
    }
    for group in &groups {
        for note in &group.notes {
            emit(2, note);
        }
    }
    groups
}

fn route_summary(
    route: &ProgressionAccessOccurrenceView,
    grouped: bool,
    shared: &[DecisionNotes<'_>],
    mut emit: impl FnMut(usize, &str),
) {
    use ProgressionRouteLevelView::*;
    let heading = match route.route_level {
        Some(Offered { level }) => format!("Offered level {level} · {}", route.label),
        Some(Granted { level }) => {
            let source = route
                .award
                .as_ref()
                .and_then(|award| award.spell_class.as_deref())
                .unwrap_or("Grant");
            format!("{source} level {level} · {}", route.label)
        }
        Some(Required { level }) => format!("Required level {level} · {}", route.label),
        Some(Printed {}) => title_at_level(&route.label, route.printed_level),
        None => route.label.clone(),
    };
    emit(4, &heading);
    if !grouped && let Some(level) = route.distinct_printed_level() {
        emit(4, &format!("Printed level {level}"));
    }
    let decision = shared.iter().find(|decision| decision.matches(route));
    if decision.is_some()
        && let ProgressionAccessMechanismView::Selectable {
            selection: atlas_domain::AccessSelection::DailyFighterFeat { pick, .. },
        } = &route.mechanism
    {
        emit(4, &format!("Choice {pick}"));
    }
    for note in &route.notes {
        if !decision.is_some_and(|d| d.notes.contains(&note)) {
            emit(if grouped { 6 } else { 4 }, note);
        }
    }
}

fn print_routes<'a>(
    routes: impl ExactSizeIterator<Item = &'a ProgressionAccessOccurrenceView>,
    context: RouteContext,
    followup: &Followup<'_>,
    shared: &[DecisionNotes<'_>],
) {
    let mut routes = routes.peekable();
    let grouped = routes.len() > 1;
    let indent = if grouped { 6 } else { 4 };
    if grouped && let Some(level) = routes.peek().and_then(|r| r.printed_level) {
        line(4, &format!("Printed level {level}"));
    }
    for route in routes {
        route_summary(route, grouped, shared, line);
        if let Some(selector) = route.mechanism.selector() {
            print_selector(selector, indent);
        }
        print_qualification(route, indent, context, followup);
    }
}

fn line(indent: usize, value: &str) {
    let prefix = " ".repeat(indent.min(20));
    print!(
        "{}",
        super::terminal::wrap_facts(&format!("{prefix}{value}"), super::width())
    );
}

fn heading(label: &str) {
    println!();
    line(0, label);
}

fn title_at_level(title: &str, level: Option<u8>) -> String {
    level.map_or_else(
        || title.to_owned(),
        |level| format!("{title} · Level {level}"),
    )
}

fn record_label(
    title: &str,
    level: Option<u8>,
    identity: Option<&atlas_app_model::ProgressionRecordIdentityView>,
    key: &str,
) -> String {
    let mut label = title_at_level(title, level);
    if let Some(identity) = identity {
        label.push_str(&format!(" · {}", identity.kind));
    }
    format!("{label} [{key}]")
}

fn requirement(node: &ProgressionRequirementView, indent: usize) {
    let key = node.navigation.as_ref().map(|nav| nav.record_key.as_str());
    let label = format!(
        "{}{}",
        node.label,
        node.link_suffix.as_deref().unwrap_or_default()
    );
    if let Some(key) = key {
        line(
            indent,
            &record_label(&label, None, node.identity.as_ref(), key),
        );
    } else if node.has_unavailable_text() {
        line(indent, &format!("{label} [unresolved]"));
    } else {
        line(indent, &label);
    }
    if !node.label_is_summary {
        for child in node.children() {
            requirement(child, indent + 2);
        }
    }
}

fn witnessed_leaves(tree: &[ProgressionRequirementView]) -> &[ProgressionRequirementView] {
    match tree {
        [group] if matches!(group.body, ProgressionRequirementBody::AllOf { .. }) => {
            group.children()
        }
        nodes => nodes,
    }
}

fn requirements(
    tree: &[ProgressionRequirementView],
    condensable_match: Option<&str>,
    indent: usize,
) {
    if let Some(matched) = condensable_match {
        let other = witnessed_leaves(tree)
            .iter()
            .filter(|node| node.path != matched);
        if other.clone().next().is_some() {
            line(indent, "Also requires");
        }
        for node in other {
            requirement(node, indent + 2);
        }
    } else if !tree.is_empty() {
        line(indent, "Prerequisites");
        for node in tree {
            requirement(node, indent + 2);
        }
    }
}

fn required_by(page: &ProgressionPageView, followup: &Followup<'_>) {
    let label = "Required by";
    let read = PageRead::RequiredBy;
    heading(label);
    if page.entries.is_empty() {
        line(2, "No records.");
    }
    for row in &page.entries {
        line(
            2,
            &record_label(
                &row.title,
                row.level,
                row.identity.as_ref(),
                &row.navigation.record_key,
            ),
        );
        requirements(&row.requirements, row.condensable_match.as_deref(), 4);
    }
    followup.next_text(read, page.next_offset);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RouteContext {
    NormalEntry,
    Independent,
    DestinationOverview,
}

fn print_selector(selector: &ProgressionSelectorView, indent: usize) {
    line(
        indent,
        &format!("Selector level {}", selector.selector_level),
    );
    for note in selector.facts.iter().chain(&selector.authored_notes) {
        line(indent, note);
    }
}

fn print_qualification(
    route: &ProgressionAccessOccurrenceView,
    indent: usize,
    context: RouteContext,
    followup: &Followup<'_>,
) {
    let Some(qualification) = route.qualification.as_deref() else {
        return;
    };
    let show_waiver = context != RouteContext::NormalEntry;
    if context == RouteContext::NormalEntry {
        for fact in &qualification.entry_evidence {
            let context = match fact.kind {
                atlas_app_model::ProgressionEntryEvidenceKind::PriorCompanionGrant => {
                    "Earlier grant"
                }
                _ => "On normal entry",
            };
            line(
                indent,
                &format!("{context} · {} [{}]", fact.label, fact.support.record_key),
            );
        }
    }
    if show_waiver {
        if qualification.prerequisite_policy == ProgressionRoutePrerequisitePolicy::Waived {
            line(indent, "Normal prerequisites waived.");
        }
        for waived in &qualification.waived_requirements {
            line(
                indent,
                &format!(
                    "Waives {}{}",
                    waived.label,
                    waived.link_suffix.as_deref().unwrap_or_default()
                ),
            );
        }
    }
    let requirements = match context {
        RouteContext::NormalEntry => qualification.at_normal_entry().applicable(),
        RouteContext::Independent => qualification.route_requirements.applicable(),
        RouteContext::DestinationOverview => &[],
    };
    if !requirements.is_empty() {
        line(
            indent,
            if show_waiver {
                "Requires on this route"
            } else {
                "Also requires"
            },
        );
        for node in requirements {
            requirement(node, indent + 2);
        }
    }
    let mut rules = qualification
        .evidence
        .iter()
        .filter(|e| e.kind == atlas_app_model::ProgressionRouteEvidenceKind::RoutePrerequisiteRule)
        .peekable();
    if matches!(
        route.mechanism,
        ProgressionAccessMechanismView::DeclaredGrant {}
    ) && let Some(grant) = route.award.as_deref()
    {
        if let Some(description) = &grant.description {
            line(indent, description);
        } else if grant.condition.is_some() && rules.peek().is_none() {
            line(indent, &format!("Rule [{}]", route.provider));
        }
    }
    for evidence in rules {
        if let Some(navigation) = &evidence.navigation
            && navigation.passage.is_some()
        {
            if let Some(command) = rule_command(navigation, followup) {
                println!("{:indent$}Read rule with {command}", "");
            }
        } else if show_waiver {
            line(indent, &format!("Rule [{}]", evidence.location.record));
        }
    }
}

fn access_entry(
    row: &ProgressionAccessEntryView,
    context: RouteContext,
    followup: &Followup<'_>,
    shared: &[DecisionNotes<'_>],
) {
    line(
        2,
        &record_label(
            &row.title,
            heading_level(&row.navigation.record_key, row.level, row.routes.first()),
            row.identity.as_ref(),
            &row.navigation.record_key,
        ),
    );
    for context in &row.context {
        let label = context.role.as_ref().map_or_else(
            || context.title.clone(),
            |role| format!("{role} · {}", context.title),
        );
        line(4, &format!("{label} [{}]", context.navigation.record_key));
    }
    if let Some(selector) = row.selector.as_deref() {
        print_selector(selector, 4);
    }
    print_routes(row.routes.iter(), context, followup, shared);
}

fn access_page(
    page: &ProgressionAccessPageView,
    label: &str,
    read: PageRead<'_>,
    followup: &Followup<'_>,
    show_route_requirements: bool,
) {
    heading(label);
    if page.entries.is_empty() {
        line(2, "No records.");
    }
    let shared = if matches!(
        read,
        PageRead::Pool(ProgressionPoolId::Access {
            access_pool: PoolKind::Selectable
        })
    ) {
        shared_instructions(page.entries.iter().flat_map(|row| &row.routes), line)
    } else {
        Vec::new()
    };
    for row in &page.entries {
        access_entry(
            row,
            if !show_route_requirements {
                RouteContext::DestinationOverview
            } else if matches!(read, PageRead::Providers | PageRead::Ancestry) {
                RouteContext::Independent
            } else {
                RouteContext::NormalEntry
            },
            followup,
            &shared,
        );
    }
    followup.next_text(read, page.next_offset);
}

fn available_through(
    view: &ProgressionAvailableThroughView,
    followup: &Followup<'_>,
    standalone: bool,
) {
    let show_providers = !view.access_providers.entries.is_empty();
    let show_ancestry = !view.ancestry_routes.entries.is_empty();
    if show_providers {
        access_page(
            &view.access_providers,
            "Available through · Providers",
            PageRead::Providers,
            followup,
            standalone,
        );
    }
    if show_ancestry {
        access_page(
            &view.ancestry_routes,
            "Available through · Ancestry",
            PageRead::Ancestry,
            followup,
            standalone,
        );
    }
    if standalone && !show_providers && !show_ancestry {
        heading("Available through");
        line(2, "No records.");
    }
}

fn pool_page(view: &ProgressionPoolPageView, label: &str, followup: &Followup<'_>) {
    let read = PageRead::Pool(&view.pool);
    access_page(&view.page, label, read, followup, true)
}

// The human overview prints the pool and a graph sample together. Keep each
// witnessed spell once, without collapsing other awards of the same target.
// JSON and explicit connection reads preserve the independent projections.
fn omit_previewed_spells(result: &mut ProgressionResult) {
    let ProgressionResult::Overview(view) = result else {
        return;
    };
    let (Some(preview), Some(page)) = (&view.pool_preview, &mut view.outgoing) else {
        return;
    };
    let shown = preview
        .page
        .entries
        .iter()
        .flat_map(|entry| &entry.routes)
        .filter(|route| {
            route
                .award
                .as_ref()
                .is_some_and(|a| a.receipt.spell.is_some())
        })
        .map(|route| &route.id)
        .collect::<std::collections::BTreeSet<_>>();
    if shown.is_empty() {
        return;
    }
    page.record_routes.retain_mut(|entry| {
        if entry.routes.is_empty() {
            return true;
        }
        entry.routes.retain(|route| !shown.contains(&route.id));
        !entry.routes.is_empty() || !entry.witnesses.is_empty()
    });
}

fn print_view(view: &ProgressionView, followup: &Followup<'_>) {
    if let Some(rank) = view.record.identity.as_ref().and_then(|i| i.spell_rank) {
        line(0, &format!("{} · Rank {rank}", view.record.title));
    } else {
        line(0, &title_at_level(&view.record.title, view.record.level));
    }
    if let Some(identity) = &view.record.identity {
        line(0, &format!("{} · {}", identity.kind, identity.source));
    }
    println!("{}", view.record.navigation.record_key);
    match &view.result {
        ProgressionResult::Overview(overview) => {
            if !overview.prerequisites.is_empty() {
                heading("Prerequisites");
                for node in &overview.prerequisites {
                    requirement(node, 2);
                }
            }
            if !overview.required_by.entries.is_empty() {
                required_by(&overview.required_by, followup);
            }
            available_through(&overview.available_through, followup, false);
            let pools = overview
                .ancestry_feat_pools
                .iter()
                .map(|p| {
                    (
                        p.label.as_str(),
                        ProgressionPoolId::Ancestry {
                            trait_key: p.trait_key.clone(),
                        },
                    )
                })
                .chain(overview.access_pools.iter().map(|p| {
                    (
                        p.label.as_str(),
                        ProgressionPoolId::Access {
                            access_pool: p.kind,
                        },
                    )
                }));
            for (label, pool) in pools {
                if let Some(preview) = overview.pool_preview.as_ref().filter(|p| p.pool == pool) {
                    pool_page(preview, label, followup);
                } else {
                    heading(label);
                    if let Some(args) = followup.command(PageRead::Pool(&pool), None) {
                        println!("  Open pool: {}", shell_command(&args));
                    }
                }
            }
            for (direction, page) in [
                (ProgressionPathDirection::Incoming, &overview.incoming),
                (ProgressionPathDirection::Outgoing, &overview.outgoing),
            ] {
                if let Some(page) = page.as_ref().filter(|page| has_connections(page)) {
                    heading(connection_heading(direction));
                    connection_rows(page, direction, 3, followup);
                    if let Some(args) = followup.command(PageRead::Connections(direction), None) {
                        println!("  Open connection routes {}", shell_command(&args));
                    }
                }
            }
            if overview.prerequisites.is_empty()
                && overview.required_by.entries.is_empty()
                && overview
                    .available_through
                    .access_providers
                    .entries
                    .is_empty()
                && overview
                    .available_through
                    .ancestry_routes
                    .entries
                    .is_empty()
                && overview.ancestry_feat_pools.is_empty()
                && overview.access_pools.is_empty()
                && overview
                    .incoming
                    .as_ref()
                    .is_none_or(|page| !has_connections(page))
                && overview
                    .outgoing
                    .as_ref()
                    .is_none_or(|page| !has_connections(page))
            {
                println!("No progression recorded.");
            }
        }
        ProgressionResult::SearchMatches(_) | ProgressionResult::DirectOptions { .. } => {}
        ProgressionResult::Prerequisites { prerequisites }
        | ProgressionResult::GraphRoot { prerequisites, .. } => {
            heading("Prerequisites");
            if prerequisites.is_empty() {
                line(2, "No prerequisites recorded.");
            }
            for node in prerequisites {
                requirement(node, 2);
            }
        }
        ProgressionResult::RequiredBy { page } => {
            required_by(page, followup);
        }
        ProgressionResult::AvailableThrough(available) => {
            available_through(available, followup, true)
        }
        ProgressionResult::AccessProviders { page } => {
            access_page(
                page,
                "Available through · Providers",
                PageRead::Providers,
                followup,
                true,
            );
        }
        ProgressionResult::AncestryRoutes { page } => {
            access_page(
                page,
                "Available through · Ancestry",
                PageRead::Ancestry,
                followup,
                true,
            );
        }
        ProgressionResult::Graph {
            direction, page, ..
        } => {
            heading(connection_heading(*direction));
            connection_rows(page, *direction, usize::MAX, followup);
            if !has_connections(page) {
                line(2, "No access, grant or named record connections.");
            }
            followup.next_text(PageRead::Connections(*direction), page.next_offset);
            if let Some(args) = followup.command(requirements_read(*direction), None) {
                println!("  Open requirement details {}", shell_command(&args));
            }
        }
        ProgressionResult::Pool(pool) => {
            pool_page(pool, &format!("Pool · {}", pool_arg(&pool.pool)), followup);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spell_browse_preserves_filter_scope_and_workspace() {
        let filter = json!({
            "kind": "all_of", "children": [
                {"kind":"in","field":"kind","values":["cantrip"]},
                {"kind":"compare","field":"spell.focus","op":"eq","value":false},
                {"kind":"set_match","field":"spell.traditions","op":"includes_any","values":["arcane"]},
                {"kind":"compare","field":"rarity","op":"eq","value":"common"}
            ],
        });
        let command = |filter| {
            spell_search_command(
                &serde_json::from_value(filter).unwrap(),
                &["--index=/tmp/my index".into()],
            )
        };
        assert_eq!(
            command(filter.clone()).unwrap(),
            r#"atlas search --kind cantrip --where 'spell.focus == false && "arcane" in spell.traditions && rarity == "common"' '--index=/tmp/my index'"#
        );
        let mut ranked = filter.clone();
        ranked["children"][0]["values"] = json!(["spell"]);
        ranked["children"][3] = json!({"kind":"compare","field":"spell.rank","op":"lte","value":2});
        let mut grouped = json!({"kind":"all_of","children":[{"kind":"any_of","children":[
            ranked,
            {"kind":"in","field":"record.key","values":["spells-srd:PrlR2sLWeiuTcPF2"]}
        ]}]});
        let union = command(grouped.clone()).unwrap();
        assert!(!union.contains("--kind"));
        assert!(union.contains(r#"kind in ["spell"]"#));
        assert!(
            union.contains(r#"spell.rank <= 2) || record.key in ["spells-srd:PrlR2sLWeiuTcPF2"]"#)
        );
        grouped["children"][0]["children"][1]["field"] = json!("unknown");
        assert!(command(grouped).is_none());

        let mut unknown = filter;
        unknown["children"][3]["field"] = json!("unknown");
        assert!(command(unknown).is_none());
    }

    #[test]
    fn daily_slots_retain_track_marks_and_aligned_rank_columns() {
        let table: atlas_app_model::ProgressionGrantTableView = serde_json::from_value(json!({
            "label":"Prepared spells",
            "columns":["Level","Cantrips","Rank 9","Rank 10"],
            "rows":[
                {"cells":[{"text":"1"},{"text":"5"},{"text":"—"},{"text":"—"}]},
                {"cells":[{"text":"20"},{"text":"5"},{"text":"3"},{"text":"1*†"}]}
            ]
        }))
        .unwrap();
        let lines = daily_table(&table);
        assert_eq!(
            lines[0].split_whitespace().collect::<Vec<_>>(),
            ["Level", "Cantrips", "9", "10"]
        );
        assert_eq!(
            lines[1].split_whitespace().collect::<Vec<_>>(),
            ["1", "5", "—", "—"]
        );
        assert_eq!(
            lines[2].split_whitespace().collect::<Vec<_>>(),
            ["20", "5", "3", "1*†"]
        );
        assert!(
            lines
                .iter()
                .all(|line| line.chars().count() == lines[0].chars().count())
        );
    }

    #[test]
    fn a_single_offer_can_supply_the_exact_witness_remainder() {
        let skill = json!({"label":"Trained in Survival","path":"/0","body":{
            "kind":"proficiency","subject":{"kind":"skill","name":"Survival"},
            "minimum":"trained","rank_label":"Trained"
        }});
        let page: ProgressionGraphPageView = serde_json::from_value(json!({
            "links":[], "dependents":[], "record_routes":[{
                "navigation":{"record_key":"steel","embedded_path":[]}, "title":"Steel Skin",
                "requirements":[{"label":"All of","path":"/","body":{"kind":"all_of","children":[
                    skill, {"path":"/1","label":"Sentinel","body":{
                        "kind":"record","record_key":"sentinel","qualification":"plain"
                    }}
                ]}}],
                "witnesses":[{"alternative":false,"path":"/1"}],"condensable_match":"/1",
                "routes":[{"id":"route","target":"steel","provider":"sentinel","kind":"offer",
                    "label":"Skill feat","mechanism":{"kind":"archetype_feat","skill_feat":true},
                    "qualification":{"prerequisite_policy":"applies","route_requirements":{
                        "kind":"required","requirements":[skill]
                    }}
                }]
            }]
        }))
        .unwrap();
        let covered = |page: &ProgressionGraphPageView| {
            Connections::collect(page, false, 3).neighbors[0].offer_covers_tree()
        };
        assert!(covered(&page));
        let mut grouped = serde_json::to_value(&page).unwrap();
        let entry = &mut grouped["record_routes"][0];
        let second = json!({"label":"Shield Block","path":"/2","body":{"kind":"record","record_key":"shield","qualification":"plain"}});
        entry["requirements"][0]["body"]["children"]
            .as_array_mut()
            .unwrap()
            .push(second.clone());
        entry["routes"][0]["qualification"]["route_requirements"]["requirements"] = json!([{
            "label":"All of","path":"/","body":{"kind":"all_of","children":[skill,second]}
        }]);
        let check_group =
            |value: &serde_json::Value| covered(&serde_json::from_value(value.clone()).unwrap());
        assert!(check_group(&grouped));
        let mut moved = grouped.clone();
        moved["record_routes"][0]["routes"][0]["qualification"]["route_requirements"]["requirements"]
            [0]["path"] = "/other".into();
        assert!(!check_group(&moved));
        grouped["record_routes"][0]["routes"][0]["qualification"]["route_requirements"]["requirements"]
            [0]["body"]["kind"] = "any_of".into();
        assert!(!check_group(&grouped));
        let mut changed = page.clone();
        changed.record_routes[0].condensable_match = None;
        assert!(!covered(&changed));
        let mut changed = page.clone();
        let routes = &mut changed.record_routes[0].routes;
        let mut other = routes[0].clone();
        other.id = "different".into();
        routes.push(other);
        assert!(!covered(&changed));
        let mut changed = page.clone();
        changed.record_routes[0].routes[0]
            .qualification
            .as_mut()
            .unwrap()
            .prerequisite_policy = ProgressionRoutePrerequisitePolicy::Adjusted;
        assert!(!covered(&changed));
        let mut changed = page.clone();
        changed.record_routes[0].routes[0].provider = "another".into();
        assert!(!covered(&changed));
        let mut changed = page.clone();
        let root = &mut changed.record_routes[0].requirements[0];
        let ProgressionRequirementBody::AllOf { children } = &mut root.body else {
            unreachable!()
        };
        children[0].subject_key = Some("different".into());
        assert!(!covered(&changed), "identical labels on different subjects");
        let mut changed = page.clone();
        let root = &mut changed.record_routes[0].requirements[0];
        let ProgressionRequirementBody::AllOf { children } = &mut root.body else {
            unreachable!()
        };
        children[0].path = "/2".into();
        assert!(!covered(&changed), "identical labels at different paths");
    }

    #[test]
    fn connections_budget_atomic_grants_then_neighbors_by_identity() {
        let links = [
            ("a", "first"),
            ("b", "second"),
            ("c", "third"),
            ("a", "fourth"),
            ("a", "first"),
        ]
        .map(|(key, id)| {
            json!({
                "neighbor":{"subject":{"kind":"record","record_key":key},"label":"Same name"},
                "route":{"provider":"class","target":key,"id":id,"label":"Scheduled grant",
                    "kind":"grant","mechanism":{"kind":"scheduled_grant"},"notes":[]}
            })
        });
        let grant = |id: &str| {
            json!({
                "id":id,"grant":{"key":id,"steps":[{
                    "timing":{"trigger":"acquisition","earliest_level":null},
                    "effects":[{"kind":"proficiency","value":{
                        "field":id,"selection":"fixed","subject":{"kind":"perception"},
                        "rank":"expert","change":"grant_minimum","lifetime":{"kind":"permanent"}
                    }}]
                }]},
                "heading":{"kind":"proficiencies","label":"Proficiencies"},
                "notes":[],"destinations":[],"browse_skills":false,"summary":"One choice"
            })
        };
        let page: ProgressionGraphPageView = serde_json::from_value(json!({
            "grants":[grant("one"),grant("two")],
            "links": links,
            "dependents":[{"navigation":{"record_key":"a","embedded_path":[]},
                "title":"Same name","requirements":[],"witnesses":[]}],
            "next_offset": 12
        }))
        .unwrap();
        let preview = |limit| Connections::collect(&page, false, limit);
        assert!(preview(0).grants.is_empty());
        assert_eq!(preview(1).grants.len(), 1);
        assert!(preview(1).neighbors.is_empty());
        let rows = preview(3);
        assert_eq!(rows.grants.len(), 2);
        assert_eq!(rows.neighbors.len(), 1);
        assert_eq!(rows.neighbors[0].dependents.len(), 1);
        assert_eq!(
            rows.neighbors[0]
                .routes
                .iter()
                .map(|r| r.id.as_str())
                .collect::<Vec<_>>(),
            ["first", "fourth"]
        );
        assert_eq!(preview(usize::MAX).neighbors.len(), 3);
    }

    #[test]
    fn outgoing_instructions_keep_exceptions_on_their_own_choice() {
        let choice = |target: &str, notes: Vec<&str>| {
            serde_json::from_value::<ProgressionAccessOccurrenceView>(json!({
            "provider":"ambition","target":target,"id":target,"label":"Potential choice","kind":"offer",
            "mechanism":{"kind":"selectable","selection":{"kind":"own_class_feat","level":1}},
            "notes":notes
        })).unwrap()
        };
        let choices = [
            choice("one", vec!["Choose a class feat"]),
            choice("two", vec!["Choose a class feat", "Extra condition"]),
        ];
        let mut lines = Vec::new();
        let mut emit = |_: usize, text: &str| lines.push(text.to_owned());
        let shared = shared_instructions(choices.iter(), &mut emit);
        for route in &choices {
            route_summary(route, false, &shared, &mut emit);
        }
        assert_eq!(
            lines,
            [
                "Choose a class feat",
                "Potential choice",
                "Potential choice",
                "Extra condition"
            ]
        );
    }

    #[test]
    fn route_text_distinguishes_grant_offer_and_target_levels_and_keeps_choices() {
        let lines = |route: &ProgressionAccessOccurrenceView, grouped| {
            let mut lines = Vec::new();
            route_summary(route, grouped, &[], |_, text| lines.push(text.to_owned()));
            lines
        };
        let mut grant = serde_json::from_value::<ProgressionAccessOccurrenceView>(json!({
            "provider":"class", "target":"feature", "id":"slot", "label":"Scheduled grant",
            "kind":"grant", "mechanism":{"kind":"scheduled_grant"},
            "route_level":{"kind":"granted", "level":11}, "printed_level":3,
            "notes":["Selected for you — forest"]
        }))
        .unwrap();
        assert_eq!(
            lines(&grant, false),
            [
                "Grant level 11 · Scheduled grant",
                "Printed level 3",
                "Selected for you — forest",
            ]
        );
        grant.printed_level = Some(11);
        assert_eq!(
            lines(&grant, false),
            [
                "Grant level 11 · Scheduled grant",
                "Selected for you — forest"
            ]
        );
        grant.route_level = None;
        assert_eq!(
            lines(&grant, false),
            [
                "Scheduled grant",
                "Printed level 11",
                "Selected for you — forest"
            ]
        );
        for level in [4, 8] {
            let offer = serde_json::from_value(json!({
                "provider":"dedication", "target":"feat", "id":"offer", "label":"Archetype feat",
                "kind":"offer", "mechanism":{"kind":"archetype_feat","skill_feat":false},
                "route_level":{"kind":"offered", "level":level}, "printed_level":6
            }))
            .unwrap();
            assert_eq!(heading_level("feat", Some(6), Some(&offer)), None);
            assert_eq!(heading_level("dedication", Some(6), Some(&offer)), Some(6));
            assert_eq!(heading_level("feat", Some(6), None), Some(6));
            let heading = format!("Offered level {level} · Archetype feat");
            assert_eq!(lines(&offer, false), [heading.as_str(), "Printed level 6"]);
            assert_eq!(lines(&offer, true), [heading]);
        }
    }
    #[test]
    fn continuation_preserves_detail_only_for_access_reads() {
        let pool = ProgressionPoolId::Ancestry {
            trait_key: "elf".into(),
        };
        for full in [false, true] {
            let follow = Followup {
                key: "heritages:N36ZR4lh9eCazDaN",
                generation: "current",
                workspace: Some(&[]),
                json: true,
                include_entry_requirements: full,
            };
            for (read, selector, access) in [
                (PageRead::Pool(&pool), "--pool=ancestry:elf", true),
                (PageRead::Providers, "--access-section=providers", true),
                (PageRead::Ancestry, "--access-section=ancestry", true),
                (PageRead::RequiredBy, "--direction=required-by", false),
                (
                    PageRead::Connections(ProgressionPathDirection::Incoming),
                    "--direction=incoming-connections",
                    false,
                ),
            ] {
                let mut page = json!({});
                follow.next_json(&mut page, read, Some(12));
                let args = page["next_args"].as_array().unwrap();
                assert!(args.contains(&json!(selector)), "{args:?}");
                assert!(args.contains(&json!("--offset=12")));
                assert_eq!(
                    args.contains(&json!("--include-entry-requirements")),
                    full && access,
                    "{selector}"
                );
            }
        }
    }
}
