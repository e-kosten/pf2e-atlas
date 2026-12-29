use std::path::PathBuf;

use clap::Args;

use atlas_cli_support::CliPathMode;

pub(crate) const DEFAULT_WEB_PORT: u16 = 4727;

#[derive(Debug, Args)]
#[command(
    after_help = "Examples:\n  atlas web\n  atlas web --open\n  atlas web --port 4728 --path-mode repo"
)]
pub(crate) struct WebArgs {
    #[arg(long,value_parser=crate::cli::args::parse_search_profile,help="Default search profile: bge-base or embeddinggemma; default: sole stored profile, or bge-base when both exist")]
    pub(crate) search_profile: Option<atlas_domain::SearchProfileId>,
    #[arg(
        long,
        global = true,
        value_enum,
        default_value_t = CliPathMode::Global,
        help_heading = "Path Overrides",
        help = "Use global install paths by default, or force checkout-local developer paths with repo"
    )]
    pub(crate) path_mode: CliPathMode,
    #[arg(
        long,
        global = true,
        help_heading = "Path Overrides",
        help = "Override the PF2E source checkout path"
    )]
    pub(crate) source: Option<PathBuf>,
    #[arg(
        long,
        global = true,
        help_heading = "Path Overrides",
        help = "Override the embedding model cache root"
    )]
    pub(crate) embedding_cache_path: Option<PathBuf>,
    #[arg(
        long,
        global = true,
        help_heading = "Path Overrides",
        help = "Override the SQLite artifact path"
    )]
    pub(crate) index: Option<PathBuf>,
    #[arg(long, help = "Bind this localhost port; otherwise try ports 4727-4826")]
    pub(crate) port: Option<u16>,
    #[arg(long, help = "Open the local web URL in the default browser")]
    pub(crate) open: bool,
    #[arg(long, hide = true)]
    pub(crate) managed_worker: Option<String>,
    /// Use stdout for the versioned ready event and stdin for the owning pipe.
    #[arg(long, hide = true, conflicts_with = "open")]
    pub(crate) desktop_launcher: bool,
    /// Private paired development checks and foreground launch modes.
    #[arg(long, hide = true, value_enum, conflicts_with_all=["desktop_launcher","open"],requires="index")]
    pub(crate) preview: Option<Preview>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum Preview {
    Check,
    Managed,
    Direct,
}
