// Generated from views/ by `coil views`. Don't edit this file: change the template that a comment names instead.

#![allow(unused)]

use coil::prelude::*;
use crate::page::*;
use crate::models::*;

// views/layouts/app.coil.html:1
pub fn layouts_app(page: &Page, slot: &Html) -> Html {
    let mut out = Html::new();
    // views/layouts/app.coil.html:2
    out.push_raw("<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>");
    // views/layouts/app.coil.html:7
    out.push_text(&format!("{}", page.title));
    // views/layouts/app.coil.html:7
    out.push_raw(" | Polls</title>\n<link rel=\"stylesheet\" href=\"/css/app.css\">\n</head>\n<body>\n<header><a class=\"name\" href=\"/\">Polls</a></header>\n");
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

// views/partials/votes.coil.html:1
pub fn partials_votes(choices: &[Choice]) -> Html {
    let mut out = Html::new();
    // views/partials/votes.coil.html:2
    out.push_raw("<ul class=\"list\">\n");
    // views/partials/votes.coil.html:3
    for choice in choices {
        // views/partials/votes.coil.html:4
        out.push_raw("<li class=\"share\"><span>");
        // views/partials/votes.coil.html:4
        out.push_text(&format!("{}", choice.label));
        // views/partials/votes.coil.html:4
        out.push_raw("</span> <span>");
        // views/partials/votes.coil.html:4
        out.push_text(&format!("{}", choice.votes));
        // views/partials/votes.coil.html:4
        out.push_raw(" ");
        // views/partials/votes.coil.html:4
        out.push_text(&format!("{}", if choice.votes == 1 { "vote" } else { "votes" }));
        // views/partials/votes.coil.html:4
        out.push_raw(", ");
        // views/partials/votes.coil.html:4
        out.push_text(&format!("{}", choice.percent));
        // views/partials/votes.coil.html:4
        out.push_raw("%</span></li>\n");
    }
    // views/partials/votes.coil.html:6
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

// views/polls/create.coil.html:1
pub fn polls_create(page: &Page, form: &Form) -> Html {
    let mut out = Html::new();
    // views/polls/create.coil.html:3
    out.push_raw("<h1>New poll</h1>\n<form class=\"stack\" method=\"post\" action=\"/polls\">\n");
    // views/polls/create.coil.html:5
    out.push_raw("<input type=\"hidden\" name=\"_token\" value=\"");
    // views/polls/create.coil.html:5
    out.push_text(&format!("{}", page.csrf));
    // views/polls/create.coil.html:5
    out.push_raw("\">");
    // views/polls/create.coil.html:5
    out.push_raw("\n<div>\n<label for=\"question\">Question</label>\n<input id=\"question\" name=\"question\" value=\"");
    // views/polls/create.coil.html:8
    out.push_text(&format!("{}", form.old("question")));
    // views/polls/create.coil.html:8
    out.push_raw("\" required>\n");
    // views/polls/create.coil.html:9
    out.push_html(&partials_wrong(form, "question"));
    // views/polls/create.coil.html:9
    out.push_raw("\n</div>\n<div>\n<label for=\"options\">Options, one on each line</label>\n<textarea id=\"options\" name=\"options\" rows=\"8\" required>");
    // views/polls/create.coil.html:13
    out.push_text(&format!("{}", form.old("options")));
    // views/polls/create.coil.html:13
    out.push_raw("</textarea>\n");
    // views/polls/create.coil.html:14
    out.push_html(&partials_wrong(form, "options"));
    // views/polls/create.coil.html:14
    out.push_raw("\n</div>\n<div class=\"actions\">\n<button class=\"button\">Create poll</button>\n<a href=\"/\">Cancel</a>\n</div>\n</form>\n");
    // views/polls/create.coil.html:2
    layouts_app(page, &out)
}

// views/polls/index.coil.html:1
pub fn polls_index(page: &Page, polls: &[Poll]) -> Html {
    let mut out = Html::new();
    // views/polls/index.coil.html:3
    out.push_raw("<div class=\"top\">\n<h1>Newest polls</h1>\n<a class=\"button\" href=\"/polls/create\">New poll</a>\n</div>\n");
    // views/polls/index.coil.html:7
    if polls.is_empty() {
        // views/polls/index.coil.html:8
        out.push_raw("<p>No polls yet.</p>\n");
    // views/polls/index.coil.html:9
    } else {
        // views/polls/index.coil.html:10
        out.push_raw("<ul class=\"list\">\n");
        // views/polls/index.coil.html:11
        for poll in polls {
            // views/polls/index.coil.html:12
            out.push_raw("<li><a href=\"/polls/");
            // views/polls/index.coil.html:12
            out.push_text(&format!("{}", poll.id));
            // views/polls/index.coil.html:12
            out.push_raw("\">");
            // views/polls/index.coil.html:12
            out.push_text(&format!("{}", poll.question));
            // views/polls/index.coil.html:12
            out.push_raw("</a></li>\n");
        }
        // views/polls/index.coil.html:14
        out.push_raw("</ul>\n");
    }
    // views/polls/index.coil.html:2
    layouts_app(page, &out)
}

// views/polls/results.coil.html:1
pub fn polls_results(page: &Page, poll: &Poll, choices: &[Choice]) -> Html {
    let mut out = Html::new();
    // views/polls/results.coil.html:3
    out.push_raw("<h1 class=\"text\">");
    // views/polls/results.coil.html:3
    out.push_text(&format!("{}", poll.question));
    // views/polls/results.coil.html:3
    out.push_raw("</h1>\n");
    // views/polls/results.coil.html:4
    out.push_html(&partials_votes(choices));
    // views/polls/results.coil.html:4
    out.push_raw("\n<p><a href=\"/polls/");
    // views/polls/results.coil.html:5
    out.push_text(&format!("{}", poll.id));
    // views/polls/results.coil.html:5
    out.push_raw("\">Back to the poll</a></p>\n");
    // views/polls/results.coil.html:2
    layouts_app(page, &out)
}

// views/polls/show.coil.html:1
pub fn polls_show(page: &Page, poll: &Poll, choices: &[Choice], voted: bool, form: &Form) -> Html {
    let mut out = Html::new();
    // views/polls/show.coil.html:3
    out.push_raw("<h1 class=\"text\">");
    // views/polls/show.coil.html:3
    out.push_text(&format!("{}", poll.question));
    // views/polls/show.coil.html:3
    out.push_raw("</h1>\n");
    // views/polls/show.coil.html:4
    if voted {
        // views/polls/show.coil.html:5
        out.push_html(&partials_wrong(form, "option"));
        // views/polls/show.coil.html:5
        out.push_raw("\n");
        // views/polls/show.coil.html:6
        out.push_html(&partials_votes(choices));
        // views/polls/show.coil.html:6
        out.push_raw("\n");
    // views/polls/show.coil.html:7
    } else {
        // views/polls/show.coil.html:8
        out.push_raw("<form class=\"stack\" method=\"post\" action=\"/polls/");
        // views/polls/show.coil.html:8
        out.push_text(&format!("{}", poll.id));
        // views/polls/show.coil.html:8
        out.push_raw("/vote\">\n");
        // views/polls/show.coil.html:9
        out.push_raw("<input type=\"hidden\" name=\"_token\" value=\"");
        // views/polls/show.coil.html:9
        out.push_text(&format!("{}", page.csrf));
        // views/polls/show.coil.html:9
        out.push_raw("\">");
        // views/polls/show.coil.html:9
        out.push_raw("\n<fieldset>\n<legend>Choose one</legend>\n");
        // views/polls/show.coil.html:12
        for choice in choices {
            // views/polls/show.coil.html:13
            out.push_raw("<label class=\"choice\"><input type=\"radio\" name=\"option\" value=\"");
            // views/polls/show.coil.html:13
            out.push_text(&format!("{}", choice.id));
            // views/polls/show.coil.html:13
            out.push_raw("\" required> <span>");
            // views/polls/show.coil.html:13
            out.push_text(&format!("{}", choice.label));
            // views/polls/show.coil.html:13
            out.push_raw("</span></label>\n");
        }
        // views/polls/show.coil.html:15
        out.push_html(&partials_wrong(form, "option"));
        // views/polls/show.coil.html:15
        out.push_raw("\n</fieldset>\n<div class=\"actions\">\n<button class=\"button\">Vote</button>\n<a href=\"/polls/");
        // views/polls/show.coil.html:19
        out.push_text(&format!("{}", poll.id));
        // views/polls/show.coil.html:19
        out.push_raw("/results\">See the results</a>\n</div>\n</form>\n");
    }
    // views/polls/show.coil.html:2
    layouts_app(page, &out)
}
