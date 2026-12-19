//! Error pages, and the headers that every response gets.

use coil_html::Html;
use coil_http::{Response, reason};

/// Only the site's own scripts, styles, forms and frames. A handler can set its own policy for a page that needs one.
const POLICY: &str = "default-src 'self'; img-src 'self' data:; style-src 'self'; script-src 'self'; \
                      frame-ancestors 'none'; form-action 'self'";

/// The page for an error, if the app has none of its own. `message` may come from a visitor.
pub(crate) fn error_page(code: u16, message: &str) -> Response {
    let mut page = Html::new();
    page.push_raw("<!doctype html>\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n");
    page.push_raw("<meta name=\"viewport\" content=\"width=device-width\">\n<title>");
    page.push_text(reason(code));
    page.push_raw("</title>\n<h1>");
    page.push_text(&format!("{code} {}", reason(code)));
    page.push_raw("</h1>\n");
    let message = if message.is_empty() { advice(code) } else { message };
    if !message.is_empty() {
        page.push_raw("<p>");
        page.push_text(message);
        page.push_raw("</p>\n");
    }
    page.push_raw("</html>\n");
    Response::html(page).with_status(code)
}

fn advice(code: u16) -> &'static str {
    match code {
        404 => "There is no page here.",
        403 => "You can't do that.",
        419 => "This form is too old. Go back, reload the page and try again.",
        500 => "Something went wrong on our side.",
        _ => "",
    }
}

/// Adds the headers that limit what a page can do, where the handler didn't set them.
pub(crate) fn secure(response: Response) -> Response {
    let response = with_default(response, "content-security-policy", POLICY);
    let response = with_default(response, "x-content-type-options", "nosniff");
    with_default(response, "referrer-policy", "strict-origin-when-cross-origin")
}

pub(crate) fn with_default(response: Response, name: &str, value: &str) -> Response {
    if response.header(name).is_some() {
        return response;
    }
    response.with_header(name, value)
}

#[cfg(all(test, not(feature = "rattle")))]
mod tests {
    use super::*;

    #[test]
    fn escapes_messages() {
        let page = error_page(400, "<script>");
        assert_eq!(page.status, 400);
        let text = String::from_utf8(page.body).unwrap();
        assert!(text.contains("<p>&lt;script&gt;</p>") && !text.contains("<script>"));
    }

    #[test]
    fn keeps_a_handlers_policy() {
        let own = secure(Response::status(200).with_header("Content-Security-Policy", "default-src 'none'"));
        assert_eq!(own.header("content-security-policy"), Some("default-src 'none'"));
        assert_eq!(own.header("x-content-type-options"), Some("nosniff"));
    }
}
