use std::process::ExitCode;

use clap::{Parser, Subcommand};

use crate::commands;
use crate::commands::agent_skills::args::AgentArgs;
use crate::commands::completions::args::CompletionsArgs;
use crate::commands::filter_discovery::args::{FiltersArgs, FiltersCommand};
use crate::commands::graph::args::{GraphArgs, GraphCommand};
use crate::commands::index::args::{IndexArgs, IndexCommand};
use crate::commands::lists::args::{ListsArgs, ListsCommand};
use crate::commands::record::args::{RecordArgs, RecordCommand};
use crate::commands::roll::RollArgs;
use crate::commands::search::args::SearchOptions;
use crate::commands::setup::args::SetupArgs;
use crate::commands::similar::args::SimilarOptions;
#[cfg(feature = "web")]
use crate::commands::web::args::WebArgs;
use atlas_cli_support::CliProgressMode;
use atlas_cli_support::{ProgressOptions, init_tracing, write_json_error};

pub(crate) mod args;

#[derive(Debug, Parser)]
#[command(name = "atlas")]
#[command(version)]
#[command(
    about = "Search Pathfinder 2e references and manage characters, parties, lists and encounters"
)]
#[command(
    after_help = "Examples:\n  atlas setup\n  atlas setup --no-embeddings\n  atlas record get actionspf2e:1kGNdIIhuglAjIp9\n  atlas record resolve \"Treat Wounds\" --pack-name actionspf2e"
)]
pub(crate) struct Cli {
    #[arg(
        long,
        global = true,
        value_enum,
        default_value_t = CliProgressMode::Auto,
        help_heading = "Output",
        help = "Progress display: auto on terminals except with --json, always, or never"
    )]
    pub(crate) progress: CliProgressMode,
    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    #[command(
        hide = true,
        about = "Show the installed Atlas version and build variant"
    )]
    BuildInfo(commands::build_info::BuildInfoArgs),
    #[command(about = "Roll dice with a complete result breakdown; no setup required")]
    Roll(RollArgs),
    #[command(about = "Install, repair, or check local Atlas runtime data")]
    Setup(SetupArgs),
    #[command(about = "Export and restore saved workspace data")]
    Workspace(commands::workspace::WorkspaceArgs),
    #[command(about = "Update and validate workspace reference data")]
    Index(IndexArgs),
    #[command(about = "Read Atlas records and definitions")]
    Record(RecordArgs),
    #[command(about = "Retrieve local record reference graph context")]
    Graph(GraphArgs),
    #[command(about = "Find records similar to a seed record")]
    Similar(Box<SimilarOptions>),
    #[command(about = "Search by text or browse records with filters")]
    Search(Box<SearchOptions>),
    #[cfg(feature = "web")]
    #[command(about = "Start the local Atlas web service")]
    Web(WebArgs),
    #[cfg(target_os = "macos")]
    #[command(about = "Open the Atlas macOS app or a reference link")]
    Open(commands::desktop::OpenArgs),
    #[cfg(any(target_os = "macos", all(windows, feature = "web")))]
    #[command(hide = true)]
    DesktopProbe(commands::desktop::ProbeArgs),
    #[command(about = "Discover filter fields and values")]
    Filters(FiltersArgs),
    #[command(about = "Create and edit durable local saved lists", alias = "list")]
    Lists(ListsArgs),
    #[command(about = "Manage saved encounters")]
    Encounters(commands::encounters::EncountersArgs),
    #[command(about = "Read character builds, equipment and rule links; manage saved PCs")]
    Characters(commands::characters::args::CharactersArgs),
    #[command(about = "Manage party rosters and inspect members’ builds and equipment.")]
    Parties(commands::parties::PartiesArgs),
    #[command(about = "Install and inspect Atlas agent integrations")]
    Agent(AgentArgs),
    #[command(about = "Generate shell completion scripts")]
    Completions(CompletionsArgs),
}

pub(crate) fn main() -> ExitCode {
    clap_complete::CompleteEnv::with_factory(commands::completions::completion_command)
        .var("ATLAS_COMPLETE")
        .complete();
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => {
            if error.use_stderr() && std::env::args_os().any(|arg| arg == "--json") {
                let _ = write_json_error("invalid_input", error.to_string());
                return ExitCode::from(2);
            }
            let _ = error.print();
            return ExitCode::from(error.exit_code() as u8);
        }
    };
    if matches!(&cli.command, Command::Setup(args) if args.desktop_progress) {
        atlas_cli_support::init_desktop_progress(1);
    } else {
        init_tracing(ProgressOptions {
            mode: cli.progress.into(),
            json: cli.command.uses_json(),
            setup_timing: cli.command.uses_setup_timing(),
        });
    }
    if matches!(&cli.command, Command::Setup(args) if args.desktop_cancel_on_eof) {
        std::thread::spawn(|| {
            let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
            std::process::exit(130);
        });
    }
    #[cfg(feature = "web")]
    let desktop_launcher = matches!(&cli.command, Command::Web(args)
        if args.desktop_launcher && args.managed_worker.is_none());
    let json = cli.command.uses_json();
    match run(cli) {
        Ok(code) => code,
        Err(error) => {
            tracing::info!(target:"atlas_progress",complete=true,"Command failed");
            #[cfg(feature = "web")]
            if desktop_launcher {
                println!(
                    "{}",
                    serde_json::json!({
                        "status": "error", "error": {"code": "command_failed", "message": error}
                    })
                );
                return ExitCode::from(2);
            }
            if json {
                let _ = write_json_error("command_failed", error);
            } else {
                eprintln!("{error}");
            }
            ExitCode::from(2)
        }
    }
}

impl Command {
    fn uses_json(&self) -> bool {
        match self {
            Self::BuildInfo(args) => args.json,
            Self::Roll(args) => args.json,
            Self::Setup(args) => args.paths.json,
            Self::Workspace(_) => false,
            Self::Index(args) => match &args.command {
                IndexCommand::Build(options) => options.json,
                IndexCommand::Rebuild(options) => options.json,
                IndexCommand::Check(options) => options.json,
                IndexCommand::Validate(options) => options.json,
            },
            Self::Record(args) => match &args.command {
                RecordCommand::Get(options) => options.json,
                RecordCommand::RollTable(options) => options.json,
                RecordCommand::Resolve(options) => options.json,
                RecordCommand::Source(options) => options.json,
                RecordCommand::Definition(options) => options.json,
                RecordCommand::Variants(options) => options.json,
                RecordCommand::Progression(options) => options.json,
            },
            Self::Graph(args) => match &args.command {
                GraphCommand::Links(options) => options.json,
                GraphCommand::Occurrences(options) => options.json,
            },
            Self::Similar(options) => options.json,
            Self::Search(options) => options.json,
            #[cfg(feature = "web")]
            Self::Web(args) => args.desktop_launcher && args.managed_worker.is_none(),
            #[cfg(target_os = "macos")]
            Self::Open(_) => false,
            #[cfg(any(target_os = "macos", all(windows, feature = "web")))]
            Self::DesktopProbe(_) => true,
            Self::Filters(filters) => match &filters.command {
                FiltersCommand::Fields(options) => options.json,
                FiltersCommand::Values(options) => options.json,
            },
            Self::Encounters(options) => options.json,
            Self::Characters(options) => options.workspace.json,
            Self::Parties(options) => options.workspace.json,
            Self::Lists(lists) => match &lists.command {
                ListsCommand::Create(options) => options.json,
                ListsCommand::Ls(options) => options.json,
                ListsCommand::Show(options) => options.json,
                ListsCommand::Add(options) => options.json,
                ListsCommand::Export(_) => false,
                ListsCommand::Import(options) => options.json,
                ListsCommand::Edit(options) => options.json,
                ListsCommand::Remove(options) => options.json,
                ListsCommand::Delete(options) => options.json,
                ListsCommand::Note(options) => options.json,
            },
            Self::Agent(args) => args.uses_json(),
            Self::Completions(_) => false,
        }
    }

    fn uses_setup_timing(&self) -> bool {
        matches!(self, Self::Setup(_))
    }
}

fn run(cli: Cli) -> Result<ExitCode, String> {
    match cli.command {
        #[cfg(target_os = "macos")]
        Command::Open(args) => commands::desktop::open(args),
        #[cfg(any(target_os = "macos", all(windows, feature = "web")))]
        Command::DesktopProbe(args) => commands::desktop::probe(args),
        Command::BuildInfo(args) => commands::build_info::run(args),
        Command::Roll(args) => commands::roll::run_roll(args),
        Command::Setup(args) => commands::setup::run_setup(args),
        Command::Workspace(args) => commands::workspace::run(args),
        Command::Index(index) => match index.command {
            IndexCommand::Build(options) => commands::index::run_index_build(options),
            IndexCommand::Rebuild(options) => commands::index::run_index_rebuild(options),
            IndexCommand::Check(options) => commands::index::run_index_check(options),
            IndexCommand::Validate(options) => commands::index::run_index_validate(options),
        },
        Command::Record(record) => match record.command {
            RecordCommand::Get(options) => commands::record::run_record_get(*options),
            RecordCommand::RollTable(options) => commands::record::table::run(*options),
            RecordCommand::Resolve(options) => commands::record::run_record_resolve(*options),
            RecordCommand::Source(options) => commands::record::source::run_record_source(options),
            RecordCommand::Definition(options) => commands::record::definition::run(options),
            RecordCommand::Variants(options) => commands::record::variants::run(options),
            RecordCommand::Progression(options) => commands::record::progression::run(options),
        },
        Command::Graph(graph) => match graph.command {
            GraphCommand::Links(options) => commands::graph::run_graph_links(options),
            GraphCommand::Occurrences(options) => commands::graph::occurrences::run(*options),
        },
        Command::Similar(options) => commands::similar::run_similar(*options),
        Command::Search(options) => commands::search::run_search(*options),
        #[cfg(feature = "web")]
        Command::Web(args) => commands::web::run_web(args),
        Command::Filters(filters) => match filters.command {
            FiltersCommand::Fields(options) => {
                commands::filter_discovery::run_filters_fields(*options)
            }
            FiltersCommand::Values(options) => {
                commands::filter_discovery::run_filters_values(*options)
            }
        },
        Command::Encounters(options) => commands::encounters::run(options),
        Command::Characters(options) => commands::characters::run(options),
        Command::Parties(options) => commands::parties::run(options),
        Command::Lists(lists) => match lists.command {
            ListsCommand::Create(options) => commands::lists::run_lists_create(options),
            ListsCommand::Ls(options) => commands::lists::run_lists_ls(options),
            ListsCommand::Show(options) => commands::lists::run_lists_show(options),
            ListsCommand::Add(options) => commands::lists::run_lists_add(options),
            ListsCommand::Export(options) => commands::lists::run_lists_export(options),
            ListsCommand::Import(options) => commands::lists::run_lists_import(options),
            ListsCommand::Edit(options) => commands::lists::run_lists_edit(options),
            ListsCommand::Remove(options) => commands::lists::run_lists_remove(options),
            ListsCommand::Delete(options) => commands::lists::run_lists_delete(options),
            ListsCommand::Note(options) => commands::lists::run_lists_note(options),
        },
        Command::Agent(agent) => commands::agent_skills::run_agent(agent),
        Command::Completions(args) => commands::completions::run_completions(args),
    }
}

/// Compose shared argument vocabulary with this binary's runtime dependency.
pub(crate) fn runtime_path_mode(
    mode: atlas_cli_support::CliPathMode,
) -> atlas_runtime::AtlasPathMode {
    match mode {
        atlas_cli_support::CliPathMode::Repo => atlas_runtime::AtlasPathMode::Repo,
        atlas_cli_support::CliPathMode::Global => atlas_runtime::AtlasPathMode::Global,
    }
}
