coil::model! {
    #[table = "links"]
    pub struct Link {
        pub id: i64,
        pub user_id: i64,
        pub code: String,
        pub url: String,
        pub follows: i64,
    }
}
