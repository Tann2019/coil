use crate::error::DbError;
use std::sync::Arc;

/// A value to send, or one that was received.
///
/// A `bool` column gives `Bool`, an `int2`, `int4` or `int8` gives `Int`, and every other type gives `Text` as the server
/// writes it: a timestamp, a `uuid`, `numeric`, `jsonb` and so on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Text(String),
}

impl Value {
    /// What the protocol's text format has for it, or `None` for NULL.
    pub(crate) fn to_text(&self) -> Option<String> {
        match self {
            Value::Null => None,
            Value::Bool(true) => Some(String::from("true")),
            Value::Bool(false) => Some(String::from("false")),
            Value::Int(number) => Some(number.to_string()),
            Value::Text(text) => Some(text.clone()),
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Value::Null => "NULL",
            Value::Bool(_) => "a boolean",
            Value::Int(_) => "an integer",
            Value::Text(_) => "text",
        }
    }

    /// The error for a column that holds this value, where the caller wanted `wanted`.
    pub fn mismatch(&self, column: &str, wanted: &str) -> DbError {
        let code = match self {
            Value::Null => "22002",
            _ => "42804",
        };
        DbError::new(code, &format!("column \"{column}\" is {}, not {wanted}", self.kind()))
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Value {
        Value::Text(String::from(text))
    }
}

impl From<String> for Value {
    fn from(text: String) -> Value {
        Value::Text(text)
    }
}

impl From<i64> for Value {
    fn from(number: i64) -> Value {
        Value::Int(number)
    }
}

impl From<i32> for Value {
    fn from(number: i32) -> Value {
        Value::Int(i64::from(number))
    }
}

impl From<bool> for Value {
    fn from(flag: bool) -> Value {
        Value::Bool(flag)
    }
}

impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(value: Option<T>) -> Value {
        match value {
            Some(value) => value.into(),
            None => Value::Null,
        }
    }
}

/// A row of a result. The rows of one result share the list of their columns' names.
#[derive(Clone, Debug)]
pub struct Row {
    pub(crate) columns: Arc<Vec<String>>,
    pub(crate) values: Vec<Value>,
}

impl Row {
    /// `None` if there is no such column. If several have the name, the first counts.
    pub fn value(&self, column: &str) -> Option<&Value> {
        for (name, value) in self.columns.iter().zip(self.values.iter()) {
            if name.as_str() == column {
                return Some(value);
            }
        }
        None
    }

    /// As `value`, but with an error that names the missing column.
    pub fn required(&self, column: &str) -> Result<&Value, DbError> {
        match self.value(column) {
            Some(value) => Ok(value),
            None => Err(DbError::new("42703", &format!("the result has no column \"{column}\""))),
        }
    }

    pub fn text(&self, column: &str) -> Result<String, DbError> {
        match self.required(column)? {
            Value::Text(text) => Ok(text.clone()),
            other => Err(other.mismatch(column, "text")),
        }
    }

    pub fn int(&self, column: &str) -> Result<i64, DbError> {
        match self.required(column)? {
            Value::Int(number) => Ok(*number),
            other => Err(other.mismatch(column, "an integer")),
        }
    }

    pub fn bool(&self, column: &str) -> Result<bool, DbError> {
        match self.required(column)? {
            Value::Bool(flag) => Ok(*flag),
            other => Err(other.mismatch(column, "a boolean")),
        }
    }
}
