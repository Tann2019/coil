//! Models, queries and migrations over `coil_pg`. See docs/ARCHITECTURE.md.
//!
//! ```no_run
//! coil_model::model! {
//!     #[table = "posts"]
//!     /// A post of the blog.
//!     pub struct Post {
//!         pub id: i64,
//!         pub title: String,
//!         pub is_draft: bool,
//!         pub deleted_at: Option<String>,
//!     }
//! }
//!
//! fn rename(db: &mut coil_model::Db) -> Result<(), coil_model::DbError> {
//!     let post = Post::create(db, &[("title", "Hello".into()), ("is_draft", true.into())])?;
//!     Post::update(db, post.id, &[("title", "Goodbye".into())])?;
//!     let _recent = Post::query().filter("is_draft", "=", false.into()).order_by_desc("id").limit(20).get(db)?;
//!     Ok(())
//! }
//! ```
//!
//! A column's name may come from anywhere, since only a name in the model's own list gets into the SQL. Still, don't let a
//! request choose the names for `create` and `update`, or it could set any column of the table.
//!
//! Nothing here sets `created_at` or `updated_at`. Give them an SQL default, and set `updated_at` yourself in an update.

mod field;
mod migrate;
mod query;
mod records;

pub use coil_pg::{Db, DbError, Row, Sql, Value};
pub use field::{Field, read};
pub use migrate::migrate;
pub use query::Query;
pub use records::{all, create, delete, find, update};

/// A struct that is a row of a table. `model!` writes the impl.
pub trait Model: Sized {
    /// May have a schema, as in `blog.posts`.
    const TABLE: &'static str;

    fn columns() -> &'static [&'static str];

    fn from_row(row: &Row) -> Result<Self, DbError>;
}

/// Declares a model: the struct, its `Model` impl, and the methods `find`, `all`, `create`, `update`, `delete` and `query`.
///
/// - `#[table = ".."]` comes first. Comments and other attributes follow it.
/// - Each field is a column of the same name. A field `r#type` is the column `type`.
/// - A field's type is `i64`, `i32`, `bool`, `String` or an `Option` of one. Use `String` for timestamps, `uuid`, `numeric`
///   and `jsonb`.
/// - The struct derives `Clone`, `Debug` and `PartialEq`.
/// - `find`, `update` and `delete` need a column `id`.
#[macro_export]
macro_rules! model {
    (
        #[table = $table:literal]
        $(#[$attribute:meta])*
        $visibility:vis struct $name:ident {
            $($(#[$field_attribute:meta])* $field_visibility:vis $field:ident : $type:ty),* $(,)?
        }
    ) => {
        $(#[$attribute])*
        #[derive(Clone, Debug, PartialEq)]
        #[allow(dead_code)]
        $visibility struct $name {
            $($(#[$field_attribute])* $field_visibility $field: $type),*
        }

        impl $crate::Model for $name {
            const TABLE: &'static str = $table;

            fn columns() -> &'static [&'static str] {
                &[$(stringify!($field)),*]
            }

            fn from_row(row: &$crate::Row) -> Result<Self, $crate::DbError> {
                Ok($name { $($field: $crate::read(row, stringify!($field))?),* })
            }
        }

        #[allow(dead_code)]
        impl $name {
            pub fn find(db: &mut $crate::Db, id: i64) -> Result<Option<$name>, $crate::DbError> {
                $crate::find::<$name>(db, id)
            }

            pub fn all(db: &mut $crate::Db) -> Result<Vec<$name>, $crate::DbError> {
                $crate::all::<$name>(db)
            }

            pub fn create(db: &mut $crate::Db, values: &[(&str, $crate::Value)]) -> Result<$name, $crate::DbError> {
                $crate::create::<$name>(db, values)
            }

            pub fn update(db: &mut $crate::Db, id: i64, values: &[(&str, $crate::Value)]) -> Result<bool, $crate::DbError> {
                $crate::update::<$name>(db, id, values)
            }

            pub fn delete(db: &mut $crate::Db, id: i64) -> Result<bool, $crate::DbError> {
                $crate::delete::<$name>(db, id)
            }

            pub fn query() -> $crate::Query<$name> {
                $crate::Query::new()
            }
        }
    };
}
