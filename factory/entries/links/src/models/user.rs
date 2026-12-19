coil::model! {
    #[table = "users"]
    pub struct User {
        pub id: i64,
        pub name: String,
        /// Always in lowercase, so that the column's UNIQUE holds whatever the case.
        pub email: String,
        pub password: String,
    }
}
