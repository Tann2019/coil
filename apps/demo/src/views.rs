// Generated from views/ by `coil views`. Don't edit this file: change the template that a comment names instead.

#![allow(unused)]

use coil::prelude::*;
use crate::page::*;
use crate::models::sighting::*;

// views/auth/login.coil.html:1
pub fn auth_login(page: &Page, form: &Form) -> Html {
    let mut out = Html::new();
    // views/auth/login.coil.html:3
    out.push_raw("<main id=\"main\" class=\"wrap\">\n<div class=\"top\"><h1>Log in</h1></div>\n<form class=\"stack\" method=\"post\" action=\"/login\">\n");
    // views/auth/login.coil.html:6
    out.push_raw("<input type=\"hidden\" name=\"_token\" value=\"");
    // views/auth/login.coil.html:6
    out.push_text(&format!("{}", page.csrf));
    // views/auth/login.coil.html:6
    out.push_raw("\">");
    // views/auth/login.coil.html:6
    out.push_raw("\n<div><label for=\"email\">Email</label><input id=\"email\" name=\"email\" type=\"email\" autocomplete=\"email\" value=\"");
    // views/auth/login.coil.html:7
    out.push_text(&format!("{}", form.old("email")));
    // views/auth/login.coil.html:7
    out.push_raw("\">\n");
    // views/auth/login.coil.html:8
    out.push_html(&partials_wrong(form, "email"));
    // views/auth/login.coil.html:8
    out.push_raw("</div>\n<div><label for=\"password\">Password</label><input id=\"password\" name=\"password\" type=\"password\" autocomplete=\"current-password\">\n");
    // views/auth/login.coil.html:10
    out.push_html(&partials_wrong(form, "password"));
    // views/auth/login.coil.html:10
    out.push_raw("</div>\n<div class=\"actions\"><button class=\"button\">Log in</button><a href=\"/register\">Create an account</a></div>\n</form>\n</main>\n");
    // views/auth/login.coil.html:2
    layouts_app(page, &out)
}

// views/auth/register.coil.html:1
pub fn auth_register(page: &Page, form: &Form) -> Html {
    let mut out = Html::new();
    // views/auth/register.coil.html:3
    out.push_raw("<main id=\"main\" class=\"wrap\">\n<div class=\"top\"><h1>Create an account</h1></div>\n<form class=\"stack\" method=\"post\" action=\"/register\">\n");
    // views/auth/register.coil.html:6
    out.push_raw("<input type=\"hidden\" name=\"_token\" value=\"");
    // views/auth/register.coil.html:6
    out.push_text(&format!("{}", page.csrf));
    // views/auth/register.coil.html:6
    out.push_raw("\">");
    // views/auth/register.coil.html:6
    out.push_raw("\n<div><label for=\"name\">Name</label><input id=\"name\" name=\"name\" autocomplete=\"name\" maxlength=\"60\" value=\"");
    // views/auth/register.coil.html:7
    out.push_text(&format!("{}", form.old("name")));
    // views/auth/register.coil.html:7
    out.push_raw("\">\n");
    // views/auth/register.coil.html:8
    out.push_html(&partials_wrong(form, "name"));
    // views/auth/register.coil.html:8
    out.push_raw("</div>\n<div><label for=\"email\">Email</label><input id=\"email\" name=\"email\" type=\"email\" autocomplete=\"email\" value=\"");
    // views/auth/register.coil.html:9
    out.push_text(&format!("{}", form.old("email")));
    // views/auth/register.coil.html:9
    out.push_raw("\">\n");
    // views/auth/register.coil.html:10
    out.push_html(&partials_wrong(form, "email"));
    // views/auth/register.coil.html:10
    out.push_raw("</div>\n<div><label for=\"password\">Password</label><input id=\"password\" name=\"password\" type=\"password\" autocomplete=\"new-password\">\n<p class=\"hint\">At least 10 characters. This is a demo, so don't reuse a real one.</p>\n");
    // views/auth/register.coil.html:13
    out.push_html(&partials_wrong(form, "password"));
    // views/auth/register.coil.html:13
    out.push_raw("</div>\n<div class=\"actions\"><button class=\"button\">Create account</button><a href=\"/login\">Log in instead</a></div>\n</form>\n</main>\n");
    // views/auth/register.coil.html:2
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
    out.push_raw(" | Den</title>\n<link rel=\"stylesheet\" href=\"/css/app.css\">\n<link rel=\"icon\" href=\"/patterns/coral.svg\" type=\"image/svg+xml\">\n</head>\n<body>\n<a class=\"skip\" href=\"#main\">Skip to content</a>\n<header class=\"bar\">\n<nav class=\"wrap\" aria-label=\"Main\">\n<a class=\"name\" href=\"/\">Den</a>\n<a href=\"/sightings\">Sightings</a>\n<a href=\"/break-it\">Try to break it</a>\n<a href=\"/under-the-hood\">Under the hood</a>\n");
    // views/layouts/app.coil.html:19
    if page.is_logged_in() {
        // views/layouts/app.coil.html:20
        out.push_raw("<form method=\"post\" action=\"/logout\">");
        // views/layouts/app.coil.html:20
        out.push_raw("<input type=\"hidden\" name=\"_token\" value=\"");
        // views/layouts/app.coil.html:20
        out.push_text(&format!("{}", page.csrf));
        // views/layouts/app.coil.html:20
        out.push_raw("\">");
        // views/layouts/app.coil.html:20
        out.push_raw("<button class=\"link\">Log out ");
        // views/layouts/app.coil.html:20
        out.push_text(&format!("{}", page.user_name));
        // views/layouts/app.coil.html:20
        out.push_raw("</button></form>\n");
    // views/layouts/app.coil.html:21
    } else {
        // views/layouts/app.coil.html:22
        out.push_raw("<a href=\"/login\">Log in</a>\n");
    }
    // views/layouts/app.coil.html:24
    out.push_raw("</nav>\n</header>\n");
    // views/layouts/app.coil.html:26
    if page.has_notice() {
        // views/layouts/app.coil.html:27
        out.push_raw("<div class=\"notice\" role=\"status\"><div class=\"wrap\">");
        // views/layouts/app.coil.html:27
        out.push_text(&format!("{}", page.notice));
        // views/layouts/app.coil.html:27
        out.push_raw("</div></div>\n");
    }
    // views/layouts/app.coil.html:29
    out.push_html(slot);
    // views/layouts/app.coil.html:29
    out.push_raw("\n<footer><div class=\"wrap\">Den is a demo app for Coil, a web framework written in Rattle. The sightings are made up.</div></footer>\n</body>\n</html>\n");
    out
}

// views/pages/break_it.coil.html:1
pub fn pages_break_it(page: &Page, text: &str, escaped: &str, found: &str) -> Html {
    let mut out = Html::new();
    // views/pages/break_it.coil.html:3
    out.push_raw("<main id=\"main\" class=\"wrap\">\n<div class=\"top\"><h1>Try to break it</h1></div>\n<p>Type an attack. It gets printed on this page and sent to the database as a search, the two places where this sort of text does harm.</p>\n<form class=\"stack section\" method=\"post\" action=\"/break-it\">\n");
    // views/pages/break_it.coil.html:7
    out.push_raw("<input type=\"hidden\" name=\"_token\" value=\"");
    // views/pages/break_it.coil.html:7
    out.push_text(&format!("{}", page.csrf));
    // views/pages/break_it.coil.html:7
    out.push_raw("\">");
    // views/pages/break_it.coil.html:7
    out.push_raw("\n<div><label for=\"text\">Your attack</label><textarea id=\"text\" name=\"text\" maxlength=\"2000\">");
    // views/pages/break_it.coil.html:8
    out.push_text(&format!("{}", text));
    // views/pages/break_it.coil.html:8
    out.push_raw("</textarea></div>\n<div class=\"actions\"><button class=\"button\">Send attack</button></div>\n</form>\n");
    // views/pages/break_it.coil.html:11
    if !text.is_empty() {
        // views/pages/break_it.coil.html:12
        out.push_raw("<section class=\"section\" aria-live=\"polite\">\n<h2>On the page</h2>\n<p>What a visitor sees:</p>\n<pre>");
        // views/pages/break_it.coil.html:15
        out.push_text(&format!("{}", text));
        // views/pages/break_it.coil.html:15
        out.push_raw("</pre>\n<p>What was sent to the browser:</p>\n<pre>");
        // views/pages/break_it.coil.html:17
        out.push_text(&format!("{}", escaped));
        // views/pages/break_it.coil.html:17
        out.push_raw("</pre>\n<h2>In the database</h2>\n<p>");
        // views/pages/break_it.coil.html:19
        out.push_text(&format!("{}", found));
        // views/pages/break_it.coil.html:19
        out.push_raw("</p>\n<pre>SELECT count(*) FROM sightings WHERE place = $1</pre>\n<p>Your text travelled separately, as the value of $1. A query's text can only be built from pieces that were in the source code.</p>\n</section>\n");
    }
    // views/pages/break_it.coil.html:24
    out.push_raw("</main>\n");
    // views/pages/break_it.coil.html:2
    layouts_app(page, &out)
}

// views/pages/home.coil.html:1
pub fn pages_home(page: &Page, latest: &[Sighting]) -> Html {
    let mut out = Html::new();
    // views/pages/home.coil.html:3
    out.push_raw("<section class=\"hero\">\n<div class=\"wrap\">\n<h1>Seen a snake? Write it down.</h1>\n<p>Den is a shared log of snake sightings. Every entry wears the pattern of the snake that was seen.</p>\n<div class=\"actions\"><a class=\"button\" href=\"/sightings/create\">Log a sighting</a><a href=\"/sightings\">Read the log</a></div>\n</div>\n<svg viewBox=\"0 0 1440 330\" role=\"img\" aria-label=\"A coral snake crossing the page\">\n<g class=\"slither\">\n<path class=\"body\" stroke=\"#16182b\" d=\"M-60 215C90 90 230 90 370 190S640 320 790 215S1060 90 1270 148L1335 166\"/>\n<path class=\"bands\" stroke=\"#f4c534\" stroke-dasharray=\"64 66\" d=\"M-60 215C90 90 230 90 370 190S640 320 790 215S1060 90 1270 148\"/>\n<path class=\"bands\" stroke=\"#c9302c\" stroke-dasharray=\"44 86\" stroke-dashoffset=\"-10\" d=\"M-60 215C90 90 230 90 370 190S640 320 790 215S1060 90 1270 148\"/>\n<circle cx=\"1332\" cy=\"156\" r=\"4.5\" fill=\"#fff\"/>\n<path d=\"M1357 172l26 7m0 0 14-5m-14 5 10 10\" stroke=\"#c9302c\" stroke-width=\"3\" fill=\"none\" stroke-linecap=\"round\"/>\n</g>\n</svg>\n</section>\n<main id=\"main\" class=\"wrap\">\n<div class=\"top\"><h2>Latest sightings</h2><a href=\"/sightings\">See all of them</a></div>\n");
    // views/pages/home.coil.html:21
    if latest.is_empty() {
        // views/pages/home.coil.html:22
        out.push_raw("<div class=\"empty\"><p>Nobody has logged a snake yet.</p><a class=\"button\" href=\"/sightings/create\">Log a sighting</a></div>\n");
    // views/pages/home.coil.html:23
    } else {
        // views/pages/home.coil.html:24
        out.push_html(&partials_sightings(latest));
        // views/pages/home.coil.html:24
        out.push_raw("\n");
    }
    // views/pages/home.coil.html:26
    out.push_raw("</main>\n");
    // views/pages/home.coil.html:2
    layouts_app(page, &out)
}

// views/pages/under_the_hood.coil.html:1
pub fn pages_under_the_hood(page: &Page, compiler: &str) -> Html {
    let mut out = Html::new();
    // views/pages/under_the_hood.coil.html:3
    out.push_raw("<main id=\"main\" class=\"wrap\">\n<div class=\"top\"><h1>Under the hood</h1></div>\n<p>Den runs on Coil, a web framework for Rattle. Four small functions make the decisions that its safety rests on. Each has a contract: a statement about every possible input. Rattle's prover has checked all four.</p>\n<p>This copy was built with ");
    // views/pages/under_the_hood.coil.html:6
    out.push_text(&format!("{}", compiler));
    // views/pages/under_the_hood.coil.html:6
    out.push_raw(".</p>\n<section class=\"section\">\n<h2>One of the four contracts</h2>\n<pre>pub fn escape_bytes(text: &amp;[u8]) -> Vec&lt;u8>\n    ensures exact { result ≡ specs.escaped text.now }\n    ensures inert { specs.all_inert result ≡ true }</pre>\n<p>The first line says which characters are replaced, and by what. The second says that the result never has an angle bracket or a quote mark, which keeps text from becoming markup between tags and inside quoted attributes.</p>\n</section>\n<section class=\"section\">\n<h2>What has a contract</h2>\n<div class=\"scroll\"><table>\n<thead><tr><th>Decision</th><th>Promise</th><th>Contract</th></tr></thead>\n<tbody>\n<tr><td>Escaping text</td><td>Escaped text has no angle bracket or quote mark</td><td class=\"yes\">Yes</td></tr>\n<tr><td>Sending headers</td><td>A value that passes has no line break and no NUL</td><td class=\"yes\">Yes</td></tr>\n<tr><td>Serving files</td><td>A path that passes has no .., backslash or NUL</td><td class=\"yes\">Yes</td></tr>\n<tr><td>Changing data</td><td>A request that changes state gets through only with a matching token, or on an exempt route</td><td class=\"yes\">Yes</td></tr>\n<tr><td>Logging in and hashing</td><td>Checked with tests only</td><td class=\"no\">No</td></tr>\n<tr><td>Talking to Postgres</td><td>Checked with tests only</td><td class=\"no\">No</td></tr>\n<tr><td>This app's own rules</td><td>Checked with tests only</td><td class=\"no\">No</td></tr>\n</tbody>\n</table></div>\n<p>Each promise is about one function. The code that calls it has tests and no proof: it finds the token, joins the path to the folder, and decides where text may go in a template.</p>\n</section>\n<section class=\"section\">\n<h2>What the prover caught</h2>\n<p>We broke those four functions in eight ways. Our unit tests noticed two. The prover refused all eight, in about two seconds each, and accepted a ninth change that was harmless.</p>\n<div class=\"scroll\"><table>\n<thead><tr><th>Sabotage</th><th>Unit tests</th><th>Prover</th></tr></thead>\n<tbody>\n<tr><td>The single quote isn't escaped</td><td class=\"yes\">Caught</td><td class=\"yes\">Refused</td></tr>\n<tr><td>An angle bracket is escaped only in the first 4 KB</td><td class=\"no\">Missed</td><td class=\"yes\">Refused</td></tr>\n<tr><td>Text of exactly 1,337 bytes isn't escaped</td><td class=\"no\">Missed</td><td class=\"yes\">Refused</td></tr>\n<tr><td>A bare line feed gets into a header</td><td class=\"no\">Missed</td><td class=\"yes\">Refused</td></tr>\n<tr><td>Two dots pass if an earlier folder had a dot</td><td class=\"no\">Missed</td><td class=\"yes\">Refused</td></tr>\n<tr><td>A change to data needs no token</td><td class=\"yes\">Caught</td><td class=\"yes\">Refused</td></tr>\n<tr><td>Routes that need no token are closed</td><td class=\"no\">Missed</td><td class=\"yes\">Refused</td></tr>\n<tr><td>An empty path hangs the server</td><td class=\"no\">Missed</td><td class=\"yes\">Refused</td></tr>\n</tbody>\n</table></div>\n</section>\n<section class=\"section\">\n<h2>What is proved about the rest</h2>\n<p>A build with coil build --prove also shows that the whole program is memory safe, threads and all. For ordinary code that took almost no work by hand. It doesn't show that a page is right, only that no input makes the program read or write memory that it shouldn't.</p>\n</section>\n</main>\n");
    // views/pages/under_the_hood.coil.html:2
    layouts_app(page, &out)
}

// views/partials/sightings.coil.html:1
pub fn partials_sightings(sightings: &[Sighting]) -> Html {
    let mut out = Html::new();
    // views/partials/sightings.coil.html:2
    out.push_raw("<ul class=\"log\">\n");
    // views/partials/sightings.coil.html:3
    for it in sightings {
        // views/partials/sightings.coil.html:4
        out.push_raw("<li>\n<span class=\"skin ");
        // views/partials/sightings.coil.html:5
        out.push_text(&format!("{}", it.species));
        // views/partials/sightings.coil.html:5
        out.push_raw("\"></span>\n<div>\n<h3><a href=\"/sightings/");
        // views/partials/sightings.coil.html:7
        out.push_text(&format!("{}", it.id));
        // views/partials/sightings.coil.html:7
        out.push_raw("\">");
        // views/partials/sightings.coil.html:7
        out.push_text(&format!("{}", it.species_name()));
        // views/partials/sightings.coil.html:7
        out.push_raw("</a></h3>\n<p class=\"where\">");
        // views/partials/sightings.coil.html:8
        out.push_text(&format!("{}", it.place));
        // views/partials/sightings.coil.html:8
        out.push_raw(", ");
        // views/partials/sightings.coil.html:8
        out.push_text(&format!("{}", it.seen_on));
        // views/partials/sightings.coil.html:8
        out.push_raw("</p>\n");
        // views/partials/sightings.coil.html:9
        if it.is_venomous() {
            // views/partials/sightings.coil.html:10
            out.push_raw("<p class=\"venomous\">Venomous</p>\n");
        }
        // views/partials/sightings.coil.html:12
        out.push_raw("</div>\n<p>");
        // views/partials/sightings.coil.html:13
        out.push_text(&format!("{}", it.short_note()));
        // views/partials/sightings.coil.html:13
        out.push_raw("</p>\n</li>\n");
    }
    // views/partials/sightings.coil.html:16
    out.push_raw("</ul>\n");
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

// views/sightings/form.coil.html:1
pub fn sightings_form(page: &Page, form: &Form, action: &str, button: &str) -> Html {
    let mut out = Html::new();
    // views/sightings/form.coil.html:3
    out.push_raw("<main id=\"main\" class=\"wrap\">\n<div class=\"top\"><h1>");
    // views/sightings/form.coil.html:4
    out.push_text(&format!("{}", page.title));
    // views/sightings/form.coil.html:4
    out.push_raw("</h1></div>\n<form class=\"stack\" method=\"post\" action=\"");
    // views/sightings/form.coil.html:5
    out.push_text(&coil::safe_url(&format!("{}", action)));
    // views/sightings/form.coil.html:5
    out.push_raw("\">\n");
    // views/sightings/form.coil.html:6
    out.push_raw("<input type=\"hidden\" name=\"_token\" value=\"");
    // views/sightings/form.coil.html:6
    out.push_text(&format!("{}", page.csrf));
    // views/sightings/form.coil.html:6
    out.push_raw("\">");
    // views/sightings/form.coil.html:6
    out.push_raw("\n<fieldset class=\"picks\">\n<legend>Which snake?</legend>\n");
    // views/sightings/form.coil.html:9
    for kind in SPECIES {
        // views/sightings/form.coil.html:10
        out.push_raw("<label><input type=\"radio\" name=\"species\" value=\"");
        // views/sightings/form.coil.html:10
        out.push_text(&format!("{}", kind.key));
        // views/sightings/form.coil.html:10
        out.push_raw("\" ");
        // views/sightings/form.coil.html:10
        if form.get("species") == kind.key {
            // views/sightings/form.coil.html:10
            out.push_raw(" checked ");
        }
        // views/sightings/form.coil.html:10
        out.push_raw("><span class=\"skin ");
        // views/sightings/form.coil.html:10
        out.push_text(&format!("{}", kind.key));
        // views/sightings/form.coil.html:10
        out.push_raw("\"></span>");
        // views/sightings/form.coil.html:10
        out.push_text(&format!("{}", kind.name));
        // views/sightings/form.coil.html:10
        out.push_raw("</label>\n");
    }
    // views/sightings/form.coil.html:12
    out.push_html(&partials_wrong(form, "species"));
    // views/sightings/form.coil.html:12
    out.push_raw("\n</fieldset>\n<div><label for=\"place\">Where?</label><input id=\"place\" name=\"place\" maxlength=\"120\" value=\"");
    // views/sightings/form.coil.html:14
    out.push_text(&format!("{}", form.old("place")));
    // views/sightings/form.coil.html:14
    out.push_raw("\">\n");
    // views/sightings/form.coil.html:15
    out.push_html(&partials_wrong(form, "place"));
    // views/sightings/form.coil.html:15
    out.push_raw("</div>\n<div><label for=\"seen_on\">When?</label><input id=\"seen_on\" name=\"seen_on\" type=\"date\" value=\"");
    // views/sightings/form.coil.html:16
    out.push_text(&format!("{}", form.old("seen_on")));
    // views/sightings/form.coil.html:16
    out.push_raw("\">\n");
    // views/sightings/form.coil.html:17
    out.push_html(&partials_wrong(form, "seen_on"));
    // views/sightings/form.coil.html:17
    out.push_raw("</div>\n<div><label for=\"note\">What happened?</label><textarea id=\"note\" name=\"note\" maxlength=\"2000\">");
    // views/sightings/form.coil.html:18
    out.push_text(&format!("{}", form.old("note")));
    // views/sightings/form.coil.html:18
    out.push_raw("</textarea>\n");
    // views/sightings/form.coil.html:19
    out.push_html(&partials_wrong(form, "note"));
    // views/sightings/form.coil.html:19
    out.push_raw("</div>\n<div class=\"actions\"><button class=\"button\">");
    // views/sightings/form.coil.html:20
    out.push_text(&format!("{}", button));
    // views/sightings/form.coil.html:20
    out.push_raw("</button><a href=\"/sightings\">Cancel</a></div>\n</form>\n</main>\n");
    // views/sightings/form.coil.html:2
    layouts_app(page, &out)
}

// views/sightings/index.coil.html:1
pub fn sightings_index(page: &Page, sightings: &[Sighting], search: &str) -> Html {
    let mut out = Html::new();
    // views/sightings/index.coil.html:3
    out.push_raw("<main id=\"main\" class=\"wrap\">\n<div class=\"top\">\n<h1>Sightings</h1>\n<a class=\"button\" href=\"/sightings/create\">Log a sighting</a>\n</div>\n<form class=\"search\" method=\"get\" action=\"/sightings\" role=\"search\">\n<input type=\"search\" name=\"place\" value=\"");
    // views/sightings/index.coil.html:9
    out.push_text(&format!("{}", search));
    // views/sightings/index.coil.html:9
    out.push_raw("\" aria-label=\"Place\" placeholder=\"Search by place\">\n<button class=\"button\">Search</button>\n</form>\n<div class=\"section\">\n");
    // views/sightings/index.coil.html:13
    if sightings.is_empty() {
        // views/sightings/index.coil.html:14
        out.push_raw("<div class=\"empty\"><p>No sightings match. Try a shorter place name, or log the first one there.</p><a href=\"/sightings\">Show all sightings</a></div>\n");
    // views/sightings/index.coil.html:15
    } else {
        // views/sightings/index.coil.html:16
        out.push_html(&partials_sightings(sightings));
        // views/sightings/index.coil.html:16
        out.push_raw("\n");
    }
    // views/sightings/index.coil.html:18
    out.push_raw("</div>\n</main>\n");
    // views/sightings/index.coil.html:2
    layouts_app(page, &out)
}

// views/sightings/show.coil.html:1
pub fn sightings_show(page: &Page, it: &Sighting, can_edit: bool) -> Html {
    let mut out = Html::new();
    // views/sightings/show.coil.html:3
    out.push_raw("<main id=\"main\" class=\"wrap entry\">\n<span class=\"skin ");
    // views/sightings/show.coil.html:4
    out.push_text(&format!("{}", it.species));
    // views/sightings/show.coil.html:4
    out.push_raw("\"></span>\n<h1>");
    // views/sightings/show.coil.html:5
    out.push_text(&format!("{}", it.species_name()));
    // views/sightings/show.coil.html:5
    out.push_raw("</h1>\n<p class=\"note\">");
    // views/sightings/show.coil.html:6
    out.push_text(&format!("{}", it.note));
    // views/sightings/show.coil.html:6
    out.push_raw("</p>\n<dl class=\"facts\">\n<dt>Place</dt><dd>");
    // views/sightings/show.coil.html:8
    out.push_text(&format!("{}", it.place));
    // views/sightings/show.coil.html:8
    out.push_raw("</dd>\n<dt>Date seen</dt><dd>");
    // views/sightings/show.coil.html:9
    out.push_text(&format!("{}", it.seen_on));
    // views/sightings/show.coil.html:9
    out.push_raw("</dd>\n<dt>Logged by</dt><dd>");
    // views/sightings/show.coil.html:10
    out.push_text(&format!("{}", it.spotted_by));
    // views/sightings/show.coil.html:10
    out.push_raw("</dd>\n<dt>Venomous</dt><dd>");
    // views/sightings/show.coil.html:11
    if it.is_venomous() {
        // views/sightings/show.coil.html:11
        out.push_raw(" <span class=\"venomous\">Yes. Keep your distance.</span> ");
    // views/sightings/show.coil.html:11
    } else {
        // views/sightings/show.coil.html:11
        out.push_raw(" No ");
    }
    // views/sightings/show.coil.html:11
    out.push_raw("</dd>\n</dl>\n<div class=\"actions\">\n");
    // views/sightings/show.coil.html:14
    if can_edit {
        // views/sightings/show.coil.html:15
        out.push_raw("<a class=\"button\" href=\"/sightings/");
        // views/sightings/show.coil.html:15
        out.push_text(&format!("{}", it.id));
        // views/sightings/show.coil.html:15
        out.push_raw("/edit\">Edit sighting</a>\n<form method=\"post\" action=\"/sightings/");
        // views/sightings/show.coil.html:16
        out.push_text(&format!("{}", it.id));
        // views/sightings/show.coil.html:16
        out.push_raw("/delete\">");
        // views/sightings/show.coil.html:16
        out.push_raw("<input type=\"hidden\" name=\"_token\" value=\"");
        // views/sightings/show.coil.html:16
        out.push_text(&format!("{}", page.csrf));
        // views/sightings/show.coil.html:16
        out.push_raw("\">");
        // views/sightings/show.coil.html:16
        out.push_raw("<button class=\"link danger\">Delete sighting</button></form>\n");
    }
    // views/sightings/show.coil.html:18
    out.push_raw("<a href=\"/sightings\">Back to all sightings</a>\n</div>\n</main>\n");
    // views/sightings/show.coil.html:2
    layouts_app(page, &out)
}
