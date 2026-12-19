//! HTML that is safe to send: text goes in escaped, and only trusted markup goes in as it is.

/// Markup. Text from a visitor can get in only through `push_text`, which escapes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Html(String);

impl Html {
    pub fn new() -> Html {
        Html(String::new())
    }

    /// Takes markup as it is. Never pass it anything that a visitor wrote.
    pub fn raw(trusted: String) -> Html {
        Html(trusted)
    }

    pub fn text(text: &str) -> Html {
        Html(escape(text))
    }

    pub fn push_raw(&mut self, trusted: &str) {
        self.0.push_str(trusted);
    }

    pub fn push_text(&mut self, text: &str) {
        self.0.push_str(&escape(text));
    }

    pub fn push_html(&mut self, html: &Html) {
        self.0.push_str(&html.0);
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

/// Escapes text for an element's body or a quoted attribute.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_markup_and_keeps_the_rest() {
        assert_eq!(escape("<b a='1'>\"&é"), "&lt;b a=&#39;1&#39;&gt;&quot;&amp;é");
    }
}
