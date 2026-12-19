// Generated from views/ by `coil views`. Don't edit this file: change the template that a comment names instead.

#![allow(unused)]

use coil::prelude::*;
use crate::page::*;
use crate::models::chore::*;

// views/chores/index.coil.html:1
pub fn chores_index(page: &Page, form: &Form, chores: &[Chore]) -> Html {
    let mut out = Html::new();
    // views/chores/index.coil.html:3
    out.push_raw("<h1>Chores</h1>\n<form class=\"stack\" method=\"post\" action=\"/chores\">\n");
    // views/chores/index.coil.html:5
    out.push_raw("<input type=\"hidden\" name=\"_token\" value=\"");
    // views/chores/index.coil.html:5
    out.push_text(&format!("{}", page.csrf));
    // views/chores/index.coil.html:5
    out.push_raw("\">");
    // views/chores/index.coil.html:5
    out.push_raw("\n<div><label for=\"title\">Title</label><input id=\"title\" name=\"title\" autocomplete=\"off\" value=\"");
    // views/chores/index.coil.html:6
    out.push_text(&format!("{}", form.old("title")));
    // views/chores/index.coil.html:6
    out.push_raw("\">\n");
    // views/chores/index.coil.html:7
    out.push_html(&partials_wrong(form, "title"));
    // views/chores/index.coil.html:7
    out.push_raw("</div>\n<div><label for=\"who\">Who is it for? (optional)</label><input id=\"who\" name=\"who\" autocomplete=\"off\" value=\"");
    // views/chores/index.coil.html:8
    out.push_text(&format!("{}", form.old("who")));
    // views/chores/index.coil.html:8
    out.push_raw("\">\n");
    // views/chores/index.coil.html:9
    out.push_html(&partials_wrong(form, "who"));
    // views/chores/index.coil.html:9
    out.push_raw("</div>\n<div class=\"actions\"><button class=\"button\">Add chore</button></div>\n</form>\n<h2>The list</h2>\n");
    // views/chores/index.coil.html:13
    if chores.is_empty() {
        // views/chores/index.coil.html:14
        out.push_raw("<p>There are no chores yet.</p>\n");
    // views/chores/index.coil.html:15
    } else {
        // views/chores/index.coil.html:16
        out.push_raw("<ul class=\"list\">\n");
        // views/chores/index.coil.html:17
        for chore in chores {
            // views/chores/index.coil.html:18
            out.push_raw("<li class=\"chore\">\n<div>\n<span id=\"chore-");
            // views/chores/index.coil.html:20
            out.push_text(&format!("{}", chore.id));
            // views/chores/index.coil.html:20
            out.push_raw("\" class=\"");
            // views/chores/index.coil.html:20
            if chore.done {
                // views/chores/index.coil.html:20
                out.push_raw(" done ");
            }
            // views/chores/index.coil.html:20
            out.push_raw("\">");
            // views/chores/index.coil.html:20
            out.push_text(&format!("{}", chore.title));
            // views/chores/index.coil.html:20
            out.push_raw("</span>\n<p class=\"about\">");
            // views/chores/index.coil.html:21
            if !chore.for_whom().is_empty() {
                // views/chores/index.coil.html:21
                out.push_raw("For ");
                // views/chores/index.coil.html:21
                out.push_text(&format!("{}", chore.for_whom()));
                // views/chores/index.coil.html:21
                out.push_raw(" &middot; ");
            }
            // views/chores/index.coil.html:21
            out.push_raw("\n");
            // views/chores/index.coil.html:22
            if chore.done {
                // views/chores/index.coil.html:22
                out.push_raw("Done ");
            // views/chores/index.coil.html:22
            } else {
                // views/chores/index.coil.html:22
                out.push_raw(" Not done ");
            }
            // views/chores/index.coil.html:22
            out.push_raw("</p>\n</div>\n<div class=\"actions\">\n<form method=\"post\" action=\"/chores/");
            // views/chores/index.coil.html:25
            out.push_text(&format!("{}", chore.id));
            // views/chores/index.coil.html:25
            out.push_raw("/toggle\">");
            // views/chores/index.coil.html:25
            out.push_raw("<input type=\"hidden\" name=\"_token\" value=\"");
            // views/chores/index.coil.html:25
            out.push_text(&format!("{}", page.csrf));
            // views/chores/index.coil.html:25
            out.push_raw("\">");
            // views/chores/index.coil.html:25
            out.push_raw("<button class=\"link calm\" aria-describedby=\"chore-");
            // views/chores/index.coil.html:25
            out.push_text(&format!("{}", chore.id));
            // views/chores/index.coil.html:25
            out.push_raw("\">");
            // views/chores/index.coil.html:25
            if chore.done {
                // views/chores/index.coil.html:25
                out.push_raw("Mark not done ");
            // views/chores/index.coil.html:25
            } else {
                // views/chores/index.coil.html:25
                out.push_raw(" Mark done ");
            }
            // views/chores/index.coil.html:25
            out.push_raw("</button></form>\n<form method=\"post\" action=\"/chores/");
            // views/chores/index.coil.html:26
            out.push_text(&format!("{}", chore.id));
            // views/chores/index.coil.html:26
            out.push_raw("/delete\">");
            // views/chores/index.coil.html:26
            out.push_raw("<input type=\"hidden\" name=\"_token\" value=\"");
            // views/chores/index.coil.html:26
            out.push_text(&format!("{}", page.csrf));
            // views/chores/index.coil.html:26
            out.push_raw("\">");
            // views/chores/index.coil.html:26
            out.push_raw("<button class=\"link\" aria-describedby=\"chore-");
            // views/chores/index.coil.html:26
            out.push_text(&format!("{}", chore.id));
            // views/chores/index.coil.html:26
            out.push_raw("\">Delete</button></form>\n</div>\n</li>\n");
        }
        // views/chores/index.coil.html:30
        out.push_raw("</ul>\n");
    }
    // views/chores/index.coil.html:2
    layouts_app(page, &out)
}

// views/layouts/app.coil.html:1
pub fn layouts_app(page: &Page, slot: &Html) -> Html {
    let mut out = Html::new();
    // views/layouts/app.coil.html:2
    out.push_raw("<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>");
    // views/layouts/app.coil.html:7
    out.push_text(&format!("{}", page.title));
    // views/layouts/app.coil.html:7
    out.push_raw(" | Chores</title>\n<link rel=\"stylesheet\" href=\"/css/app.css\">\n</head>\n<body>\n<header><a class=\"name\" href=\"/\">Chores</a></header>\n");
    // views/layouts/app.coil.html:12
    if page.has_notice() {
        // views/layouts/app.coil.html:13
        out.push_raw("<p class=\"notice\" role=\"status\">");
        // views/layouts/app.coil.html:13
        out.push_text(&format!("{}", page.notice));
        // views/layouts/app.coil.html:13
        out.push_raw("</p>\n");
    }
    // views/layouts/app.coil.html:15
    out.push_raw("<main>\n");
    // views/layouts/app.coil.html:16
    out.push_html(slot);
    // views/layouts/app.coil.html:16
    out.push_raw("\n</main>\n</body>\n</html>\n");
    out
}

// views/partials/wrong.coil.html:1
pub fn partials_wrong(form: &Form, field: &str) -> Html {
    let mut out = Html::new();
    // views/partials/wrong.coil.html:2
    if has_error(form, field) {
        // views/partials/wrong.coil.html:3
        out.push_raw("<p class=\"wrong\">");
        // views/partials/wrong.coil.html:3
        out.push_text(&format!("{}", first_error(form, field)));
        // views/partials/wrong.coil.html:3
        out.push_raw("</p>\n");
    }
    out
}
