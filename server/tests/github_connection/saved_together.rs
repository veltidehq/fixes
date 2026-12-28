//! The App, its two credentials, the end of the registration and three entries are saved together or not at all.

use super::github::GitHub;
use super::{assert_no_secret_of, connect, connection, end, result, returned, send_return};
use crate::audit_record::saved_together::{ENTRY_FAILS, ENTRY_IS_LOST, LOSS, Planted, REFUSAL};
use crate::model_settings::all_rows;
use crate::people_access::signed_in;
use crate::{ADA, Install, TestResult, install};

const NO_ENTRY: &str = "DROP TRIGGER planted ON access.audit_entries";
const NO_CREDENTIAL: &str = "DROP TRIGGER planted ON secrets.credentials";

const PLANTED: [Planted; 9] = [
    ENTRY_FAILS,
    ENTRY_IS_LOST,
    Planted {
        name: "only the entry of the App fails",
        plant: "CREATE TRIGGER planted BEFORE INSERT ON access.audit_entries FOR EACH ROW
             WHEN (NEW.action = 'github_app_connected') EXECUTE FUNCTION access.planted_refusal()",
        remove: NO_ENTRY,
    },
    Planted {
        name: "only the entry of the private key fails",
        plant: "CREATE TRIGGER planted BEFORE INSERT ON access.audit_entries FOR EACH ROW
             WHEN (NEW.action = 'github_private_key_saved') EXECUTE FUNCTION access.planted_refusal()",
        remove: NO_ENTRY,
    },
    Planted {
        name: "only the entry of the webhook secret fails",
        plant: "CREATE TRIGGER planted BEFORE INSERT ON access.audit_entries FOR EACH ROW
             WHEN (NEW.action = 'github_webhook_secret_saved') EXECUTE FUNCTION access.planted_refusal()",
        remove: NO_ENTRY,
    },
    Planted {
        name: "the credentials are not saved",
        plant: "CREATE TRIGGER planted BEFORE INSERT OR UPDATE ON secrets.credentials
             FOR EACH ROW EXECUTE FUNCTION access.planted_refusal()",
        remove: NO_CREDENTIAL,
    },
    Planted {
        name: "the App is not saved",
        plant: "CREATE TRIGGER planted BEFORE INSERT OR UPDATE ON github.app
             FOR EACH ROW EXECUTE FUNCTION access.planted_refusal()",
        remove: "DROP TRIGGER planted ON github.app",
    },
    Planted {
        name: "the registration does not end",
        plant: "CREATE TRIGGER planted BEFORE DELETE OR UPDATE ON github.registrations
             FOR EACH ROW EXECUTE FUNCTION access.planted_refusal()",
        remove: "DROP TRIGGER planted ON github.registrations",
    },
    Planted {
        name: "the commit fails",
        plant: "CREATE CONSTRAINT TRIGGER planted AFTER INSERT OR UPDATE ON secrets.credentials
             DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION access.planted_refusal()",
        remove: NO_CREDENTIAL,
    },
];

/// The rows that a connection can change.
async fn saved_rows(install: &Install) -> TestResult<Vec<(String, String)>> {
    let tables = ["access.audit_entries", "github.app", "secrets.credentials"];
    let mut rows = all_rows(install).await?;
    rows.retain(|(table, _)| tables.contains(&&**table));
    assert_eq!(rows.len(), 3, "{rows:?}");
    Ok(rows)
}

#[tokio::test]
async fn container_the_app_its_credentials_and_its_entries_are_saved_together() -> TestResult {
    let install = install("github_together", "ada@example.com").await?;
    let database = &install.fixes.database;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    for function in [REFUSAL, LOSS] {
        sqlx::query(function).execute(database).await?;
    }
    // The first round has no App, and the second one has an App that must stay as it is.
    for round in ["without an App", "with an App"] {
        let before = saved_rows(&install).await?;
        let connected = connection(&mut ada).await?;
        for failure in &PLANTED {
            let case = format!("{}, {round}", failure.name);
            let returned = returned(&mut ada, &github).await?;
            sqlx::query(failure.plant).execute(database).await?;
            let answer = send_return(&mut ada, &returned).await?;
            assert_eq!(result(&answer)?.0.as_deref(), Some("not_saved"), "{case}");
            assert_no_secret_of(&github, &[answer.body], &case);
            assert_eq!(saved_rows(&install).await?, before, "{case}");
            assert_eq!(connection(&mut ada).await?, connected, "{case}");
            sqlx::query(failure.remove).execute(database).await?;
        }
        // The same steps without a planted failure pass, so each failure had that cause.
        let new = connect(&mut ada, &github).await?;
        assert_ne!(new, connected);
    }
    // GitHub gives the key only one time, so the operator needs the cause of each App that was lost.
    let log = install.fixes.log_so_far()?;
    let losses = log.lines().filter(|line| {
        line.contains("a new GitHub App is not saved")
            && line.contains("WARN")
            && line.contains("database: ")
    });
    assert_eq!(losses.count(), 2 * PLANTED.len(), "{log}");
    assert!(!log.contains("planted by a test"), "a text of the database");
    end(install, &github, &[&ada], &[ADA]).await
}
