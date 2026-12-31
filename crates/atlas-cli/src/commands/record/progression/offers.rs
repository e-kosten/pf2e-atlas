//! Only replay links on the freshly admitted record. The cursor cannot carry
//! a caller-supplied predicate, replacement source, or visit scope.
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
    if !matches!(link.subject, ProgressionSubject::Requirement { .. })
        || link.visit_scope.is_none()
        || link.step.as_ref().and_then(|s| s.spell.as_ref()).is_none()
    {
        return None;
    }
    Some(format!("v1/{}/{}/{side}/{index}", f.generation, f.key))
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
            if let Some(node) = out.as_deref_mut() {
                let parent = if side == 1 && matches!(result, ProgressionResult::Overview(_)) {
                    &mut node["available_through"]
                } else {
                    node
                };
                parent["choices"][index]["open_args"] = json!(command);
            } else {
                line(2, &link.title);
                for note in &link.qualifications {
                    line(4, note)
                }
                line(4, &shell_command(&command));
            }
        }
    }
}

pub(super) fn follow(
    service: &AtlasAppService,
    view: &ProgressionView,
    options: &ProgressionOptions,
    f: &Followup<'_>,
    token: &str,
) -> Result<ExitCode, String> {
    let invalid = || {
        report_app_error(
            AppError::new(
                AppErrorCode::InvalidRequest,
                "Use a current spell visit from this record’s overview.",
            ),
            f.json,
        )
    };
    if token.len() > 512 || options.direction != Direction::Overview {
        return invalid();
    }
    let (base, hop) = if token.starts_with("v2/")
        && let Some((base, member)) = token.split_once('#')
    {
        (base, Some(member))
    } else {
        (token, None)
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
    let nested;
    let mut link = link;
    if let ProgressionSubject::Choice { key } = &link.subject {
        if options.spell_name.is_some()
            || options.spell_rank.is_some()
            || options.spell_trait.is_some()
            || options.spell_rarity.is_some()
        {
            return invalid();
        }
        if let Some(member) = hop {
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
            let mut onward=entry.facts.iter().filter(|l|matches!(&l.subject,ProgressionSubject::Choice{key} if atlas_record::progression::decisions::spell_source(f.key,key)));
            let (Some(next), None) = (onward.next(), onward.next()) else {
                return invalid();
            };
            nested = next.clone();
            link = &nested;
        }
    }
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
        if hop.is_some() || !token.starts_with("v2/") || !entry.facts.iter().any(|l|matches!(&l.subject,ProgressionSubject::Choice{key} if atlas_record::progression::decisions::spell_source(f.key,key))){return None}
        let mut command = args(f, &format!("{token}#{}", entry.navigation.record_key))?;
        command.extend(["--".into(), f.key.into()]);
        Some(command)
    };
    if f.json {
        let mut value = json!(response);
        value["offer"] = json!(link);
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
