//! What every model can do. `model!` gives each a method of the same name.

use crate::Model;
use crate::field::column_name;
use crate::query::Query;
use coil_pg::{Db, DbError, Row, Sql, Value};

pub fn find<M: Model>(db: &mut Db, id: i64) -> Result<Option<M>, DbError> {
    Query::<M>::new().filter("id", "=", Value::Int(id)).first(db)
}

/// Every row, in no particular order.
pub fn all<M: Model>(db: &mut Db) -> Result<Vec<M>, DbError> {
    Query::<M>::new().get(db)
}

/// Inserts a row and gives it back with what the database filled in. A column that isn't named gets its default.
pub fn create<M: Model>(db: &mut Db, values: &[(&str, Value)]) -> Result<M, DbError> {
    let mut sql = Sql::new("insert into ");
    push_table::<M>(&mut sql);
    if values.is_empty() {
        sql.push(" default values");
    } else {
        let mut before = " (";
        for (column, _) in values {
            sql.push(before);
            before = ", ";
            push_name(&mut sql, known_column::<M>(column)?);
        }
        before = ") values (";
        for (_, value) in values {
            sql.push(before);
            before = ", ";
            sql.bind(value.clone());
        }
        sql.push(")");
    }
    sql.push(" returning ");
    push_columns::<M>(&mut sql);
    match db.query(&sql)?.first() {
        Some(row) => M::from_row(row),
        None => Err(DbError::new("02000", "the database did not insert the row")),
    }
}

/// Changes the named columns of one row. Gives `false` if there is no such row.
pub fn update<M: Model>(db: &mut Db, id: i64, values: &[(&str, Value)]) -> Result<bool, DbError> {
    if values.is_empty() {
        return Ok(Query::<M>::new().filter("id", "=", Value::Int(id)).count(db)? > 0);
    }
    let mut sql = Sql::new("update ");
    push_table::<M>(&mut sql);
    let mut before = " set ";
    for (column, value) in values {
        sql.push(before);
        before = ", ";
        push_name(&mut sql, known_column::<M>(column)?);
        sql.push(" = ");
        sql.bind(value.clone());
    }
    push_where_id::<M>(&mut sql, id)?;
    Ok(db.execute(&sql)? > 0)
}

/// Gives `false` if there is no such row.
pub fn delete<M: Model>(db: &mut Db, id: i64) -> Result<bool, DbError> {
    let mut sql = Sql::new("delete from ");
    push_table::<M>(&mut sql);
    push_where_id::<M>(&mut sql, id)?;
    Ok(db.execute(&sql)? > 0)
}

pub(crate) fn read_rows<M: Model>(rows: &[Row]) -> Result<Vec<M>, DbError> {
    let mut records = Vec::new();
    for row in rows {
        records.push(M::from_row(row)?);
    }
    Ok(records)
}

/// The model's own copy of this name. The caller's text never goes further than here.
pub(crate) fn known_column<M: Model>(name: &str) -> Result<&'static str, DbError> {
    for field in M::columns() {
        let column = column_name(field);
        if column == name {
            return Ok(column);
        }
    }
    Err(DbError::new("42703", &format!("the model of table \"{}\" has no column \"{name}\"", M::TABLE)))
}

fn push_where_id<M: Model>(sql: &mut Sql, id: i64) -> Result<(), DbError> {
    sql.push(" where ");
    push_name(sql, known_column::<M>("id")?);
    sql.push(" = ");
    sql.bind(Value::Int(id));
    Ok(())
}

pub(crate) fn push_name(sql: &mut Sql, name: &'static str) {
    sql.push("\"");
    sql.push(name);
    sql.push("\"");
}

pub(crate) fn push_table<M: Model>(sql: &mut Sql) {
    match M::TABLE.split_once('.') {
        Some((schema, table)) => {
            push_name(sql, schema);
            sql.push(".");
            push_name(sql, table);
        }
        None => push_name(sql, M::TABLE),
    }
}

pub(crate) fn push_columns<M: Model>(sql: &mut Sql) {
    let mut before = "";
    for field in M::columns() {
        sql.push(before);
        before = ", ";
        push_name(sql, column_name(field));
    }
}
