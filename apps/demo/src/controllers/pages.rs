use crate::models::sighting::Sighting;
use crate::page::Page;
use crate::views;
use coil::prelude::*;

pub fn home(ctx: &mut Ctx) -> Reply {
    let mut db = ctx.db()?;
    let latest = Sighting::query().order_by_desc("id").limit(4).get(&mut db)?;
    Ok(Response::html(views::pages_home(&Page::new(ctx, "Snake sightings"), &latest)))
}

pub fn break_it(ctx: &mut Ctx) -> Reply {
    let text = ctx.request.input("text").unwrap_or_default();
    if text.len() > 8000 {
        return Err(Error::BadRequest(String::from("That attack is too long. Keep it under 2,000 characters.")));
    }
    let mut found = String::new();
    if !text.is_empty() {
        let mut sql = Sql::new("SELECT count(*) AS n FROM sightings WHERE place = ");
        sql.bind(Value::Text(text.clone()));
        let mut db = ctx.db()?;
        found = match db.query(&sql) {
            Ok(rows) => match rows.first() {
                Some(row) => format!("Postgres searched for your exact text and found {} sightings.", row.int("n")?),
                None => String::from("Postgres gave no answer."),
            },
            Err(error) => format!("Postgres refused the value: {}", error.message),
        };
    }
    let escaped = escape(&text);
    Ok(Response::html(views::pages_break_it(&Page::new(ctx, "Try to break it"), &text, &escaped, &found)))
}

pub fn under_the_hood(ctx: &mut Ctx) -> Reply {
    Ok(Response::html(views::pages_under_the_hood(&Page::new(ctx, "Under the hood"), compiler())))
}

#[cfg(feature = "rattle")]
fn compiler() -> &'static str {
    "Rattle"
}

#[cfg(not(feature = "rattle"))]
fn compiler() -> &'static str {
    "rustc, the stand-in for tests"
}
