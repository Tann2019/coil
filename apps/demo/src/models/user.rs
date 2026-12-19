use coil::prelude::*;

coil::model! {
    #[table = "users"]
    pub struct User {
        pub id: i64,
        pub name: String,
        pub email: String,
        pub password: String,
    }
}
