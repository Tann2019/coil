//! Checks templates against each other: names, layouts, and loops of includes.

use super::{Call, Fault, Node, Template, TemplateError, fault};

pub fn check(templates: &[Template]) -> Vec<TemplateError> {
    let mut errors = Vec::new();
    for (index, template) in templates.iter().enumerate() {
        let result = check_name(template, &templates[..index]).and_then(|()| check_calls(template, templates));
        if let Err(fault) = result {
            errors.push(template.source.report(fault));
        }
    }
    if errors.is_empty() {
        for template in templates {
            if let Some(fault) = find_loop(template, templates) {
                errors.push(template.source.report(fault));
            }
        }
    }
    errors
}

fn check_name(template: &Template, before: &[Template]) -> Result<(), Fault> {
    match before.iter().find(|it| it.function == template.function) {
        Some(other) => fault(
            0,
            format!("this and {} would both be the function `{}`", other.source.file, template.function),
            "rename one of them",
        ),
        None => Ok(()),
    }
}

fn check_calls(template: &Template, templates: &[Template]) -> Result<(), Fault> {
    if let Some(call) = &template.layout {
        let layout = find(call, templates)?;
        let has_slot = layout.args.last().is_some_and(|it| it.name == "slot" && it.kind.replace(' ', "") == "&Html");
        if !has_slot {
            return fault(
                call.at,
                format!("{} has no slot for this page's content", layout.source.file),
                "give it `slot: &Html` as its last argument, and print that with `{!! slot !!}`",
            );
        }
    }
    let mut calls = Vec::new();
    collect(&template.nodes, true, &mut calls);
    for (call, _) in calls {
        find(call, templates)?;
    }
    Ok(())
}

fn find<'a, 'b>(call: &Call, templates: &'b [Template<'a>]) -> Result<&'b Template<'a>, Fault> {
    if let Some(found) = templates.iter().find(|it| it.source.name == call.view) {
        return Ok(found);
    }
    let names: Vec<&str> = templates.iter().map(|it| it.source.name.as_str()).collect();
    let hint = match crate::closest(&call.view, &names) {
        Some(name) => format!("did you mean `{}`?", name.replace('/', ".")),
        None => format!("run `coil make:view {}` to add it", call.view.replace('/', ".")),
    };
    fault(call.at, format!("there is no views/{}{}", call.view, super::EXTENSION), hint)
}

/// Every include, and whether it always runs.
fn collect<'a>(nodes: &'a [Node], is_certain: bool, calls: &mut Vec<(&'a Call, bool)>) {
    for node in nodes {
        match node {
            Node::Include(call) => calls.push((call, is_certain)),
            Node::If { branches } => branches.iter().for_each(|it| collect(&it.body, false, calls)),
            Node::Each { body, .. } => collect(body, false, calls),
            _ => {}
        }
    }
}

/// The views that rendering this one always renders.
fn certain<'a>(template: &'a Template) -> Vec<&'a Call> {
    let mut calls = Vec::new();
    collect(&template.nodes, true, &mut calls);
    let includes = calls.into_iter().filter(|it| it.1).map(|it| it.0);
    template.layout.iter().chain(includes).collect()
}

/// A template that always renders itself would overflow the stack, and that would end the server.
fn find_loop(template: &Template, templates: &[Template]) -> Option<Fault> {
    for call in certain(template) {
        let mut reached = vec![call.view.as_str()];
        let mut index = 0;
        while let Some(&name) = reached.get(index) {
            if name == template.source.name {
                return Some(Fault {
                    at: call.at,
                    message: String::from("this view always renders itself again, without end"),
                    hint: String::from("put the `@include` in an `@if` that turns false, or remove it"),
                });
            }
            let next = templates.iter().find(|it| it.source.name == name).map(certain).unwrap_or_default();
            for call in next {
                if !reached.contains(&call.view.as_str()) {
                    reached.push(&call.view);
                }
            }
            index += 1;
        }
    }
    None
}
