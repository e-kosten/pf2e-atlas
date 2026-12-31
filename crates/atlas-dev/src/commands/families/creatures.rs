//! Source-backed candidates for creature family review.

use atlas_cli_support::write_json_data;
use atlas_domain::{RecordKey, normalize_record_name};
use atlas_foundry_model::{ActorSourcePF2e, FoundryDocumentSource};
use clap::Args;
use serde::Serialize;
use serde_json::json;
use std::{collections::BTreeMap, path::PathBuf, process::ExitCode};

#[derive(Debug, Args)]
pub(crate) struct CreatureAuditOptions {
    #[arg(long, help = "Path to the Foundry PF2e source checkout")]
    source: PathBuf,
    #[arg(long, help = "Emit exact actor records and candidate evidence")]
    pub(crate) json: bool,
}

#[derive(Serialize)]
struct Actor<'a> {
    key: RecordKey,
    source_path: &'a str,
    name: &'a str,
    publication: Option<&'a str>,
    level: Option<&'a serde_json::Number>,
    token_name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    blurb: Option<&'a str>,
    authored_adjustment: Option<&'a atlas_foundry_model::generated::NPCAttributesSourceAdjustment>,
}

#[derive(Serialize)]
struct SharedBlurb<'a> {
    publication: &'a str,
    source_directory: &'a str,
    descriptor: String,
    members: Vec<&'a Actor<'a>>,
}

#[derive(Serialize)]
struct VariantBlurb<'a> {
    descriptor: String,
    actor: &'a Actor<'a>,
}

fn blurb_candidates<'a>(actors: &'a [Actor<'a>]) -> (Vec<SharedBlurb<'a>>, Vec<VariantBlurb<'a>>) {
    let mut shared = BTreeMap::<_, Vec<_>>::new();
    let mut explicit = Vec::new();
    for actor in actors {
        let Some(blurb) = actor.blurb else { continue };
        let normalized = normalize_record_name(blurb);
        let descriptor = if let Some(descriptor) = normalized.strip_prefix("variant ") {
            explicit.push(VariantBlurb {
                descriptor: descriptor.to_owned(),
                actor,
            });
            descriptor
        } else {
            normalized.as_str()
        };
        if let (Some(publication), Some((directory, _))) =
            (actor.publication, actor.source_path.rsplit_once('/'))
            && !publication.trim().is_empty()
            && !descriptor.is_empty()
            && descriptor != "variant"
        {
            let descriptor = descriptor
                .split_once(' ')
                .filter(|(first, _)| {
                    matches!(
                        *first,
                        "female" | "male" | "nonbinary" | "non-binary" | "agender" | "genderfluid"
                    )
                })
                .map_or(descriptor, |(_, rest)| rest);
            shared
                .entry((publication, directory, descriptor.to_owned()))
                .or_default()
                .push(actor);
        }
    }
    let groups = shared
        .into_iter()
        .filter_map(|((publication, source_directory, descriptor), members)| {
            members
                .iter()
                .any(|actor| actor.name != members[0].name)
                .then_some(SharedBlurb {
                    publication,
                    source_directory,
                    descriptor,
                    members,
                })
        })
        .collect();
    (groups, explicit)
}

pub(crate) fn run(options: CreatureAuditOptions) -> Result<ExitCode, String> {
    let source = atlas_ingest::load_foundry_documents(&options.source, None)
        .map_err(|error| error.to_string())?;
    let mut actors = Vec::new();
    for document in source.packs.iter().flat_map(|pack| &pack.documents) {
        let Some(FoundryDocumentSource::Actor(actor)) = document.admission.model.as_ref() else {
            continue;
        };
        let ActorSourcePF2e::NPCSource(npc) = actor.as_ref() else {
            continue;
        };
        let (Some(id), Some(name)) = (npc._id.as_value(), npc.name.as_value()) else {
            continue;
        };
        let key = RecordKey::parse(&format!("{}:{id}", document.provenance.pack_name))
            .map_err(|error| error.to_string())?;
        let system = npc.system.as_value();
        let details = system.and_then(|system| system.details.as_value());
        actors.push(Actor {
            key,
            source_path: &document.provenance.source_path,
            name,
            publication: details
                .and_then(|details| details.publication.as_value())
                .and_then(|publication| publication.title.as_value())
                .map(String::as_str),
            level: details
                .and_then(|details| details.level.as_value())
                .and_then(|level| level.value.as_value()),
            token_name: npc
                .prototype_token
                .as_value()
                .and_then(|token| token.name.as_value())
                .map(String::as_str),
            blurb: details
                .and_then(|details| details.blurb.as_value())
                .map(String::as_str),
            authored_adjustment: system
                .and_then(|system| system.attributes.as_value())
                .and_then(|attributes| attributes.adjustment.as_value()),
        });
    }
    actors.sort_by(|a, b| a.key.cmp(&b.key));
    let mut by_token = BTreeMap::<_, Vec<&Actor<'_>>>::new();
    for actor in &actors {
        if let (Some(publication), Some(token_name)) = (actor.publication, actor.token_name)
            && !token_name.is_empty()
        {
            by_token
                .entry((publication, token_name))
                .or_default()
                .push(actor);
        }
    }
    let candidates: Vec<_> = by_token.into_iter().filter_map(|((publication, token_name), members)| {
        let first = members.first()?;
        members.iter().any(|member| member.name != first.name)
            .then(|| json!({ "publication": publication, "token_name": token_name, "members": members }))
    }).collect();
    let (shared_blurb_candidates, explicit_variant_blurb_candidates) = blurb_candidates(&actors);
    if options.json {
        write_json_data(json!({
            "records": actors,
            "shared_token_candidates": candidates,
            "shared_blurb_candidates": shared_blurb_candidates,
            "explicit_variant_blurb_candidates": explicit_variant_blurb_candidates,
        }))?;
    } else {
        println!(
            "Audited {} NPCs and found {} shared-token candidates.",
            actors.len(),
            candidates.len()
        );
        println!(
            "Found {} shared-blurb candidates and {} actors with an explicit Variant blurb.",
            shared_blurb_candidates.len(),
            explicit_variant_blurb_candidates.len(),
        );
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blurbs_keep_original_evidence_and_group_within_source_directory_and_publication() {
        let actor = |name, source_path, publication, blurb| Actor {
            key: RecordKey::parse(&format!("actors:{name}")).unwrap(),
            source_path,
            name,
            publication,
            level: None,
            token_name: None,
            blurb,
            authored_adjustment: None,
        };
        let actors = [
            actor(
                "Balance",
                "pack/chapter/balance.json",
                Some("Book"),
                Some("Nonbinary kasesh triarch"),
            ),
            actor(
                "Death",
                "pack/chapter/death.json",
                Some("Book"),
                Some("Male kasesh triarch"),
            ),
            actor(
                "Life",
                "pack/chapter/life.json",
                Some("Book"),
                Some("Female kasesh triarch"),
            ),
            actor(
                "Other",
                "pack/other.csv",
                Some("Book"),
                Some("kasesh triarch"),
            ),
            actor(
                "Uncredited",
                "pack/chapter/uncredited.json",
                None,
                Some("kasesh triarch"),
            ),
            actor(
                "Foreign",
                "pack/chapter/foreign.json",
                Some("Other book"),
                Some("kasesh triarch"),
            ),
            actor(
                "Single",
                "pack/single.json",
                Some("Book"),
                Some("  Variant   Female Kurobozu "),
            ),
            actor("Blank", "pack/blank.json", Some("Book"), Some("   ")),
            actor("Missing", "pack/missing.json", Some("Book"), None),
        ];
        let (groups, variants) = blurb_candidates(&actors);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].publication, "Book");
        assert_eq!(groups[0].source_directory, "pack/chapter");
        assert_eq!(groups[0].descriptor, "kasesh triarch");
        assert_eq!(
            groups[0]
                .members
                .iter()
                .map(|actor| actor.name)
                .collect::<Vec<_>>(),
            ["Balance", "Death", "Life"]
        );
        assert_eq!(variants.len(), 1);
        assert_eq!(variants[0].descriptor, "female kurobozu");
        assert_eq!(
            variants[0].actor.blurb,
            Some("  Variant   Female Kurobozu ")
        );
    }
}
