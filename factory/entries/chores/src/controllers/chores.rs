use crate::models::chore::Chore;
use crate::page::Page;
use crate::views;
use coil::prelude::*;

/// Every chore: those not done first, then the newest first.
fn all(ctx: &Ctx) -> Result<Vec<Chore>, Error> {
    let mut db = ctx.db()?;
    Ok(Chore::query().order_by("done").order_by_desc("id").get(&mut db)?)
}

fn list_page(ctx: &Ctx, form: &Form) -> Reply {
    let chores = all(ctx)?;
    Ok(Response::html(views::chores_index(&Page::new(ctx, "All chores"), form, &chores)))
}

pub fn index(ctx: &mut Ctx) -> Reply {
    list_page(ctx, &Form::new(&ctx.request))
}

pub fn store(ctx: &mut Ctx) -> Reply {
    let mut form = Form::new(&ctx.request).required("title").max("title", 80).max("who", 40);
    for field in ["title", "who"] {
        // Postgres can't store this character, which no keyboard types.
        if form.get(field).contains('\0') {
            form.fail(field, "Remove the character that can't be shown.");
        }
    }
    if form.fails() {
        return Ok(list_page(ctx, &form)?.with_status(422));
    }
    let who = match form.get("who") {
        "" => None,
        who => Some(String::from(who)),
    };
    let mut db = ctx.db()?;
    Chore::create(&mut db, &[("title", form.get("title").into()), ("who", who.into())])?;
    ctx.session.flash("notice", "Chore added.");
    Ok(Response::redirect("/"))
}

pub fn toggle(ctx: &mut Ctx) -> Reply {
    // One statement, so that two people who press the button at once both count.
    let mut sql = Sql::new("UPDATE chores SET done = NOT done WHERE id = ");
    sql.bind(ctx.param_id("chore")?.into());
    change_one(ctx, &sql)
}

pub fn destroy(ctx: &mut Ctx) -> Reply {
    let mut sql = Sql::new("DELETE FROM chores WHERE id = ");
    sql.bind(ctx.param_id("chore")?.into());
    change_one(ctx, &sql)
}

/// Runs a statement that changes the chore of the route, and gives a 404 if there was none.
fn change_one(ctx: &Ctx, sql: &Sql) -> Reply {
    let mut db = ctx.db()?;
    if db.execute(sql)? == 0 {
        return Err(Error::NotFound);
    }
    Ok(Response::redirect("/"))
}

pub fn api_index(ctx: &mut Ctx) -> Reply {
    let chores: Vec<String> = all(ctx)?.iter().map(|chore| chore.to_json()).collect();
    Ok(Response::json(format!("[{}]", chores.join(", "))))
}
