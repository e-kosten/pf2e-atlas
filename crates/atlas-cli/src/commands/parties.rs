use super::saved_workspace::{ReviewedMember, SelectionOptions, WorkspaceOptions, respond};
use atlas_app_model::{
    CharacterLevelUpdate, CreatePartyRequest, DeletePartyRequest, PartyEdit, PartyView,
};
use clap::{ArgGroup, Args, Subcommand};
use std::process::ExitCode;

#[derive(Debug, Args)]
#[command(
    after_help = "Examples:\n  atlas parties list --json\n  atlas parties context \"Example party\" --section equipment --section money --json\n  atlas parties add PARTY_KEY --member CHARACTER_KEY=REVISION --expected-revision PARTY_REVISION\n\nRead commands accept keys or exact unique names. --member takes a character key and its reviewed revision, separated by '='."
)]
pub(crate) struct PartiesArgs {
    #[command(flatten)]
    pub workspace: WorkspaceOptions,
    #[command(subcommand)]
    command: PartyCommand,
}

#[derive(Debug, Subcommand)]
enum PartyCommand {
    #[command(alias = "ls", about = "List saved parties and their roster sizes")]
    List {
        #[arg(long, value_enum, default_value_t = super::ReportDetail::Summary, help = "Include every ordered roster with --detail full")]
        detail: super::ReportDetail,
    },
    /// Show the ordered roster and reviewed character revisions.
    Show {
        #[arg(add = clap_complete::ArgValueCompleter::new(crate::commands::completions::party_keys))]
        party: String,
    },
    /// Read coherent build and loadout context for every member.
    Context {
        #[arg(add = clap_complete::ArgValueCompleter::new(crate::commands::completions::party_keys))]
        party: String,
        #[command(flatten)]
        selection: SelectionOptions,
    },
    /// Create a party with optional reviewed existing characters.
    Create {
        name: String,
        #[arg(
            long = "member",
            help = "CHARACTER_KEY=REVISION; repeat for initial roster order"
        )]
        members: Vec<ReviewedMember>,
    },
    /// Rename a saved party.
    Edit {
        party: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        expected_revision: i64,
    },
    /// Delete the party, preserving its characters.
    Delete {
        party: String,
        #[arg(long)]
        expected_revision: i64,
    },
    /// Append reviewed saved characters to the roster.
    Add {
        party: String,
        #[arg(
            long = "member",
            required = true,
            help = "Reviewed CHARACTER_KEY=REVISION; repeat to add several"
        )]
        members: Vec<ReviewedMember>,
        #[arg(long)]
        expected_revision: i64,
    },
    /// Remove memberships, preserving saved characters.
    Remove {
        party: String,
        #[arg(long = "character", required = true)]
        characters: Vec<String>,
        #[arg(long)]
        expected_revision: i64,
    },
    /// Supply the full reviewed roster in the desired order.
    Reorder {
        party: String,
        #[arg(
            long = "member",
            required = true,
            help = "Reviewed CHARACTER_KEY=REVISION; supply every member once"
        )]
        members: Vec<ReviewedMember>,
        #[arg(long)]
        expected_revision: i64,
    },
    /// Set or clear selected character levels atomically across their rosters.
    SetLevel(LevelOptions),
}

#[derive(Debug, Args)]
#[command(group(ArgGroup::new("level_change").required(true).args(["level", "clear"])))]
struct LevelOptions {
    party: String,
    #[arg(
        long = "member",
        required = true,
        help = "Selected CHARACTER_KEY=REVISION; repeat for several PCs"
    )]
    members: Vec<ReviewedMember>,
    #[arg(long)]
    expected_revision: i64,
    #[arg(long, value_parser = clap::value_parser!(i64).range(1..=20))]
    level: Option<i64>,
    #[arg(long)]
    clear: bool,
}

pub(crate) fn run(args: PartiesArgs) -> Result<ExitCode, String> {
    let json = args.workspace.json;
    let request = if let PartyCommand::Context { selection, .. } = &args.command {
        match selection.request() {
            Ok(request) => Some(request),
            Err(error) => return super::product::report_app_error(error, json),
        }
    } else {
        None
    };
    let service = match args.workspace.connect() {
        Ok(s) => s,
        Err(e) => return super::product::report_app_error(e, json),
    };
    match args.command {
        PartyCommand::List {
            detail: super::ReportDetail::Full,
        } => respond(service.parties(), json, |view| {
            if view.parties.is_empty() {
                return "No saved parties.\n".into();
            }
            view.parties
                .iter()
                .map(roster)
                .collect::<Vec<_>>()
                .join("\n")
        }),
        PartyCommand::List { .. } => respond(service.party_directory(), json, |view| {
            if view.parties.is_empty() {
                return "No saved parties.\n".into();
            }
            view.parties
                .iter()
                .map(|p| {
                    format!(
                        "{} · {} characters\n  {}  revision {}\n",
                        p.name, p.member_count, p.party_key, p.revision
                    )
                })
                .collect()
        }),
        PartyCommand::Show { party } => respond(service.party_roster(&party), json, roster),
        PartyCommand::Context { party, selection } => {
            let result = service.party_context(&party, request.unwrap_or_default());
            if json && selection.detail == super::saved_workspace::SheetDetail::Standard {
                return super::saved_workspace::respond_json(result.map(|party| serde_json::json!({
                    "party_key": party.party_key, "name": party.name, "revision": party.revision,
                    "selected_sections": party.selected_sections,
                    "members": party.members.iter().map(super::characters::output::compact_character).collect::<Vec<_>>()
                })));
            }
            respond(result, json, |view| {
                let mut text = format!(
                    "{} · {} characters\n{}  revision {}\n\n",
                    view.name,
                    view.members.len(),
                    view.party_key,
                    view.revision
                );
                for member in &view.members {
                    text.push_str(&super::characters::output::character(member, &selection));
                    text.push('\n');
                }
                text
            })
        }
        PartyCommand::Create { name, members } => respond(
            service.create_party(CreatePartyRequest {
                name,
                members: members.into_iter().map(|m| m.0).collect(),
            }),
            json,
            roster,
        ),
        PartyCommand::Edit {
            party,
            name,
            expected_revision,
        } => respond(
            service.edit_party(&party, expected_revision, PartyEdit::Rename { name }, None),
            json,
            roster,
        ),
        PartyCommand::Delete {
            party,
            expected_revision,
        } => respond(
            service.delete_party(&party, DeletePartyRequest { expected_revision }),
            json,
            |view| {
                format!(
                    "Deleted party {}. Its characters are preserved.\n",
                    view.party_key
                )
            },
        ),
        PartyCommand::Add {
            party,
            members,
            expected_revision,
        } => respond(
            service.edit_party(
                &party,
                expected_revision,
                PartyEdit::Append {
                    members: members.into_iter().map(|m| m.0).collect(),
                },
                None,
            ),
            json,
            roster,
        ),
        PartyCommand::Remove {
            party,
            characters,
            expected_revision,
        } => respond(
            service.edit_party(
                &party,
                expected_revision,
                PartyEdit::Remove {
                    character_keys: characters,
                },
                None,
            ),
            json,
            roster,
        ),
        PartyCommand::Reorder {
            party,
            members,
            expected_revision,
        } => respond(
            service.edit_party(
                &party,
                expected_revision,
                PartyEdit::Reorder {
                    members: members.into_iter().map(|m| m.0).collect(),
                },
                None,
            ),
            json,
            roster,
        ),
        PartyCommand::SetLevel(options) => respond(
            service.edit_party(
                &options.party,
                options.expected_revision,
                PartyEdit::SetLevels {
                    updates: options
                        .members
                        .into_iter()
                        .map(|m| CharacterLevelUpdate {
                            character_key: m.0.character_key,
                            expected_character_revision: m.0.expected_character_revision,
                            level: options.level,
                        })
                        .collect(),
                },
                None,
            ),
            json,
            roster,
        ),
    }
}

fn roster(view: &PartyView) -> String {
    let mut text = format!(
        "{} · {} characters\n{}  revision {}\n",
        view.name,
        view.members.len(),
        view.party_key,
        view.revision
    );
    for (i, member) in view.members.iter().enumerate() {
        text.push_str(&format!(
            "  {}. {} · level {}\n     {}={}\n",
            i + 1,
            member.name,
            member
                .level
                .map_or_else(|| "unknown".into(), |v| v.to_string()),
            member.character_key,
            member.character_revision
        ));
    }
    text
}
