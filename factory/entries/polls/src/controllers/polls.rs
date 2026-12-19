use crate::models::{Choice, Poll};
use crate::page::Page;
use crate::views;
use coil::prelude::*;

pub fn index(ctx: &mut Ctx) -> Reply {
    let mut db = ctx.db()?;
    let polls = Poll::query().order_by_desc("id").limit(20).get(&mut db)?;
    Ok(Response::html(views::polls_index(&Page::new(ctx, "Newest polls"), &polls)))
}

pub fn create(ctx: &mut Ctx) -> Reply {
    let form = Form::new(&ctx.request);
    Ok(Response::html(views::polls_create(&Page::new(ctx, "New poll"), &form)))
}

pub fn store(ctx: &mut Ctx) -> Reply {
    let mut form = Form::new(&ctx.request).required("question").max("question", 200).required("options");
    // Postgres can't store this character, and no browser sends it.
    if form.get("question").contains('\0') {
        form.fail("question", "The question has a character that can't be stored.");
    }
    let labels = option_labels(form.get("options"));
    if let Some(problem) = options_problem(&labels) {
        form.fail("options", problem);
    }
    if form.fails() {
        let page = Page::new(ctx, "New poll");
        return Ok(Response::html(views::polls_create(&page, &form)).with_status(422));
    }
    let mut db = ctx.db()?;
    let poll = Poll::create_with_options(&mut db, form.get("question"), &labels)?;
    Ok(Response::redirect(&format!("/polls/{}", poll.id)))
}

pub fn show(ctx: &mut Ctx) -> Reply {
    let mut db = ctx.db()?;
    let poll = find(ctx, &mut db)?;
    let choices = poll.choices(&mut db)?;
    let form = Form::new(&ctx.request);
    show_page(ctx, &mut db, &poll, &choices, &form)
}

pub fn vote(ctx: &mut Ctx) -> Reply {
    let mut db = ctx.db()?;
    let poll = find(ctx, &mut db)?;
    let choices = poll.choices(&mut db)?;
    let mut form = Form::new(&ctx.request);
    let chosen = form.get("option").parse::<i64>().ok();
    match choices.iter().find(|choice| Some(choice.id) == chosen) {
        Some(choice) => {
            poll.vote(&mut db, choice.id, ctx.session.csrf_token())?;
            Ok(Response::redirect(&format!("/polls/{}", poll.id)))
        }
        None => {
            form.fail("option", "Choose one of the options.");
            Ok(show_page(ctx, &mut db, &poll, &choices, &form)?.with_status(422))
        }
    }
}

pub fn results(ctx: &mut Ctx) -> Reply {
    let mut db = ctx.db()?;
    let poll = find(ctx, &mut db)?;
    let choices = poll.choices(&mut db)?;
    let page = Page::new(ctx, &format!("Results: {}", poll.question));
    Ok(Response::html(views::polls_results(&page, &poll, &choices)))
}

fn find(ctx: &Ctx, db: &mut Db) -> Result<Poll, Error> {
    Poll::find(db, ctx.param_id("poll")?)?.ok_or(Error::NotFound)
}

/// The form for a visitor who hasn't voted, and the votes for one who has. The session's token stands for the visitor:
/// every form that posts has to send it, and it stays the same for as long as the session does.
fn show_page(ctx: &Ctx, db: &mut Db, poll: &Poll, choices: &[Choice], form: &Form) -> Reply {
    let voted = poll.has_vote_of(db, ctx.session.csrf_token())?;
    Ok(Response::html(views::polls_show(&Page::new(ctx, &poll.question), poll, choices, voted, form)))
}

/// One option for each line that isn't empty.
pub fn option_labels(text: &str) -> Vec<String> {
    text.lines().map(|line| line.trim()).filter(|line| !line.is_empty()).map(String::from).collect()
}

pub fn options_problem(labels: &[String]) -> Option<&'static str> {
    if labels.len() < 2 || labels.len() > 8 {
        return Some("Write 2 to 8 options, one on each line.");
    }
    if labels.iter().any(|label| label.chars().count() > 100) {
        return Some("An option can have at most 100 characters.");
    }
    if labels.iter().any(|label| label.contains('\0')) {
        return Some("An option has a character that can't be stored.");
    }
    if labels.iter().enumerate().any(|(at, label)| labels.iter().take(at).any(|earlier| earlier == label)) {
        return Some("Two options are the same.");
    }
    None
}
