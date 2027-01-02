//! Rebuild a record's hypothetical spell path from the current answers and
//! one edit. Only the service can issue visit scopes or qualify member actions.
use super::*;
use atlas_app_model::{
    ProgressionInputEdit, ProgressionInputOperation as Op, ProgressionInputView,
    ProgressionPathContextView as Context, ProgressionRequest,
};
use atlas_app_service::{AppServiceError, AppServiceResult};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Destination {
    Record,
    Options(String),
    Member(String),
    Offer(String),
}

enum Page {
    Options,
    Graph(Box<ProgressionView>),
    Offer(Box<ProgressionLinkView>),
}

// Use a compact identity for the complete witness. Only an offer found
// on the freshly resolved path can supply a visit.
fn offer_id(link: &ProgressionLinkView) -> String {
    format!("{:x}", Sha256::digest(link.witness.as_bytes()))
}

// Bound both the command size and the number of service reads. Rebuild the
// cursor from the resolved selections so changing an answer never grows it.
// Capacity, four attunements, primary limit, two primaries and the next edit.
const MAX_EDITS: usize = 9;
const MAX_BYTES: usize = 2048;
type Edit = (String, Op, Option<String>);

fn prefix(f: &Followup<'_>) -> String {
    format!("v3/{}/{}/", f.generation, f.key)
}

fn operation(control: &ProgressionInputView) -> Op {
    if control.multiple { Op::Add } else { Op::Set }
}

fn command(
    f: &Followup<'_>,
    path: &Context,
    change: Option<Edit>,
    destination: Destination,
    offset: Option<usize>,
) -> Option<Vec<String>> {
    let edits = path
        .controls
        .iter()
        .flat_map(|control| {
            control.selected.iter().map(|option| {
                (
                    control.key.clone(),
                    operation(control),
                    Some(option.key.clone()),
                )
            })
        })
        .chain(change)
        .collect::<Vec<_>>();
    let token = prefix(f) + &serde_json::to_string(&(&edits, destination)).ok()?;
    if edits.len() > MAX_EDITS || token.len() > MAX_BYTES {
        return None;
    }
    let mut command = args(f, &token)?;
    if let Some(offset) = offset {
        command.push(format!("--offset={offset}"));
    }
    command.extend(["--".into(), f.key.into()]);
    Some(command)
}

fn invalid() -> AppServiceError {
    AppServiceError::invalid_request("Use a current spell path from this record’s overview.")
}

pub(in crate::commands::record::progression) fn initial(
    service: &AtlasAppService,
    f: &Followup<'_>,
) -> AppServiceResult<Option<Box<Context>>> {
    Ok(service
        .progression_spell_path(
            f.key.into(),
            f.generation.into(),
            vec![],
            None,
            &ReadExecutionContext::uncancellable(),
        )?
        .filter(|c| !c.controls.is_empty()))
}

fn replay(
    service: &AtlasAppService,
    f: &Followup<'_>,
    token: &str,
    offset: Option<usize>,
    filtered: bool,
) -> AppServiceResult<(Box<Context>, Page)> {
    if token.len() > MAX_BYTES {
        return Err(invalid());
    }
    let raw = token.strip_prefix(&prefix(f)).ok_or_else(invalid)?;
    let (edits, destination): (Vec<Edit>, Destination) =
        serde_json::from_str(raw).map_err(|_| invalid())?;
    if (filtered && !matches!(destination, Destination::Offer(_)))
        || edits.len() > MAX_EDITS
        || (edits.is_empty() && matches!(destination, Destination::Record))
        || serde_json::to_string(&(&edits, &destination)).map_err(|_| invalid())? != raw
    {
        return Err(invalid());
    }
    // Only the last edit on a record action may change an existing
    // selection. Everything else describes the currently selected values.
    let selected = edits.len() - usize::from(matches!(destination, Destination::Record));
    for (index, (input, operation, value)) in edits[..selected].iter().enumerate() {
        if !matches!(operation, Op::Set | Op::Add)
            || value.is_none()
            || (*operation == Op::Set && edits[..index].iter().any(|(key, ..)| key == input))
        {
            return Err(invalid());
        }
    }
    let input_page = match &destination {
        Destination::Options(input) => Some((input.clone(), offset.ok_or_else(invalid)?)),
        _ => None,
    };
    let path = service
        .progression_spell_path(
            f.key.into(),
            f.generation.into(),
            edits
                .into_iter()
                .map(|(input, operation, value)| ProgressionInputEdit {
                    input,
                    operation,
                    value,
                })
                .collect(),
            input_page,
            &ReadExecutionContext::uncancellable(),
        )?
        .ok_or_else(invalid)?;
    if !matches!(destination, Destination::Record) && !path.cleared.is_empty() {
        return Err(invalid());
    }
    let record = |key: &str, scope, read| {
        service.record_progression(
            ProgressionRequest {
                record_key: key.to_string(),
                artifact_generation: f.generation.into(),
                visit_scope: scope,
                list_page: true,
                read,
            },
            &ReadExecutionContext::uncancellable(),
        )
    };
    let (key, scope, connections) = match &destination {
        Destination::Options(_) => return Ok((path, Page::Options)),
        Destination::Member(member) => {
            let ProgressionResult::DirectOptions { page, .. } = record(
                f.key,
                path.visit_scope.clone(),
                ProgressionRead::DirectOptions { offset: 0 },
            )?
            .result
            else {
                return Err(invalid());
            };
            let mut entries = page
                .entries
                .iter()
                .filter(|e| e.navigation.record_key == *member);
            let action = entries
                .next()
                .and_then(AtlasAppService::next_spell_action)
                .ok_or_else(invalid)?;
            if entries.next().is_some()
                || !matches!(action.subject, ProgressionSubject::Record { .. })
            {
                return Err(invalid());
            }
            (
                member.clone(),
                action.visit_scope.clone(),
                Some(atlas_app_model::ProgressionConnectionScope::Records),
            )
        }
        Destination::Record | Destination::Offer(_) => {
            (f.key.to_owned(), path.visit_scope.clone(), None)
        }
    };
    let view = record(
        &key,
        scope,
        ProgressionRead::Graph {
            direction: ProgressionPathDirection::Outgoing,
            offset: if matches!(destination, Destination::Offer(_)) {
                0
            } else {
                offset.unwrap_or_default()
            },
            scope: connections,
        },
    )?;
    if let Destination::Offer(id) = destination {
        let ProgressionResult::Graph { page, .. } = view.result else {
            return Err(invalid());
        };
        let mut matches = page
            .decisions
            .ok_or_else(invalid)?
            .choices
            .into_iter()
            .filter(|link| spell_pool(link) && offer_id(link) == id);
        let link = matches.next().ok_or_else(invalid)?;
        if matches.next().is_some() {
            return Err(invalid());
        }
        return Ok((path, Page::Offer(Box::new(link))));
    }
    Ok((path, Page::Graph(Box::new(view))))
}

pub(in crate::commands::record::progression) fn follow(
    service: &AtlasAppService,
    f: &Followup<'_>,
    token: &str,
    options: &ProgressionOptions,
) -> Result<ExitCode, String> {
    let filtered = options.spell_filters().next().is_some();
    let (path, view) =
        match app_result(replay(service, f, token, options.offset, filtered), f.json)? {
            ControlFlow::Continue(v) => v,
            ControlFlow::Break(exit) => return Ok(exit),
        };
    let mut output = f.json.then(|| json!({"artifact_generation": f.generation}));
    if let Page::Offer(link) = view {
        return show_options(service, options, f, token, &link, Some(&path));
    }
    if let Page::Graph(view) = view {
        let page = present_record(&view, f, token, None, output.as_mut())?;
        if let Some(decisions) = &page.decisions {
            let mut node = output
                .as_mut()
                .map(|v| &mut v["result"]["page"]["decisions"]);
            for (i, link) in decisions.choices.iter().enumerate() {
                if spell_pool(link)
                    && let Some(args) =
                        command(f, &path, None, Destination::Offer(offer_id(link)), None)
                {
                    let item = node.as_deref_mut().map(|v| &mut v["choices"][i]);
                    present_action(item, &offer_title(link), &link.qualifications, args);
                }
            }
            if let Some(options) = &decisions.direct_options {
                for (i, entry) in options.entries.iter().enumerate() {
                    let Some(action) = AtlasAppService::next_spell_action(entry) else {
                        continue;
                    };
                    let ProgressionSubject::Record { record_key } = &action.subject else {
                        continue;
                    };
                    if let Some(args) = command(
                        f,
                        &path,
                        None,
                        Destination::Member(record_key.clone()),
                        None,
                    ) {
                        let item = node
                            .as_deref_mut()
                            .map(|v| &mut v["direct_options"]["entries"][i]);
                        present_action(item, &entry.title, &entry.qualifications, args);
                    }
                }
            }
        }
    }
    present(&path, f, output.as_mut());
    if let Some(output) = output {
        write_json_data(output)?;
    }
    Ok(ExitCode::SUCCESS)
}

pub(in crate::commands::record::progression) fn present(
    path: &Context,
    f: &Followup<'_>,
    mut output: Option<&mut Value>,
) {
    if let Some(out) = &mut output {
        out["path"] = json!(path);
    } else {
        if let Some(reason) = &path.empty_reason {
            line(2, reason);
        }
        if !path.cleared.is_empty() {
            println!("Cleared {}", path.cleared.join(", "));
        }
    }
    for (i, control) in path.controls.iter().enumerate() {
        if !f.json {
            heading(&control.label);
        }
        let full = control
            .max_selections
            .is_some_and(|limit| control.selected.len() >= limit);
        for (selected, field, items) in [
            (true, "selected", &control.selected),
            (false, "options", &control.options),
        ] {
            for (j, item) in items.iter().enumerate() {
                if !selected && (full || control.selected.contains(item)) {
                    continue;
                }
                let (op, value) = if selected && !control.multiple {
                    (Op::Clear, None)
                } else {
                    (
                        if selected {
                            Op::Remove
                        } else {
                            operation(control)
                        },
                        Some(item.key.clone()),
                    )
                };
                let edit = (control.key.clone(), op, value);
                let args = command(f, path, Some(edit), Destination::Record, None);
                if let Some(out) = &mut output {
                    if let Some(args) = args {
                        let action = if selected { "remove_args" } else { "open_args" };
                        out["path"]["controls"][i][field][j][action] = json!(args);
                    }
                } else {
                    let prefix = if selected { "Selected · remove " } else { "" };
                    line(2, &format!("{prefix}{}", item.title));
                    if let Some(args) = args {
                        println!("    {}", shell_command(&args));
                    }
                }
            }
        }
        if let Some(offset) = control.next_offset
            && let Some(args) = command(
                f,
                path,
                None,
                Destination::Options(control.key.clone()),
                Some(offset),
            )
        {
            if let Some(out) = &mut output {
                out["path"]["controls"][i]["next_args"] = json!(args);
            } else {
                println!("  More options  {}", shell_command(&args));
            }
        }
    }
}
