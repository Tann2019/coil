use crate::Model;
use crate::records::{known_column, push_columns, push_name, push_table, read_rows};
use coil_pg::{Db, DbError, Sql, Value};
use std::marker::PhantomData;

const OPERATORS: [&str; 12] =
    ["=", "!=", "<>", "<", "<=", ">", ">=", "like", "not like", "ilike", "not ilike", "is distinct from"];

/// A query on a model's table, as `Post::query()` starts one.
///
/// A bad column or operator gives its error in `get`, `first` or `count`, and nothing is sent then.
#[derive(Clone, Debug)]
pub struct Query<M> {
    filters: Vec<Filter>,
    orders: Vec<Order>,
    limit: Option<i64>,
    offset: Option<i64>,
    /// The first mistake in a call.
    error: Option<DbError>,
    model: PhantomData<M>,
}

/// The names here are the model's own and the operators are this file's, whatever text the caller gave.
#[derive(Clone, Debug)]
struct Filter {
    column: &'static str,
    operator: &'static str,
    value: Value,
}

#[derive(Clone, Debug)]
struct Order {
    column: &'static str,
    is_descending: bool,
}

impl<M: Model> Query<M> {
    pub fn new() -> Query<M> {
        Query { filters: Vec::new(), orders: Vec::new(), limit: None, offset: None, error: None, model: PhantomData }
    }

    /// Keeps the rows where the column compares so with the value. Several filters all have to hold.
    ///
    /// The operators are `=`, `!=`, `<>`, `<`, `<=`, `>`, `>=`, `like`, `not like`, `ilike`, `not ilike` and
    /// `is distinct from`, in upper or lower case. With a NULL value, `=` means `is null`, and `!=` and `<>` mean `is not null`.
    pub fn filter(mut self, column: &str, operator: &str, value: Value) -> Query<M> {
        match check_filter::<M>(column, operator, value) {
            Ok(filter) => self.filters.push(filter),
            Err(error) => self.fail(error),
        }
        self
    }

    pub fn order_by(self, column: &str) -> Query<M> {
        self.order(column, false)
    }

    pub fn order_by_desc(self, column: &str) -> Query<M> {
        self.order(column, true)
    }

    fn order(mut self, column: &str, is_descending: bool) -> Query<M> {
        match known_column::<M>(column) {
            Ok(column) => self.orders.push(Order { column, is_descending }),
            Err(error) => self.fail(error),
        }
        self
    }

    /// Keeps the first so many rows, and none if it's below 1.
    pub fn limit(mut self, count: i64) -> Query<M> {
        self.limit = Some(count.max(0));
        self
    }

    /// Keeps the rows of one page. The first is number 1, as is any lower number, and a size is at least 1.
    ///
    /// Without an order, the rows are in that of `id`, since pages could overlap otherwise.
    pub fn page(mut self, number: i64, size: i64) -> Query<M> {
        let number = if number < 1 { 1 } else { number };
        let size = if size < 1 { 1 } else { size };
        self.limit = Some(size);
        self.offset = Some(number.saturating_sub(1).saturating_mul(size));
        self
    }

    pub fn get(&self, db: &mut Db) -> Result<Vec<M>, DbError> {
        read_rows(&db.query(&self.select(self.limit)?)?)
    }

    pub fn first(&self, db: &mut Db) -> Result<Option<M>, DbError> {
        let rows = read_rows::<M>(&db.query(&self.select(Some(1))?)?)?;
        Ok(rows.into_iter().next())
    }

    /// How many rows the filters keep, whatever the limit and the page.
    pub fn count(&self, db: &mut Db) -> Result<i64, DbError> {
        self.check()?;
        let mut sql = Sql::new("select count(*) as count from ");
        push_table::<M>(&mut sql);
        self.push_filters(&mut sql);
        match db.query(&sql)?.first() {
            Some(row) => row.int("count"),
            None => Err(DbError::new("08P01", "a count gave no row")),
        }
    }

    /// The SQL that `get` sends.
    pub fn to_sql(&self) -> Result<Sql, DbError> {
        self.select(self.limit)
    }

    fn fail(&mut self, error: DbError) {
        if self.error.is_none() {
            self.error = Some(error);
        }
    }

    fn check(&self) -> Result<(), DbError> {
        match &self.error {
            Some(error) => Err(error.clone()),
            None => Ok(()),
        }
    }

    fn select(&self, limit: Option<i64>) -> Result<Sql, DbError> {
        self.check()?;
        let mut sql = Sql::new("select ");
        push_columns::<M>(&mut sql);
        sql.push(" from ");
        push_table::<M>(&mut sql);
        self.push_filters(&mut sql);
        self.push_orders(&mut sql)?;
        if let Some(limit) = limit {
            sql.push(" limit ");
            sql.bind(Value::Int(limit));
        }
        if let Some(offset) = self.offset {
            sql.push(" offset ");
            sql.bind(Value::Int(offset));
        }
        Ok(sql)
    }

    fn push_filters(&self, sql: &mut Sql) {
        let mut before = " where ";
        for filter in &self.filters {
            sql.push(before);
            before = " and ";
            push_name(sql, filter.column);
            match (filter.operator, &filter.value) {
                ("=", Value::Null) => sql.push(" is null"),
                ("!=" | "<>", Value::Null) => sql.push(" is not null"),
                (operator, value) => {
                    sql.push(" ");
                    sql.push(operator);
                    sql.push(" ");
                    sql.bind(value.clone());
                }
            }
        }
    }

    fn push_orders(&self, sql: &mut Sql) -> Result<(), DbError> {
        let mut before = " order by ";
        for order in &self.orders {
            sql.push(before);
            before = ", ";
            push_name(sql, order.column);
            if order.is_descending {
                sql.push(" desc");
            }
        }
        if self.orders.is_empty() && self.offset.is_some() {
            sql.push(before);
            push_name(sql, known_column::<M>("id")?);
        }
        Ok(())
    }
}

fn check_filter<M: Model>(column: &str, operator: &str, value: Value) -> Result<Filter, DbError> {
    let column = known_column::<M>(column)?;
    for known in OPERATORS {
        if known.eq_ignore_ascii_case(operator) {
            return Ok(Filter { column, operator: known, value });
        }
    }
    Err(DbError::new("42883", &format!("\"{operator}\" is not an operator of a filter")))
}
