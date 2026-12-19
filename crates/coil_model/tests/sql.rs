//! What a query would send, with no database.

use coil_model::{Field, Model, Value, model};

model! {
    #[table = "blog.posts"]
    /// A post.
    #[derive(Eq)]
    pub struct Post {
        pub id: i64,
        /// Shown in lists.
        pub title: String,
        pub r#type: Option<String>,
    }
}

#[test]
fn declares_the_model() {
    assert_eq!(Post::TABLE, "blog.posts");
    assert_eq!(Post::columns().len(), 3);
    assert_eq!(Post::columns()[..2], ["id", "title"]);
}

#[test]
fn builds_queries() {
    let all = "select \"id\", \"title\", \"type\" from \"blog\".\"posts\"";
    assert_eq!(Post::query().to_sql().unwrap().text(), all);

    let sql = Post::query()
        .filter("id", ">=", 3.into())
        .filter("title", "not like", "%'; drop table posts; --".into())
        .filter("type", "=", Value::Null)
        .filter("type", "!=", Value::Null)
        .filter("type", "is distinct from", Value::Null)
        .order_by("title")
        .order_by_desc("id")
        .limit(20)
        .to_sql()
        .unwrap();
    let rest = " where \"id\" >= $1 and \"title\" not like $2 and \"type\" is null and \"type\" is not null \
                and \"type\" is distinct from $3 order by \"title\", \"id\" desc limit $4";
    assert_eq!(sql.text(), format!("{all}{rest}"));
    assert_eq!(sql.values(), [Value::Int(3), "%'; drop table posts; --".into(), Value::Null, Value::Int(20)]);
}

#[test]
fn builds_pages() {
    for (number, size, limit, offset) in [
        (1, 20, 20, 0),
        (3, 20, 20, 40),
        (0, 20, 20, 0),
        (i64::MIN, i64::MIN, 1, 0),
        (i64::MAX, i64::MAX, i64::MAX, i64::MAX),
    ] {
        let sql = Post::query().page(number, size).to_sql().unwrap();
        assert!(sql.text().ends_with(" order by \"id\" limit $1 offset $2"), "{}", sql.text());
        assert_eq!(sql.values(), [Value::Int(limit), Value::Int(offset)]);
    }
    let sql = Post::query().order_by("title").page(2, 5).to_sql().unwrap();
    assert!(sql.text().ends_with(" order by \"title\" limit $1 offset $2"));
}

#[test]
fn refuses_unknown_names() {
    for column in ["", "nope", "ID", "r#type", "id\"", "id = 1 or 1", "id; drop table posts; --", "\"id\"", "id "] {
        for query in [
            Post::query().filter(column, "=", 1.into()),
            Post::query().order_by(column),
            Post::query().order_by_desc(column).order_by("id"),
        ] {
            assert_eq!(query.to_sql().unwrap_err().code, "42703", "{column}");
        }
    }
    for operator in ["", "==", "= 1 or 1 =", "LIKE ", "; --", "is", "~"] {
        let query = Post::query().filter("id", operator, 1.into());
        assert_eq!(query.to_sql().unwrap_err().code, "42883", "{operator}");
    }
}

#[test]
fn reads_fields() {
    assert_eq!(i32::from_value(&Value::Int(5), "n"), Ok(5));
    assert_eq!(i32::from_value(&Value::Int(1 << 40), "n").unwrap_err().code, "22003");
    assert_eq!(Option::<i64>::from_value(&Value::Null, "n"), Ok(None));
    assert_eq!(Option::<bool>::from_value(&Value::Bool(true), "n"), Ok(Some(true)));
    assert_eq!(String::from_value(&Value::Null, "n").unwrap_err().code, "22002");
    assert_eq!(Option::<String>::from_value(&Value::Int(1), "n").unwrap_err().code, "42804");
}
