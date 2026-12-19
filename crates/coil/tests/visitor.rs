use coil::prelude::*;
use coil::{App, Visitor};

fn show(ctx: &mut Ctx) -> Reply {
    Ok(Response::text(ctx.session.get("word").unwrap_or("none")))
}

fn save(ctx: &mut Ctx) -> Reply {
    let word = ctx.request.input("word").unwrap_or_default();
    ctx.session.log_in(1)?;
    ctx.session.put("word", &word);
    Ok(Response::redirect("/"))
}

coil::routes! {
    get "/" => show;
    post "/" => save;
}

#[test]
fn keeps_its_session_and_adds_the_token() {
    let mut ash = Visitor::new(App::new(routes()));
    assert_eq!(ash.post("/", &[("word", "one & two")]).status, 303);
    assert_eq!(ash.get("/").body_text(), "one & two");
    // The login changed the token.
    assert_eq!(ash.post("/", &[("word", "three")]).status, 303);
    assert_eq!(ash.get("/").body_text(), "three");
    assert_eq!(ash.send(Request::new(Method::Post, "/")).status, 419);
    assert_eq!(Visitor::new(App::new(routes())).get("/").body_text(), "none");
}
