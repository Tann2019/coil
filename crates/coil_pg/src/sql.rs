use crate::value::Value;

/// An SQL statement and its values, which are sent apart from each other.
///
/// The text can only be built from `&'static str` pieces, so text that came from a request can't get into it:
///
/// ```
/// use coil_pg::Sql;
/// let name = String::from("x'; drop table users; --");
/// let mut sql = Sql::new("select * from users where name = ");
/// sql.bind(name.into());
/// assert_eq!(sql.text(), "select * from users where name = $1");
/// ```
///
/// A borrowed `String` doesn't compile, and nor does a use of the private field:
///
/// ```compile_fail,E0597
/// let name = String::from("x'; drop table users; --");
/// let sql = coil_pg::Sql::new(&name);
/// ```
///
/// ```compile_fail,E0597
/// let name = String::from("x'; drop table users; --");
/// let mut sql = coil_pg::Sql::new("select 1");
/// sql.push(name.as_str());
/// ```
///
/// ```compile_fail,E0616
/// let mut sql = coil_pg::Sql::new("select 1");
/// sql.text.push_str("; drop table users");
/// ```
///
/// Only leaked memory, as from `String::leak`, gets around this. So never leak text to make a piece.
#[derive(Clone, Debug)]
pub struct Sql {
    text: String,
    values: Vec<Value>,
    ends_in_bind: bool,
}

impl Sql {
    pub fn new(text: &'static str) -> Sql {
        Sql { text: String::from(text), values: Vec::new(), ends_in_bind: false }
    }

    pub fn push(&mut self, text: &'static str) {
        if text.is_empty() {
            return;
        }
        // Without the space, a "0" after `$1` would make it `$10`.
        if self.ends_in_bind && text.starts_with(is_word) {
            self.text.push(' ');
        }
        self.text.push_str(text);
        self.ends_in_bind = false;
    }

    /// Appends `$1`, `$2` and so on to the text, for this value.
    ///
    /// The server works out the value's type from its place in the statement. Where it can't, as in `select $1`, it takes
    /// text, so write `select $1::int8`.
    pub fn bind(&mut self, value: Value) {
        // Without the space, `limit` and `$1` would be one name.
        if self.text.ends_with(is_word) {
            self.text.push(' ');
        }
        self.values.push(value);
        self.text.push('$');
        self.text.push_str(&self.values.len().to_string());
        self.ends_in_bind = true;
    }

    /// For logs and tests. It has no values in it.
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn values(&self) -> &[Value] {
        &self.values
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}
