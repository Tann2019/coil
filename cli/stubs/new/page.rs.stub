//! What every page's layout needs, and small helpers that templates call.

use coil::prelude::*;

pub struct Page {
    pub title: String,
    pub csrf: String,
    pub notice: String,
}

impl Page {
    pub fn new(ctx: &Ctx, title: &str) -> Page {
        Page {
            title: String::from(title),
            csrf: String::from(ctx.session.csrf_token()),
            notice: String::from(ctx.session.get("notice").unwrap_or("")),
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
