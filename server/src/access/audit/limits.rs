//! The time limits of a question to the database, for each module that changes something.

use std::fmt;
use std::time::Duration;

use sqlx::{PgPool, Postgres, Transaction};
use tokio::time::timeout;

// The web interface waits 5 s for an answer, and a request asks two times: for the session, then for its own data.
pub const ANSWER_LIMIT: Duration = Duration::from_secs(2);
// NOTE: PostgreSQL waits on for a lock after Fixes gave up, and that keeps a connection. So this limit ends first.
pub const LOCK_LIMIT: Duration = Duration::from_millis(1500);
const _: () = assert!(LOCK_LIMIT.as_millis() < ANSWER_LIMIT.as_millis());

/// The database refused a statement or gave no answer. It has the SQLSTATE and not the text of an error,
/// because that text can have data of a person.
#[derive(Debug)]
pub struct Failure(pub String);

impl fmt::Display for Failure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<sqlx::Error> for Failure {
    fn from(error: sqlx::Error) -> Self {
        Self(match error {
            sqlx::Error::Database(error) => {
                format!("SQLSTATE {}", error.code().unwrap_or_default())
            }
            sqlx::Error::RowNotFound => "a row that must exist is missing".to_owned(),
            _ => "the connection failed".to_owned(),
        })
    }
}

/// Starts a transaction with the statement `start`. No question in it waits longer than `LOCK_LIMIT` for a lock.
pub async fn begin(
    pool: &PgPool,
    start: &'static str,
) -> Result<Transaction<'static, Postgres>, sqlx::Error> {
    let mut transaction = pool.begin_with(start).await?;
    // As SET LOCAL, which takes no parameter.
    sqlx::query("SELECT set_config('lock_timeout', $1, true)")
        .bind(format!("{}ms", LOCK_LIMIT.as_millis()))
        .execute(&mut *transaction)
        .await?;
    Ok(transaction)
}

/// The answer of the database, which has its own error. The outer error is an answer that is late.
pub async fn in_time<T, E>(
    answer: impl Future<Output = Result<T, E>>,
) -> Result<Result<T, E>, Failure> {
    within(ANSWER_LIMIT, answer).await
}

/// The same as `in_time` with another limit.
pub async fn within<T, E>(
    limit: Duration,
    answer: impl Future<Output = Result<T, E>>,
) -> Result<Result<T, E>, Failure> {
    let answer = timeout(limit, answer).await;
    answer.map_err(|_| Failure("no answer in time".to_owned()))
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;
    use std::error::Error as StdError;

    use sqlx::error::{DatabaseError, ErrorKind};

    use super::*;

    /// What PostgreSQL says when it refuses a statement, with data of a person in the text.
    #[derive(Debug)]
    struct Refusal;

    impl fmt::Display for Refusal {
        fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str(self.message())
        }
    }

    impl StdError for Refusal {}

    impl DatabaseError for Refusal {
        fn message(&self) -> &str {
            "Key (subject)=(subject-of-ada) already exists."
        }

        fn code(&self) -> Option<Cow<'_, str>> {
            Some("23505".into())
        }

        fn as_error(&self) -> &(dyn StdError + Send + Sync + 'static) {
            self
        }

        fn as_error_mut(&mut self) -> &mut (dyn StdError + Send + Sync + 'static) {
            self
        }

        fn into_error(self: Box<Self>) -> Box<dyn StdError + Send + Sync + 'static> {
            self
        }

        fn kind(&self) -> ErrorKind {
            ErrorKind::UniqueViolation
        }
    }

    #[tokio::test]
    async fn a_failure_keeps_only_a_code_or_a_fixed_text() {
        for (error, expected) in [
            (sqlx::Error::Database(Box::new(Refusal)), "SQLSTATE 23505"),
            (
                sqlx::Error::Protocol("text of a library".into()),
                "the connection failed",
            ),
            (sqlx::Error::RowNotFound, "a row that must exist is missing"),
        ] {
            let answer = in_time(async { Err::<(), _>(error) }).await.unwrap();
            assert_eq!(Failure::from(answer.unwrap_err()).to_string(), expected);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_database_that_is_silent_ends_the_wait() {
        let begin = tokio::time::Instant::now();
        let silent = std::future::pending::<Result<(), sqlx::Error>>();
        let failure = in_time(silent).await.unwrap_err();
        assert_eq!(failure.to_string(), "no answer in time");
        assert_eq!(begin.elapsed(), ANSWER_LIMIT);
    }
}
