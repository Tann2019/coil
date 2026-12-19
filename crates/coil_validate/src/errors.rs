//! What is wrong with a form.

/// The first error of each field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Errors {
    all: Vec<(String, String)>,
}

impl Errors {
    /// The message for a field.
    pub fn first(&self, field: &str) -> Option<&str> {
        for (name, message) in &self.all {
            if name.as_str() == field {
                return Some(message.as_str());
            }
        }
        None
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// Each field that has an error, with its message.
    pub fn all(&self) -> &[(String, String)] {
        &self.all
    }

    /// Does nothing if the field has an error already.
    pub(crate) fn add(&mut self, field: &str, message: &str) {
        if self.first(field).is_none() {
            self.all.push((String::from(field), String::from(message)));
        }
    }
}
