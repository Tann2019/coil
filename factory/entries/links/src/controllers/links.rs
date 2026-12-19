use crate::models::link::Link;
use crate::page::{refuse_control, Page};
use crate::views;
use coil::prelude::*;

fn user_id(ctx: &Ctx) -> Result<i64, Error> {
    ctx.user_id().ok_or(Error::Forbidden)
}

/// The person's own links, newest first, under the form for a new one.
fn list(ctx: &Ctx, form: &Form) -> Reply {
    let mut db = ctx.db()?;
    let links = Link::query().filter("user_id", "=", user_id(ctx)?.into()).order_by_desc("id").get(&mut db)?;
    Ok(Response::html(views::links_index(&Page::new(ctx, "Your links"), &links, form)))
}

pub fn index(ctx: &mut Ctx) -> Reply {
    list(ctx, &Form::new(&ctx.request))
}

fn is_code(text: &str) -> bool {
    (3..=30).contains(&text.len())
        && text.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn is_web_address(text: &str) -> bool {
    text.starts_with("http://") || text.starts_with("https://")
}

pub fn store(ctx: &mut Ctx) -> Reply {
    let mut form = Form::new(&ctx.request).required("url").max("url", 2_000).required("code");
    if !form.get("url").is_empty() && !is_web_address(form.get("url")) {
        form.fail("url", "The address has to start with http:// or https://.");
    }
    refuse_control(&mut form, "url");
    if !form.get("code").is_empty() && !is_code(form.get("code")) {
        form.fail("code", "The code needs 3 to 30 characters: lowercase letters, digits or hyphens.");
    }
    if form.fails() {
        return Ok(list(ctx, &form)?.with_status(422));
    }
    let values = [
        ("user_id", user_id(ctx)?.into()),
        ("url", form.get("url").into()),
        ("code", form.get("code").into()),
    ];
    let mut db = ctx.db()?;
    match Link::create(&mut db, &values) {
        Ok(_) => {
            ctx.session.flash("notice", "Link created.");
            Ok(Response::redirect("/links"))
        }
        Err(error) if error.code == "23505" => {
            drop(db);
            form.fail("code", "That code is taken.");
            Ok(list(ctx, &form)?.with_status(422))
        }
        Err(error) => Err(error.into()),
    }
}

pub fn destroy(ctx: &mut Ctx) -> Reply {
    let id = ctx.param_id("link")?;
    let mut sql = Sql::new("DELETE FROM links WHERE id = ");
    sql.bind(id.into());
    sql.push(" AND user_id = ");
    sql.bind(user_id(ctx)?.into());
    let mut db = ctx.db()?;
    if db.execute(&sql)? == 0 {
        return Err(Error::NotFound);
    }
    ctx.session.flash("notice", "Link deleted.");
    Ok(Response::redirect("/links"))
}

/// Counts in the database, in the statement that finds the address, so that no count is lost.
pub fn follow(ctx: &mut Ctx) -> Reply {
    let code = ctx.request.param("code").filter(|code| is_code(code)).ok_or(Error::NotFound)?;
    let mut sql = Sql::new("UPDATE links SET follows = follows + 1 WHERE code = ");
    sql.bind(code.into());
    sql.push(" RETURNING url");
    let mut db = ctx.db()?;
    let rows = db.query(&sql)?;
    let row = rows.first().ok_or(Error::NotFound)?;
    Ok(Response::redirect(&row.text("url")?))
}
