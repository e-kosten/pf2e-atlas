//! Replay links and edits on the freshly admitted record. The cursor cannot carry
//! a caller-supplied predicate, replacement source, or visit scope.
pub(super) mod inputs;
use super::*;
use atlas_app_model::{
    ProgressionInputEdit, ProgressionInputOperation, ProgressionLinkView,
    ProgressionSubjectRead as Read, ProgressionSubjectRequest,
    ProgressionSubjectResult as ResultView,
};
use atlas_app_service::AtlasAppService;

fn links(result: &ProgressionResult) -> [&[ProgressionLinkView]; 2] {
    match result {
        ProgressionResult::Overview(v) => [&v.choices, &v.available_through.choices],
        ProgressionResult::AvailableThrough(v) => [&[], &v.choices],
        _ => [&[], &[]],
    }
}
fn cursor(
    f: &Followup<'_>,
    side: usize,
    index: usize,
    link: &ProgressionLinkView,
) -> Option<String> {
    if side == 0
        && let ProgressionSubject::Choice { key } = &link.subject
        && link.visit_scope.is_some()
        && atlas_record::progression::decisions::spell_source(f.key, key)
    {
        return Some(format!("v2/{}/{}/{index}", f.generation, f.key));
    }
    spell_pool(link).then(|| format!("v1/{}/{}/{side}/{index}", f.generation, f.key))
}

fn spell_pool(link: &ProgressionLinkView) -> bool {
    matches!(link.subject, ProgressionSubject::Requirement { .. })
        && link.visit_scope.is_some()
        && link.step.as_ref().and_then(|s| s.spell.as_ref()).is_some()
}

fn args(f: &Followup<'_>, token: &str) -> Option<Vec<String>> {
    let mut args = progression_args(f.generation, f.workspace?, f.json);
    args.push(format!("--follow={token}"));
    Some(args)
}
pub(super) fn present(result: &ProgressionResult, f: &Followup<'_>, mut out: Option<&mut Value>) {
    for (side, items) in links(result).iter().enumerate() {
        for (index, link) in items.iter().enumerate() {
            let Some(mut command) = cursor(f, side, index, link).and_then(|s| args(f, &s)) else {
                continue;
            };
            command.extend(["--".into(), f.key.into()]);
            let node = out.as_deref_mut().map(|node| {
                let parent = if side == 1 && matches!(result, ProgressionResult::Overview(_)) {
                    &mut node["available_through"]
                } else {
                    node
                };
                &mut parent["choices"][index]
            });
            present_action(node, &link.title, &link.qualifications, command);
        }
    }
}

fn present_action(
    node: Option<&mut Value>,
    title: &str,
    qualifications: &[String],
    command: Vec<String>,
) {
    if let Some(node) = node {
        node["open_args"] = json!(command);
    } else {
        line(2, title);
        for note in qualifications {
            line(4, note);
        }
        println!("    {}", shell_command(&command));
    }
}

// A member may also have a record action. Its dependent choice takes precedence.
fn continuation<'a>(
    provider: &str,
    entry: &'a ProgressionAccessEntryView,
) -> Option<&'a ProgressionLinkView> {
    let mut choices = entry.facts.iter().filter(|link| {
        matches!(&link.subject, ProgressionSubject::Choice { key }
            if atlas_record::progression::decisions::spell_source(provider, key))
    });
    if let Some(choice) = choices.next() {
        return (choices.next().is_none() && choice.visit_scope.is_some()).then_some(choice);
    }
    let [action] = entry.actions.as_slice() else {
        return None;
    };
    (action.role == atlas_app_model::ProgressionLinkRole::Decision
        && action.visit_scope.is_some()
        && matches!(&action.subject, ProgressionSubject::Record { record_key }
            if record_key == &entry.navigation.record_key))
    .then_some(action)
}

pub(super) fn follow(
    service: &AtlasAppService,
    view: &ProgressionView,
    options: &ProgressionOptions,
    f: &Followup<'_>,
    token: &str,
) -> Result<ExitCode, String> {
    let invalid = || invalid_visit(f);
    let filtered = options.spell_name.is_some()
        || options.spell_rank.is_some()
        || options.spell_trait.is_some()
        || options.spell_rarity.is_some();
    if token.starts_with("v3/") && options.direction == Direction::Overview {
        return inputs::follow(service, f, token, options, filtered);
    }
    if token.len() > 512 || options.direction != Direction::Overview {
        return invalid();
    }
    let mut parts = token.split('#');
    let Some(base) = parts.next() else {
        return invalid();
    };
    let Some(link) = links(&view.result)
        .into_iter()
        .enumerate()
        .find_map(|(side, items)| {
            items
                .iter()
                .enumerate()
                .find_map(|(i, l)| (cursor(f, side, i, l).as_deref() == Some(base)).then_some(l))
        })
    else {
        return invalid();
    };
    let mut link = link.clone();
    if matches!(link.subject, ProgressionSubject::Choice { .. }) {
        if filtered {
            return invalid();
        }
        for member in parts {
            let ProgressionSubject::Choice { key } = &link.subject else {
                return invalid();
            };
            if member.is_empty() {
                return invalid();
            }
            let request = ProgressionSubjectRequest {
                artifact_generation: f.generation.into(),
                key: key.clone(),
                visit_scope: link.visit_scope.clone(),
                read: Read::ChoiceMembers {
                    members: vec![member.to_owned()],
                },
            };
            let response = match app_result(
                service.progression_subject(request, &ReadExecutionContext::uncancellable()),
                f.json,
            )? {
                ControlFlow::Continue(v) => v,
                ControlFlow::Break(exit) => return Ok(exit),
            };
            let ResultView::ChoiceMembers { page, .. } = response.result else {
                return invalid();
            };
            let [entry] = page.entries.as_slice() else {
                return invalid();
            };
            if entry.navigation.record_key != member {
                return invalid();
            }
            let Some(next) = continuation(f.key, entry) else {
                return invalid();
            };
            link = next.clone();
        }
    } else if parts.next().is_some() {
        return invalid();
    }
    if let ProgressionSubject::Record { record_key } = &link.subject {
        return show_grants(service, f, token, options.offset, &link, record_key);
    }
    show_options(service, options, f, token, &link, None)
}

fn invalid_visit(f: &Followup<'_>) -> Result<ExitCode, String> {
    report_app_error(
        AppError::new(
            AppErrorCode::InvalidRequest,
            "Use a current spell visit from this record’s overview.",
        ),
        f.json,
    )
}

fn show_options(
    service: &AtlasAppService,
    options: &ProgressionOptions,
    f: &Followup<'_>,
    token: &str,
    link: &ProgressionLinkView,
    path: Option<&atlas_app_model::ProgressionPathContextView>,
) -> Result<ExitCode, String> {
    let invalid = || invalid_visit(f);
    let (ProgressionSubject::Requirement { key } | ProgressionSubject::Choice { key }) =
        &link.subject
    else {
        return invalid();
    };
    let mut scope = link.visit_scope.clone();
    let read = |visit_scope, read| {
        service.progression_subject(
            ProgressionSubjectRequest {
                artifact_generation: f.generation.into(),
                key: key.clone(),
                visit_scope,
                read,
            },
            &ReadExecutionContext::uncancellable(),
        )
    };
    let mut next = args(f, token);
    for (input, text) in [
        ("spell_name", &options.spell_name),
        ("spell_rank", &options.spell_rank),
        ("spell_trait", &options.spell_trait),
        ("spell_rarity", &options.spell_rarity),
    ] {
        let Some(value) = text else { continue };
        let edit = ProgressionInputEdit {
            input: input.into(),
            operation: ProgressionInputOperation::Set,
            value: Some(value.clone()),
        };
        let context = match app_result(
            read(
                scope,
                Read::PathContext {
                    subject: link.subject.clone(),
                    edit: Some(edit),
                },
            ),
            f.json,
        )? {
            ControlFlow::Continue(v) => v,
            ControlFlow::Break(exit) => return Ok(exit),
        };
        let ResultView::PathContext { context } = context.result else {
            return invalid();
        };
        scope = context.visit_scope;
        if scope.is_none() {
            return invalid();
        }
        if let Some(args) = &mut next {
            args.push(format!("--{}={value}", input.replace('_', "-")))
        }
    }
    let request = options
        .offset
        .map_or(Read::ChoiceOverview { paths_only: false }, |offset| {
            Read::ChoiceOptions { offset }
        });
    let response = match app_result(read(scope, request), f.json)? {
        ControlFlow::Continue(v) => v,
        ControlFlow::Break(exit) => return Ok(exit),
    };
    let page = match &response.result {
        ResultView::ChoiceOverview { options, .. } => options.as_ref(),
        ResultView::ChoiceOptions { page, .. } => Some(page),
        _ => return invalid(),
    };
    let more = page.and_then(|p| p.next_offset).and_then(|offset| {
        let mut args = next?;
        args.extend([format!("--offset={offset}"), "--".into(), f.key.into()]);
        Some(args)
    });
    let follow_member = |entry: &atlas_app_model::ProgressionAccessEntryView| {
        if !token.starts_with("v2/") {
            return None;
        }
        continuation(f.key, entry)?;
        let mut command = args(f, &format!("{token}#{}", entry.navigation.record_key))?;
        command.extend(["--".into(), f.key.into()]);
        Some(command)
    };
    if f.json {
        let mut value = json!(response);
        value["offer"] = json!(link);
        if let Some(path) = path {
            inputs::present(path, f, Some(&mut value));
        }
        if let Some(page) = page {
            let field = if options.offset.is_some() {
                "page"
            } else {
                "options"
            };
            for (i, entry) in page.entries.iter().enumerate() {
                if let Some(command) = follow_member(entry) {
                    value["result"][field]["entries"][i]["open_args"] = json!(command);
                }
            }
        }
        super::super::navigation::bind_nested(&mut value, f.generation);
        if let Some(args) = more {
            value["next_args"] = json!(args)
        }
        write_json_data(value)?;
    } else {
        println!("{}", link.title);
        if let Some(label) = path.and_then(|p| p.label.as_deref()) {
            line(2, label);
        }
        for note in &link.qualifications {
            line(2, note)
        }
        if let ResultView::ChoiceOverview { node, .. } = &response.result {
            for note in &node.qualifications {
                line(2, note)
            }
        }
        if let Some(page) = page {
            for note in &page.instructions {
                line(2, note)
            }
            if page.entries.is_empty() {
                line(2, "No matching options.")
            }
            for entry in &page.entries {
                line(
                    2,
                    &format!("{} [{}]", entry.title, entry.navigation.record_key),
                );
                if let Some(command) = follow_member(entry) {
                    line(4, &shell_command(&command));
                }
                for note in &entry.qualifications {
                    line(4, note)
                }
            }
        }
        if let Some(args) = more {
            println!("More options  {}", shell_command(&args))
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn show_grants(
    service: &AtlasAppService,
    f: &Followup<'_>,
    token: &str,
    offset: Option<usize>,
    link: &ProgressionLinkView,
    record_key: &str,
) -> Result<ExitCode, String> {
    let request = atlas_app_model::ProgressionRequest {
        record_key: record_key.into(),
        visit_scope: link.visit_scope.clone(),
        artifact_generation: f.generation.into(),
        list_page: false,
        read: ProgressionRead::Graph {
            direction: ProgressionPathDirection::Outgoing,
            offset: offset.unwrap_or_default(),
            scope: Some(atlas_app_model::ProgressionConnectionScope::DeclaredGrants),
        },
    };
    let view = match app_result(
        service.record_progression(request, &ReadExecutionContext::uncancellable()),
        f.json,
    )? {
        ControlFlow::Continue(v) => v,
        ControlFlow::Break(exit) => return Ok(exit),
    };
    let mut output = f.json.then_some(Value::Null);
    present_record(&view, f, token, Some(link), output.as_mut())?;
    if let Some(value) = output {
        write_json_data(value)?;
    }
    Ok(ExitCode::SUCCESS)
}

fn present_record<'a>(
    view: &'a ProgressionView,
    f: &Followup<'_>,
    token: &str,
    offer: Option<&ProgressionLinkView>,
    output: Option<&mut Value>,
) -> Result<&'a ProgressionGraphPageView, String> {
    let ProgressionResult::Graph {
        page, direction, ..
    } = &view.result
    else {
        return Err("Expected a scoped progression page.".into());
    };
    let more = page.next_offset.and_then(|offset| {
        let mut command = args(f, token)?;
        command.extend([format!("--offset={offset}"), "--".into(), f.key.into()]);
        Some(command)
    });
    if let Some(value) = output {
        *value = json!(view);
        if let Some(link) = offer {
            value["offer"] = json!(link);
        }
        remove_graph_metadata(value);
        super::super::navigation::bind_nested(value, f.generation);
        if let Some(command) = more {
            value["next_args"] = json!(command)
        }
    } else {
        println!("{}", offer.map_or(&view.record.title, |link| &link.title));
        connection_rows(
            page,
            *direction,
            usize::MAX,
            &Followup {
                workspace: None,
                key: &view.record.navigation.record_key,
                ..*f
            },
        );
        if offer.is_some() && !has_connections(page) {
            line(2, "No matching spells.");
        }
        if let Some(command) = more {
            println!("More options  {}", shell_command(&command))
        }
    }
    Ok(page)
}
