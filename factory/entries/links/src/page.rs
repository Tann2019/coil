//! What every page's layout needs, and small helpers that templates call.

use coil::prelude::*;

pub struct Page {
    pub title: String,
    pub csrf: String,
    pub notice: String,
    pub logged_in: bool,
}

impl Page {
    pub fn new(ctx: &Ctx, title: &str) -> Page {
        Page {
            title: String::from(title),
            csrf: String::from(ctx.session.csrf_token()),
            notice: String::from(ctx.session.get("notice").unwrap_or("")),
            logged_in: ctx.user_id().is_some(),
        }
    }

    pub fn has_notice(&self) -> bool {
        !self.notice.is_empty()
    }
}

pub fn has_error(form: &Form, field: &str) -> bool {
    form.errors().first(field).is_some()
}

pub fn first_error(form: &Form, field: &str) -> String {
    String::from(form.errors().first(field).unwrap_or(""))
}

/// Control characters have no place on one line of text: Postgres can't store a NUL, and a line break would end a header.
pub fn refuse_control(form: &mut Form, field: &'static str) {
    if form.get(field).chars().any(char::is_control) {
        form.fail(field, "This has a character that can't be used.");
    }
}
