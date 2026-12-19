// Generated from views/ by `coil views`. Don't edit this file: change the template that a comment names instead.

#![allow(unused)]

use coil::prelude::*;
use crate::page::*;
use crate::models::link::*;

// views/accounts/login.coil.html:1
pub fn accounts_login(page: &Page, form: &Form) -> Html {
    let mut out = Html::new();
    // views/accounts/login.coil.html:3
    out.push_raw("<h1>Log in</h1>\n<form class=\"stack\" method=\"post\" action=\"/login\">\n");
    // views/accounts/login.coil.html:5
    out.push_raw("<input type=\"hidden\" name=\"_token\" value=\"");
    // views/accounts/login.coil.html:5
    out.push_text(&format!("{}", page.csrf));
    // views/accounts/login.coil.html:5
    out.push_raw("\">");
    // views/accounts/login.coil.html:5
    out.push_raw("\n<div><label for=\"email\">Email</label><input id=\"email\" name=\"email\" type=\"email\" autocomplete=\"email\" required value=\"");
    // views/accounts/login.coil.html:6
    out.push_text(&format!("{}", form.old("email")));
    // views/accounts/login.coil.html:6
    out.push_raw("\">\n");
    // views/accounts/login.coil.html:7
    out.push_html(&partials_wrong(form, "email"));
    // views/accounts/login.coil.html:7
    out.push_raw("</div>\n<div><label for=\"password\">Password</label><input id=\"password\" name=\"password\" type=\"password\" autocomplete=\"current-password\" required>\n");
    // views/accounts/login.coil.html:9
    out.push_html(&partials_wrong(form, "password"));
    // views/accounts/login.coil.html:9
    out.push_raw("</div>\n<div class=\"actions\"><button class=\"button\">Log in</button><a href=\"/register\">Register</a></div>\n</form>\n");
    // views/accounts/login.coil.html:2
    layouts_app(page, &out)
}

// views/accounts/register.coil.html:1
pub fn accounts_register(page: &Page, form: &Form) -> Html {
    let mut out = Html::new();
    // views/accounts/register.coil.html:3
    out.push_raw("<h1>Register</h1>\n<form class=\"stack\" method=\"post\" action=\"/register\">\n");
    // views/accounts/register.coil.html:5
    out.push_raw("<input type=\"hidden\" name=\"_token\" value=\"");
    // views/accounts/register.coil.html:5
    out.push_text(&format!("{}", page.csrf));
    // views/accounts/register.coil.html:5
    out.push_raw("\">");
    // views/accounts/register.coil.html:5
    out.push_raw("\n<div><label for=\"name\">Name</label><input id=\"name\" name=\"name\" autocomplete=\"name\" maxlength=\"200\" required value=\"");
    // views/accounts/register.coil.html:6
    out.push_text(&format!("{}", form.old("name")));
    // views/accounts/register.coil.html:6
    out.push_raw("\">\n");
    // views/accounts/register.coil.html:7
    out.push_html(&partials_wrong(form, "name"));
    // views/accounts/register.coil.html:7
    out.push_raw("</div>\n<div><label for=\"email\">Email</label><input id=\"email\" name=\"email\" type=\"email\" autocomplete=\"email\" maxlength=\"254\" required value=\"");
    // views/accounts/register.coil.html:8
    out.push_text(&format!("{}", form.old("email")));
    // views/accounts/register.coil.html:8
    out.push_raw("\">\n");
    // views/accounts/register.coil.html:9
    out.push_html(&partials_wrong(form, "email"));
    // views/accounts/register.coil.html:9
    out.push_raw("</div>\n<div><label for=\"password\">Password</label><input id=\"password\" name=\"password\" type=\"password\" autocomplete=\"new-password\" minlength=\"10\" required>\n<p class=\"hint\">At least 10 characters.</p>\n");
    // views/accounts/register.coil.html:12
    out.push_html(&partials_wrong(form, "password"));
    // views/accounts/register.coil.html:12
    out.push_raw("</div>\n<div class=\"actions\"><button class=\"button\">Register</button><a href=\"/login\">I have an account</a></div>\n</form>\n");
    // views/accounts/register.coil.html:2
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
    out.push_raw(" | Links</title>\n<link rel=\"stylesheet\" href=\"/css/app.css\">\n</head>\n<body>\n<header class=\"top\">\n<a class=\"name\" href=\"/\">Links</a>\n<nav class=\"actions\">\n");
    // views/layouts/app.coil.html:14
    if page.logged_in {
        // views/layouts/app.coil.html:15
        out.push_raw("<a href=\"/links\">Your links</a>\n<form method=\"post\" action=\"/logout\">");
        // views/layouts/app.coil.html:16
        out.push_raw("<input type=\"hidden\" name=\"_token\" value=\"");
        // views/layouts/app.coil.html:16
        out.push_text(&format!("{}", page.csrf));
        // views/layouts/app.coil.html:16
        out.push_raw("\">");
        // views/layouts/app.coil.html:16
        out.push_raw("<button class=\"link\">Log out</button></form>\n");
    // views/layouts/app.coil.html:17
    } else {
        // views/layouts/app.coil.html:18
        out.push_raw("<a href=\"/login\">Log in</a>\n<a href=\"/register\">Register</a>\n");
    }
    // views/layouts/app.coil.html:21
    out.push_raw("</nav>\n</header>\n");
    // views/layouts/app.coil.html:23
    if page.has_notice() {
        // views/layouts/app.coil.html:24
        out.push_raw("<p class=\"notice\" role=\"status\">");
        // views/layouts/app.coil.html:24
        out.push_text(&format!("{}", page.notice));
        // views/layouts/app.coil.html:24
        out.push_raw("</p>\n");
    }
    // views/layouts/app.coil.html:26
    out.push_raw("<main>\n");
    // views/layouts/app.coil.html:27
    out.push_html(slot);
    // views/layouts/app.coil.html:27
    out.push_raw("\n</main>\n</body>\n</html>\n");
    out
}

// views/links/index.coil.html:1
pub fn links_index(page: &Page, links: &[Link], form: &Form) -> Html {
    let mut out = Html::new();
    // views/links/index.coil.html:3
    out.push_raw("<h1>Your links</h1>\n<form class=\"stack\" method=\"post\" action=\"/links\">\n");
    // views/links/index.coil.html:5
    out.push_raw("<input type=\"hidden\" name=\"_token\" value=\"");
    // views/links/index.coil.html:5
    out.push_text(&format!("{}", page.csrf));
    // views/links/index.coil.html:5
    out.push_raw("\">");
    // views/links/index.coil.html:5
    out.push_raw("\n<div><label for=\"url\">Address</label><input id=\"url\" name=\"url\" type=\"url\" maxlength=\"2000\" required placeholder=\"https://\" value=\"");
    // views/links/index.coil.html:6
    out.push_text(&format!("{}", form.old("url")));
    // views/links/index.coil.html:6
    out.push_raw("\">\n");
    // views/links/index.coil.html:7
    out.push_html(&partials_wrong(form, "url"));
    // views/links/index.coil.html:7
    out.push_raw("</div>\n<div><label for=\"code\">Code</label><input id=\"code\" name=\"code\" minlength=\"3\" maxlength=\"30\" required autocapitalize=\"none\" autocomplete=\"off\" spellcheck=\"false\" value=\"");
    // views/links/index.coil.html:8
    out.push_text(&format!("{}", form.old("code")));
    // views/links/index.coil.html:8
    out.push_raw("\">\n<p class=\"hint\">3 to 30 lowercase letters, digits or hyphens.</p>\n");
    // views/links/index.coil.html:10
    out.push_html(&partials_wrong(form, "code"));
    // views/links/index.coil.html:10
    out.push_raw("</div>\n<div class=\"actions\"><button class=\"button\">Create link</button></div>\n</form>\n<h2>Links</h2>\n");
    // views/links/index.coil.html:14
    if links.is_empty() {
        // views/links/index.coil.html:15
        out.push_raw("<p>You have no links yet.</p>\n");
    // views/links/index.coil.html:16
    } else {
        // views/links/index.coil.html:17
        out.push_raw("<table>\n<thead><tr><th>Code</th><th>Address</th><th class=\"count\">Followed</th><th></th></tr></thead>\n<tbody>\n");
        // views/links/index.coil.html:20
        for link in links {
            // views/links/index.coil.html:21
            out.push_raw("<tr>\n<td><a href=\"/go/");
            // views/links/index.coil.html:22
            out.push_text(&format!("{}", link.code));
            // views/links/index.coil.html:22
            out.push_raw("\">");
            // views/links/index.coil.html:22
            out.push_text(&format!("{}", link.code));
            // views/links/index.coil.html:22
            out.push_raw("</a></td>\n<td class=\"address\">");
            // views/links/index.coil.html:23
            out.push_text(&format!("{}", link.url));
            // views/links/index.coil.html:23
            out.push_raw("</td>\n<td class=\"count\">");
            // views/links/index.coil.html:24
            out.push_text(&format!("{}", link.follows));
            // views/links/index.coil.html:24
            out.push_raw("</td>\n<td><form method=\"post\" action=\"/links/");
            // views/links/index.coil.html:25
            out.push_text(&format!("{}", link.id));
            // views/links/index.coil.html:25
            out.push_raw("/delete\">");
            // views/links/index.coil.html:25
            out.push_raw("<input type=\"hidden\" name=\"_token\" value=\"");
            // views/links/index.coil.html:25
            out.push_text(&format!("{}", page.csrf));
            // views/links/index.coil.html:25
            out.push_raw("\">");
            // views/links/index.coil.html:25
            out.push_raw("<button class=\"link\">Delete</button></form></td>\n</tr>\n");
        }
        // views/links/index.coil.html:28
        out.push_raw("</tbody>\n</table>\n");
    }
    // views/links/index.coil.html:2
    layouts_app(page, &out)
}

// views/pages/home.coil.html:1
pub fn pages_home(page: &Page) -> Html {
    let mut out = Html::new();
    // views/pages/home.coil.html:3
    out.push_raw("<h1>Links is running</h1>\n<p>This page is <code>views/pages/home.coil.html</code>. Edit it while <code>coil serve</code> runs, then reload.</p>\n<h2>Add something to it</h2>\n<ol>\n<li><code>coil make:resource Post</code> writes a model, its pages and a test.</li>\n<li>Add the routes that it prints to <code>src/main.rs</code>.</li>\n<li><code>coil db:start</code> runs a Postgres for this app, and <code>coil migrate</code> creates its tables.</li>\n</ol>\n");
    // views/pages/home.coil.html:2
    layouts_app(page, &out)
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
