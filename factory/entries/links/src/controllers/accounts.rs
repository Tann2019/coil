use crate::models::user::User;
use crate::page::{refuse_control, Page};
use crate::views;
use coil::prelude::*;

fn register_page(ctx: &Ctx, form: &Form) -> Response {
    Response::html(views::accounts_register(&Page::new(ctx, "Register"), form))
}

pub fn register(ctx: &mut Ctx) -> Reply {
    Ok(register_page(ctx, &Form::new(&ctx.request)))
}

pub fn store(ctx: &mut Ctx) -> Reply {
    let mut form = Form::new(&ctx.request)
        .required("name")
        .max("name", 200)
        .required("email")
        .email("email")
        .max("email", 254)
        .required("password")
        .min("password", 10);
    refuse_control(&mut form, "name");
    refuse_control(&mut form, "email");
    if form.fails() {
        return Ok(register_page(ctx, &form).with_status(422));
    }
    let email = form.get("email").to_lowercase();
    let password = hash_password(form.get("password"))?;
    let values = [("name", form.get("name").into()), ("email", email.into()), ("password", password.into())];
    let mut db = ctx.db()?;
    let user = match User::create(&mut db, &values) {
        Ok(user) => user,
        Err(error) if error.code == "23505" => {
            form.fail("email", "That email already has an account.");
            return Ok(register_page(ctx, &form).with_status(422));
        }
        Err(error) => return Err(error.into()),
    };
    ctx.session.log_in(user.id)?;
    Ok(ctx.intended("/links"))
}

fn login_page(ctx: &Ctx, form: &Form) -> Response {
    Response::html(views::accounts_login(&Page::new(ctx, "Log in"), form))
}

pub fn login(ctx: &mut Ctx) -> Reply {
    Ok(login_page(ctx, &Form::new(&ctx.request)))
}

pub fn enter(ctx: &mut Ctx) -> Reply {
    let mut form = Form::new(&ctx.request).required("email").required("password");
    refuse_control(&mut form, "email");
    if form.fails() {
        return Ok(login_page(ctx, &form).with_status(422));
    }
    let email = form.get("email").to_lowercase();
    let mut db = ctx.db()?;
    let user = User::query().filter("email", "=", email.into()).first(&mut db)?;
    match user {
        Some(user) if check_password(form.get("password"), &user.password) => {
            ctx.session.log_in(user.id)?;
            Ok(ctx.intended("/links"))
        }
        _ => {
            form.fail("email", "That email and password don't match an account.");
            Ok(login_page(ctx, &form).with_status(422))
        }
    }
}

pub fn logout(ctx: &mut Ctx) -> Reply {
    ctx.session.log_out()?;
    Ok(Response::redirect("/login"))
}
