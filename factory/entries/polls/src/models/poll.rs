use coil::prelude::*;

coil::model! {
    #[table = "polls"]
    pub struct Poll { pub id: i64, pub question: String }
}

coil::model! {
    #[table = "options"]
    pub struct PollOption { pub id: i64, pub poll_id: i64, pub label: String }
}

/// An option with its votes so far.
pub struct Choice {
    pub id: i64,
    pub label: String,
    pub votes: i64,
    /// Its share of the poll's votes, rounded to a whole number.
    pub percent: i64,
}

impl Poll {
    /// Stores a poll and its options, or nothing if any of them fails.
    pub fn create_with_options(db: &mut Db, question: &str, labels: &[String]) -> Result<Poll, DbError> {
        db.transaction(|db| {
            let poll = Poll::create(db, &[("question", question.into())])?;
            for label in labels {
                PollOption::create(db, &[("poll_id", poll.id.into()), ("label", label.as_str().into())])?;
            }
            Ok(poll)
        })
    }

    /// The options in the order they were written.
    pub fn choices(&self, db: &mut Db) -> Result<Vec<Choice>, DbError> {
        let mut sql = Sql::new(
            "SELECT options.id, options.label, count(votes.id) AS votes \
             FROM options LEFT JOIN votes ON votes.option_id = options.id WHERE options.poll_id = ",
        );
        sql.bind(self.id.into());
        sql.push(" GROUP BY options.id, options.label ORDER BY options.id");
        let mut choices = Vec::new();
        let mut total: i64 = 0;
        for row in &db.query(&sql)? {
            let votes = row.int("votes")?;
            total = total.saturating_add(votes);
            choices.push(Choice { id: row.int("id")?, label: String::from(row.text("label")?), votes, percent: 0 });
        }
        for choice in &mut choices {
            choice.percent = percent(choice.votes, total);
        }
        Ok(choices)
    }

    pub fn has_vote_of(&self, db: &mut Db, visitor: &str) -> Result<bool, DbError> {
        let mut sql = Sql::new("SELECT id FROM votes WHERE poll_id = ");
        sql.bind(self.id.into());
        sql.push(" AND visitor = encode(sha256(convert_to(");
        sql.bind(visitor.into());
        sql.push(", 'UTF8')), 'hex')");
        Ok(!db.query(&sql)?.is_empty())
    }

    /// Counts a vote, unless the visitor already has one in this poll.
    pub fn vote(&self, db: &mut Db, option_id: i64, visitor: &str) -> Result<(), DbError> {
        let mut sql = Sql::new("INSERT INTO votes (poll_id, option_id, visitor) VALUES (");
        sql.bind(self.id.into());
        sql.push(", ");
        sql.bind(option_id.into());
        sql.push(", encode(sha256(convert_to(");
        sql.bind(visitor.into());
        sql.push(", 'UTF8')), 'hex')) ON CONFLICT (poll_id, visitor) DO NOTHING");
        db.execute(&sql)?;
        Ok(())
    }
}

/// The nearest whole percentage, and 0 when there are no votes.
pub fn percent(votes: i64, total: i64) -> i64 {
    let doubled = votes.saturating_mul(200).saturating_add(total);
    doubled.checked_div(total.saturating_mul(2)).unwrap_or(0)
}
