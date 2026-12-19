//! As much JSON as the commands need: cargo's messages and an app's tables in, findings out.

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(String),
    Text(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

const MAX_DEPTH: usize = 200;

impl Json {
    pub fn parse(text: &str) -> Option<Json> {
        let mut parser = Parser { text, at: 0 };
        let value = parser.value(0)?;
        parser.skip_space();
        (parser.at == text.len()).then_some(value)
    }

    /// An object's member, or null.
    pub fn get(&self, name: &str) -> &Json {
        if let Json::Object(members) = self {
            for (key, value) in members {
                if key == name {
                    return value;
                }
            }
        }
        &Json::Null
    }

    pub fn text(&self) -> &str {
        match self {
            Json::Text(text) => text,
            _ => "",
        }
    }

    pub fn number(&self) -> usize {
        match self {
            Json::Number(number) => number.parse().unwrap_or(0),
            _ => 0,
        }
    }

    pub fn list(&self) -> &[Json] {
        match self {
            Json::List(items) => items,
            _ => &[],
        }
    }
}

/// A string in quotes.
pub fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
}

impl Parser<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn skip_space(&mut self) {
        self.at = self.text.len() - self.rest().trim_start().len();
    }

    fn take(&mut self, word: &str) -> bool {
        self.skip_space();
        let is_here = self.rest().starts_with(word);
        if is_here {
            self.at += word.len();
        }
        is_here
    }

    fn value(&mut self, depth: usize) -> Option<Json> {
        self.skip_space();
        if depth > MAX_DEPTH {
            return None;
        }
        for (word, value) in [("null", Json::Null), ("true", Json::Bool(true)), ("false", Json::Bool(false))] {
            if self.take(word) {
                return Some(value);
            }
        }
        if self.rest().starts_with('"') {
            return self.string().map(Json::Text);
        }
        if self.take("[") {
            let mut items = Vec::new();
            if self.take("]") {
                return Some(Json::List(items));
            }
            loop {
                items.push(self.value(depth + 1)?);
                if self.take("]") {
                    return Some(Json::List(items));
                }
                self.take(",").then_some(())?;
            }
        }
        if self.take("{") {
            let mut members = Vec::new();
            if self.take("}") {
                return Some(Json::Object(members));
            }
            loop {
                self.skip_space();
                let key = self.string()?;
                self.take(":").then_some(())?;
                members.push((key, self.value(depth + 1)?));
                if self.take("}") {
                    return Some(Json::Object(members));
                }
                self.take(",").then_some(())?;
            }
        }
        let rest = self.rest();
        let length = rest.find(|c: char| !c.is_ascii_alphanumeric() && !"+-.".contains(c)).unwrap_or(rest.len());
        let number = String::from(&rest[..length]);
        number.parse::<f64>().ok()?;
        self.at += length;
        Some(Json::Number(number))
    }

    fn string(&mut self) -> Option<String> {
        self.rest().strip_prefix('"')?;
        self.at += 1;
        let mut out = String::new();
        loop {
            let c = self.rest().chars().next()?;
            self.at += c.len_utf8();
            match c {
                '"' => return Some(out),
                '\\' => out.push(self.escape()?),
                c => out.push(c),
            }
        }
    }

    fn escape(&mut self) -> Option<char> {
        let c = self.rest().chars().next()?;
        self.at += c.len_utf8();
        Some(match c {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            'b' => '\u{8}',
            'f' => '\u{c}',
            'u' => {
                let unit = self.unit()?;
                if (0xd800..0xdc00).contains(&unit) && self.rest().starts_with("\\u") {
                    self.at += 2;
                    let low = self.unit()?;
                    let code = 0x10000 + ((unit - 0xd800) << 10) + low.checked_sub(0xdc00)?;
                    char::from_u32(code)?
                } else {
                    char::from_u32(unit).unwrap_or(char::REPLACEMENT_CHARACTER)
                }
            }
            c => c,
        })
    }

    fn unit(&mut self) -> Option<u32> {
        let digits = self.rest().get(..4)?;
        let unit = u32::from_str_radix(digits, 16).ok()?;
        self.at += 4;
        Some(unit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_it_wrote() {
        let text = "a \"b\" \\ \n \u{1} é";
        assert_eq!(Json::parse(&quote(text)), Some(Json::Text(String::from(text))));
    }

    #[test]
    fn reads_nested_values() {
        let value =
            Json::parse(r#" {"a": [1, -2.5e3, true, null], "b": {"c": "\ud83d\ude00\u00e9"}, "d": []} "#).unwrap();
        assert_eq!(value.get("a").list()[0].number(), 1);
        assert_eq!(value.get("a").list().len(), 4);
        assert_eq!(value.get("b").get("c").text(), "😀é");
        assert_eq!(value.get("missing"), &Json::Null);
    }

    #[test]
    fn refuses_what_is_not_json() {
        for text in ["", "{", "[1,]", "{\"a\" 1}", "\"a", "1 2", "nope"] {
            assert_eq!(Json::parse(text), None, "{text}");
        }
    }
}
