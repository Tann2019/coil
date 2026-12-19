use crate::models::sighting::Sighting;
use crate::page::Page;
use crate::views;
use coil::prelude::*;

const KINDS: &[&str] = &["coral", "diamondback", "timber", "garter", "green", "kingsnake"];

fn check(request: &Request) -> Form {
    let mut form = Form::new(request)
        .required("species")
        .one_of("species", KINDS)
        .required("place")
        .max("place", 120)
        .required("seen_on")
        .required("note")
        .max("note", 2000);
    if !form.get("seen_on").is_empty() && !is_date(form.get("seen_on")) {
        form.fail("seen_on", "Pick a date.");
    }
    form
}

/// Whether it looks like 2026-12-19.
fn is_date(text: &str) -> bool {
    let mut count = 0;
    for byte in text.bytes() {
        let is_right = if count == 4 || count == 7 { byte == b'-' } else { byte.is_ascii_digit() };
        if !is_right || count >= 10 {
            return false;
        }
        count += 1;
    }
    count == 10
}

/// The sighting in the route, if the visitor may change it.
fn find_own(ctx: &Ctx, db: &mut Db) -> Result<Sighting, Error> {
    let id = ctx.param_id("sighting")?;
    let it = Sighting::find(db, id)?.ok_or(Error::NotFound)?;
    if it.user_id.is_none() || it.user_id != ctx.user_id() {
        return Err(Error::Forbidden);
    }
    Ok(it)
}

pub fn index(ctx: &mut Ctx) -> Reply {
    let search = String::from(ctx.request.query("place").unwrap_or("").trim());
    if search.len() > 200 {
        return Err(Error::BadRequest(String::from("That search is too long.")));
    }
    let mut db = ctx.db()?;
    let mut query = Sighting::query().order_by_desc("id").limit(50);
    if !search.is_empty() {
        query = query.filter("place", "ILIKE", Value::Text(format!("%{search}%")));
    }
    let sightings = query.get(&mut db)?;
    Ok(Response::html(views::sightings_index(&Page::new(ctx, "Sightings"), &sightings, &search)))
}

pub fn show(ctx: &mut Ctx) -> Reply {
    let mut db = ctx.db()?;
    let it = Sighting::find(&mut db, ctx.param_id("sighting")?)?.ok_or(Error::NotFound)?;
    let can_edit = it.user_id.is_some() && it.user_id == ctx.user_id();
    Ok(Response::html(views::sightings_show(&Page::new(ctx, it.species_name()), &it, can_edit)))
}

fn create_page(ctx: &Ctx, form: &Form) -> Response {
    Response::html(views::sightings_form(&Page::new(ctx, "Log a sighting"), form, "/sightings", "Log sighting"))
}

pub fn create(ctx: &mut Ctx) -> Reply {
    Ok(create_page(ctx, &Form::new(&ctx.request)))
}

pub fn store(ctx: &mut Ctx) -> Reply {
    let form = check(&ctx.request);
    if form.fails() {
        return Ok(create_page(ctx, &form).with_status(422));
    }
    let user_id = ctx.user_id().ok_or(Error::Forbidden)?;
    let name = String::from(ctx.session.get("name").unwrap_or("Someone"));
    let mut db = ctx.db()?;
    let it = Sighting::create(
        &mut db,
        &[
            ("user_id", Value::Int(user_id)),
            ("spotted_by", Value::Text(name)),
            ("species", form.get("species").into()),
            ("place", form.get("place").into()),
            ("seen_on", form.get("seen_on").into()),
            ("note", form.get("note").into()),
        ],
    )?;
    ctx.session.flash("notice", "Sighting logged.");
    Ok(Response::redirect(&format!("/sightings/{}", it.id)))
}

fn edit_page(ctx: &Ctx, form: &Form, id: i64) -> Response {
    let action = format!("/sightings/{id}");
    Response::html(views::sightings_form(&Page::new(ctx, "Edit sighting"), form, &action, "Save changes"))
}

pub fn edit(ctx: &mut Ctx) -> Reply {
    let mut db = ctx.db()?;
    let it = find_own(ctx, &mut db)?;
    let form = Form::new(&ctx.request)
        .fill("species", &it.species)
        .fill("place", &it.place)
        .fill("seen_on", &it.seen_on)
        .fill("note", &it.note);
    Ok(edit_page(ctx, &form, it.id))
}

pub fn update(ctx: &mut Ctx) -> Reply {
    let mut db = ctx.db()?;
    let it = find_own(ctx, &mut db)?;
    let form = check(&ctx.request);
    if form.fails() {
        return Ok(edit_page(ctx, &form, it.id).with_status(422));
    }
    Sighting::update(
        &mut db,
        it.id,
        &[
            ("species", form.get("species").into()),
            ("place", form.get("place").into()),
            ("seen_on", form.get("seen_on").into()),
            ("note", form.get("note").into()),
        ],
    )?;
    ctx.session.flash("notice", "Changes saved.");
    Ok(Response::redirect(&format!("/sightings/{}", it.id)))
}

pub fn delete(ctx: &mut Ctx) -> Reply {
    let mut db = ctx.db()?;
    let it = find_own(ctx, &mut db)?;
    Sighting::delete(&mut db, it.id)?;
    ctx.session.flash("notice", "Sighting deleted.");
    Ok(Response::redirect("/sightings"))
}
