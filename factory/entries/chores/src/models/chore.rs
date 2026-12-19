coil::model! {
    #[table = "chores"]
    pub struct Chore {
        pub id: i64,
        pub title: String,
        pub who: Option<String>,
        pub done: bool,
    }
}

impl Chore {
    /// Who the chore is for, or "" for nobody in particular.
    pub fn for_whom(&self) -> &str {
        self.who.as_deref().unwrap_or("")
    }

    pub fn to_json(&self) -> String {
        let who = match &self.who {
            Some(who) => coil::json_string(who),
            None => String::from("null"),
        };
        let title = coil::json_string(&self.title);
        format!("{{\"id\": {}, \"title\": {title}, \"who\": {who}, \"done\": {}}}", self.id, self.done)
    }
}
