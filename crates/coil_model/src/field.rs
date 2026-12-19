use coil_pg::{DbError, Row, Value};

/// A type that a model's field may have.
pub trait Field: Sized {
    /// `column` is only for the error.
    fn from_value(value: &Value, column: &str) -> Result<Self, DbError>;
}

impl Field for i64 {
    fn from_value(value: &Value, column: &str) -> Result<i64, DbError> {
        match value {
            Value::Int(number) => Ok(*number),
            other => Err(other.mismatch(column, "an integer")),
        }
    }
}

impl Field for i32 {
    fn from_value(value: &Value, column: &str) -> Result<i32, DbError> {
        let number = i64::from_value(value, column)?;
        match i32::try_from(number) {
            Ok(number) => Ok(number),
            Err(_) => Err(DbError::new("22003", &format!("column \"{column}\" is too large for an i32"))),
        }
    }
}

impl Field for bool {
    fn from_value(value: &Value, column: &str) -> Result<bool, DbError> {
        match value {
            Value::Bool(flag) => Ok(*flag),
            other => Err(other.mismatch(column, "a boolean")),
        }
    }
}

impl Field for String {
    fn from_value(value: &Value, column: &str) -> Result<String, DbError> {
        match value {
            Value::Text(text) => Ok(text.clone()),
            other => Err(other.mismatch(column, "text")),
        }
    }
}

impl<T: Field> Field for Option<T> {
    fn from_value(value: &Value, column: &str) -> Result<Option<T>, DbError> {
        match value {
            Value::Null => Ok(None),
            other => Ok(Some(T::from_value(other, column)?)),
        }
    }
}

/// Reads a model's field from a row. `model!` calls it.
pub fn read<T: Field>(row: &Row, field: &'static str) -> Result<T, DbError> {
    let column = column_name(field);
    T::from_value(row.required(column)?, column)
}

/// A field's column. They differ only for a field like `r#type`.
pub(crate) fn column_name(field: &'static str) -> &'static str {
    match field.strip_prefix("r#") {
        Some(name) => name,
        None => field,
    }
}
