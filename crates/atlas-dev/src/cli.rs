use std::process::ExitCode;

use atlas_cli_support::{CliProgressMode, ProgressOptions, init_tracing, write_json_error};
use clap::{Parser, Subcommand};

use crate::commands;
use crate::commands::families::{FamiliesArgs, FamiliesCommand};
use crate::commands::index::args::{IndexArgs, IndexCommand};
use crate::commands::source::args::{SourceArgs, SourceCommand};
use crate::commands::tags::args::{TagsArgs, TagsCommand};

#[derive(Debug, Parser)]
#[command(
    name = "atlas-dev",
    version,
    about = "Atlas developer source and artifact diagnostics"
)]
#[command(
    after_help = "Examples:\n  atlas-dev source analyze --source vendor/pf2e --json\n  atlas-dev source audit-paths --record-type npc\n  atlas-dev index inspect --json"
)]
struct Cli {
    #[arg(long, global = true, value_enum, default_value_t = CliProgressMode::Auto,
        help_heading = "Output", help = "Progress display: auto on terminals except with --json, always, or never")]
    progress: CliProgressMode,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Publish and reuse development baselines without rebuilding source data.
    Baseline(commands::baseline::args::BaselineArgs),
    /// Export and verify precomputed corpus embeddings for release.
    EmbeddingSeed(commands::embedding_seed::SeedArgs),
    #[command(about = "Analyze and audit Foundry source data")]
    Source(SourceArgs),
    #[command(about = "Inspect built Atlas artifacts")]
    Index(IndexArgs),
    /// Audit equipment families and propose grade progressions.
    Families(FamiliesArgs),
    /// Validate authored tag data.
    Tags(TagsArgs),
    /// Evaluate stored-vector Similar methods with frozen inputs.
    Similarity(commands::similarity::args::SimilarityArgs),
}

pub(crate) fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => {
            if std::env::args().any(|arg| arg == "--json") {
                let _ = write_json_error("invalid_input", error.to_string());
                return ExitCode::from(2);
            }
            let _ = error.print();
            return ExitCode::from(error.exit_code() as u8);
        }
    };
    let json = match &cli.command {
        Command::Baseline(args) => args.json,
        Command::EmbeddingSeed(_) => true,
        Command::Tags(args) => match &args.command {
            TagsCommand::Validate(options) => options.json,
        },
        Command::Similarity(args) => args.json(),
        Command::Families(args) => match &args.command {
            FamiliesCommand::Audit(options) => options.json,
            FamiliesCommand::AuditCreatures(options) => options.json,
        },
        Command::Source(args) => match &args.command {
            SourceCommand::Load(options) => options.json,
            SourceCommand::Analyze(options) => options.json,
            SourceCommand::AuditPaths(options) => options.json,
            SourceCommand::PrerequisiteMappings => true,
        },
        Command::Index(args) => match &args.command {
            IndexCommand::Inspect(options) => options.json,
            IndexCommand::Record(options) => options.json,
        },
    };
    init_tracing(ProgressOptions {
        mode: cli.progress.into(),
        json,
        setup_timing: matches!(&cli.command, Command::Baseline(args)
            if matches!(args.command, commands::baseline::args::BaselineCommand::Publish(_))),
    });
    let result = match cli.command {
        Command::Baseline(args) => commands::baseline::run(args),
        Command::EmbeddingSeed(args) => commands::embedding_seed::run(args),
        Command::Tags(args) => match args.command {
            TagsCommand::Validate(options) => commands::tags::run_tags_validate(options),
        },
        Command::Similarity(args) => commands::similarity::run(args),
        Command::Families(args) => match args.command {
            FamiliesCommand::Audit(options) => commands::families::run(options),
            FamiliesCommand::AuditCreatures(options) => commands::families::creatures::run(options),
        },
        Command::Source(args) => match args.command {
            SourceCommand::Load(options) => commands::source::run_source_load(options),
            SourceCommand::Analyze(options) => commands::source::run_source_analyze(options),
            SourceCommand::AuditPaths(options) => commands::source::run_source_audit_paths(options),
            SourceCommand::PrerequisiteMappings => commands::source::run_prerequisite_mappings(),
        },
        Command::Index(args) => match args.command {
            IndexCommand::Inspect(options) => commands::index::run_index_inspect(options),
            IndexCommand::Record(options) => commands::index::run_index_record(options),
        },
    };
    match result {
        Ok(code) => code,
        Err(error) => {
            tracing::info!(target:"atlas_progress",complete=true,"Command failed");
            if json {
                let _ = write_json_error("command_failed", error);
            } else {
                eprintln!("{error}");
            }
            ExitCode::from(2)
        }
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
