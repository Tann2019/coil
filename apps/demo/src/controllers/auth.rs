use crate::models::user::User;
use crate::page::Page;
use crate::views;
use coil::prelude::*;

pub fn show_login(ctx: &mut Ctx) -> Reply {
    Ok(Response::html(views::auth_login(&Page::new(ctx, "Log in"), &Form::new(&ctx.request))))
}

pub fn show_register(ctx: &mut Ctx) -> Reply {
    Ok(Response::html(views::auth_register(&Page::new(ctx, "Create an account"), &Form::new(&ctx.request))))
}

fn start_session(ctx: &mut Ctx, user: &User, notice: &str) -> Reply {
    let intended = String::from(ctx.session.get("intended").unwrap_or("/sightings"));
    ctx.session.log_in(user.id)?;
    ctx.session.forget("intended");
    ctx.session.put("name", &user.name);
    ctx.session.flash("notice", notice);
    Ok(Response::redirect(&intended))
}

pub fn register(ctx: &mut Ctx) -> Reply {
    let mut form = Form::new(&ctx.request)
        .required("name")
        .max("name", 60)
        .required("email")
        .email("email")
        .max("email", 200)
        .required("password")
        .min("password", 10)
        .max("password", 200);
    if !form.fails() {
        let email = form.get("email").to_lowercase();
        let mut db = ctx.db()?;
        if User::query().filter("email", "=", Value::Text(email.clone())).first(&mut db)?.is_some() {
            form.fail("email", "There is already an account with this email. Log in instead.");
        } else {
            let password = hash_password(&ctx.request.input("password").unwrap_or_default())?;
            let user = User::create(
                &mut db,
                &[("name", form.get("name").into()), ("email", Value::Text(email)), ("password", Value::Text(password))],
            )?;
            return start_session(ctx, &user, "Account created.");
        }
    }
    Ok(Response::html(views::auth_register(&Page::new(ctx, "Create an account"), &form)).with_status(422))
}

pub fn login(ctx: &mut Ctx) -> Reply {
    let mut form = Form::new(&ctx.request).required("email").required("password").max("password", 200);
    if !form.fails() {
        let email = form.get("email").to_lowercase();
        let password = ctx.request.input("password").unwrap_or_default();
        let mut db = ctx.db()?;
        if let Some(user) = User::query().filter("email", "=", Value::Text(email)).first(&mut db)? {
            if check_password(&password, &user.password) {
                return start_session(ctx, &user, "Logged in.");
            }
        } else {
            // Takes about as long as a real check, so that the time doesn't say whether the account exists.
            hash_password(&password)?;
        }
        form.fail("password", "That email and password don't match.");
    }
    Ok(Response::html(views::auth_login(&Page::new(ctx, "Log in"), &form)).with_status(422))
}

pub fn logout(ctx: &mut Ctx) -> Reply {
    ctx.session.log_out()?;
    ctx.session.flash("notice", "Logged out.");
    Ok(Response::redirect("/"))
}
