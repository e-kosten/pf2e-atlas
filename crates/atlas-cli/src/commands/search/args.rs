use crate::cli::args::FilterOptions;
use atlas_app_model::RetrievalModeView;
use atlas_cli_support::CliPathMode;
use atlas_search::DEFAULT_SEARCH_PAGE_SIZE;
use clap::{Args, ValueEnum};
use std::path::PathBuf;
#[derive(Debug, Args)]
#[command(
    after_help = "Examples:\n  atlas search --kind spell --trait healing\n  atlas search 'Ghoul Fever' --retrieval fts --json\n  atlas search fire --detail preview\n  atlas search fire --detail full --json\n  atlas search --where 'defenses.hp.maximum >= 80 && \"undead\" in traits'\n  atlas search --kind ancestry_feat --where 'proficiency_grants.exists(g, g.subject == \"deception\" && g.rank == \"expert\")'\n  atlas search --where 'progression_effects.exists(e, e.target == \"darkvision\" && e.operation == \"grant\")'\n  atlas search --where 'progression_with(\"classfeatures:8dAm3ULUqaK4N5a7\", \"offers\", \"feats-srd:HkbP5zbN2meRiP7w\")'\n  atlas search --where 'feat.skill_prerequisites.exists(p, p.skill == \"medicine\" && p.rank == \"trained\")'\n  atlas search --trait dedication --where 'feat.attribute_prerequisites.exists(p, p.attribute == \"charisma\" && p.minimum == 2)'\n  atlas search --links-to \"Leather Armor\" --kind creature\n  atlas search --where 'links_to(\"equipment-srd:KEY\") || linked_from(\"bestiary:KEY\", \"main_entry\")'\n  atlas filters fields\n\nOpen a result with atlas record get RECORD_KEY. To read a specific match, pass its navigation JSON to atlas record get --navigation. Use the same --index or --path-mode as the search. JSON next_args continues a page in the same workspace."
)]
pub(crate) struct SearchOptions {
    #[arg(
        long,
        value_enum,
        default_value = "records",
        help = "Return record summaries, a best-match preview, or full evidence"
    )]
    pub(crate) detail: SearchDetail,
    #[arg(
        long,
        value_enum,
        requires = "query",
        conflicts_with = "print_filter",
        help = "Search all content or only Core sections chosen for each record kind (default all)"
    )]
    pub(crate) search_content: Option<crate::cli::args::CliSearchContent>,
    #[arg(
        long,
        help = "Result order: relevance, random or repeat name_asc/name_desc, level_asc/level_desc, unit_price_asc/unit_price_desc"
    )]
    pub(crate) sort: Vec<String>,
    #[arg(
        long,
        help = "Random order seed (requires only --sort random); generated when omitted"
    )]
    pub(crate) seed: Option<u32>,
    #[arg(
        long,
        default_value = "score",
        help = "Hybrid text ranking: score fusion or reciprocal rank fusion (rrf)"
    )]
    pub(crate) ranking: atlas_domain::SearchRanking,
    #[arg(long,value_parser=crate::cli::args::parse_search_profile,help="Stored search profile: bge-base or embeddinggemma; default: workspace preference, then the automatic profile")]
    pub(crate) search_profile: Option<atlas_domain::SearchProfileId>,
    #[arg(help = "Text query; omit to browse eligible records alphabetically")]
    pub(crate) query: Option<String>,
    #[arg(long, help = "Override the SQLite workspace path")]
    pub(crate) index: Option<PathBuf>,
    #[arg(long, default_value_t = DEFAULT_SEARCH_PAGE_SIZE, help = "Results per page (1-100)")]
    pub(crate) limit: u32,
    #[arg(long, default_value_t = 1, help = "Page number, starting at 1")]
    pub(crate) page: u32,
    #[command(flatten)]
    pub(crate) filter_options: FilterOptions,
    #[arg(
        long,
        value_enum,
        requires = "query",
        help = "Text retrieval; defaults to hybrid with semantic models or fts on a keyword-only workspace"
    )]
    pub(crate) retrieval: Option<CliRetrievalMode>,
    #[arg(long, help = "Override the embedding model cache root")]
    pub(crate) embedding_cache_path: Option<PathBuf>,
    #[arg(long, value_enum, default_value_t = CliPathMode::Global, help = "Use global runtime paths or checkout-local repo paths")]
    pub(crate) path_mode: CliPathMode,
    #[arg(
        long,
        help = "Print the validated shared predicate without opening an artifact"
    )]
    pub(crate) print_filter: bool,
    #[arg(
        long,
        conflicts_with = "print_filter",
        help = "Read only the artifact generation from the previous search page"
    )]
    pub(crate) artifact_generation: Option<String>,
    #[arg(long, help = "Emit the standard JSON envelope")]
    pub(crate) json: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum CliRetrievalMode {
    Fts,
    Vector,
    Hybrid,
}
impl From<CliRetrievalMode> for RetrievalModeView {
    fn from(value: CliRetrievalMode) -> Self {
        match value {
            CliRetrievalMode::Fts => Self::Lexical,
            CliRetrievalMode::Vector => Self::Semantic,
            CliRetrievalMode::Hybrid => Self::Hybrid,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum SearchDetail {
    Records,
    Preview,
    Full,
}

impl From<SearchDetail> for atlas_app_model::SearchResultDetail {
    fn from(value: SearchDetail) -> Self {
        match value {
            SearchDetail::Records => Self::Records,
            SearchDetail::Preview => Self::Compact,
            SearchDetail::Full => Self::Evidence,
        }
    }
}
