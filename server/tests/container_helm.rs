//! Installs, upgrades and restores Fixes with the Helm chart in a real Kubernetes cluster. It runs only in CI.

mod kind_cluster;

use std::collections::BTreeMap;
use std::error::Error;
use std::time::{Duration, Instant};

use kind_cluster::Cluster;
use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, Connection, PgConnection};
use tokio::time::sleep;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const OWNER: &str = "fixes_owner";
const SERVER: &str = "fixes_server";
/// 32 zero bytes in base64.
const KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
/// NOTE: three of these waits, and the build of the image, must fit into the 45 minutes of the CI job.
const LONG: &str = "5m";
/// Long enough for the first tries of `migrate`, because the image is already on the node.
const SHORT: &str = "90s";
const STATUS_LIMIT: Duration = Duration::from_secs(120);
/// An install of the version with three migrations, with one person and one entry.
const OLD_ROWS: [&str; 2] = [
    "INSERT INTO access.people (id, issuer, subject, name, email, is_admin)
     VALUES (gen_random_uuid(), 'https://accounts.example', 'subject-of-ada', 'Ada Lovelace',
         'ada@example.com', true)",
    "INSERT INTO access.audit_entries
         (id, action, person_id, person_name, subject_id, subject_name, subject_email)
     VALUES (gen_random_uuid(), 'role_given', gen_random_uuid(), 'Ada Lovelace',
         gen_random_uuid(), 'Grace Hopper', 'grace@example.com')",
];

async fn run(database: &mut PgConnection, statement: String) -> TestResult {
    sqlx::query(AssertSqlSafe(statement))
        .execute(database)
        .await?;
    Ok(())
}

/// Makes the database `name` and one Secret for each user of it. Gives the values of an install with it.
async fn new_database(cluster: &Cluster, name: &str) -> TestResult<Value> {
    let mut postgres = cluster.connect("postgres", "postgres").await?;
    run(
        &mut postgres,
        format!("CREATE DATABASE {name} OWNER {OWNER}"),
    )
    .await?;
    postgres.close().await?;
    for (kind, user) in [("owner", OWNER), ("server", SERVER)] {
        let address = cluster.address_for_a_pod(user, name)?;
        cluster.secret(&format!("{name}-{kind}"), "url", &address)?;
    }
    Ok(json!({
        "image": cluster.image,
        "database": {
            "owner": { "secret": format!("{name}-owner"), "key": "url" },
            "server": { "secret": format!("{name}-server"), "key": "url" },
        },
        "encryptionKey": { "secret": "encryption", "key": "key" },
    }))
}

/// Each table with its rows, also the table of the migrations.
async fn rows(database: &mut PgConnection) -> TestResult<BTreeMap<String, Value>> {
    let tables = "SELECT format('%I.%I', schemaname, tablename) FROM pg_tables
         WHERE schemaname NOT IN ('pg_catalog', 'information_schema')";
    let tables: Vec<String> = sqlx::query_scalar(tables).fetch_all(&mut *database).await?;
    let mut all = BTreeMap::new();
    for table in tables {
        let of_table = format!(
            "SELECT coalesce(json_agg(row_to_json(one) ORDER BY one::text)::text, '[]') FROM {table} AS one"
        );
        let of_table: String = sqlx::query_scalar(AssertSqlSafe(of_table))
            .fetch_one(&mut *database)
            .await?;
        all.insert(table, serde_json::from_str(&of_table)?);
    }
    Ok(all)
}

/// The status of the only container in `list`, which is `initContainerStatuses` or `containerStatuses`.
fn status(pod: &Value, list: &str, name: &str) -> TestResult<Value> {
    let all = pod["status"][list].as_array().ok_or(format!("no {list}"))?;
    let mut found = all.iter().filter(|one| one["name"] == name);
    Ok(found.next().ok_or(format!("no {name} in {all:?}"))?.clone())
}

/// One ready pod, in which `migrate` ended well before the server started, and the two ports answer.
/// `step` is the part of the test that made this release, for the messages.
async fn assert_runs(cluster: &Cluster, step: &str) -> TestResult {
    let in_step = |error| format!("{step}: {error}");
    let pod = cluster.pod().map_err(in_step)?;
    let migrate = status(&pod, "initContainerStatuses", "migrate")?;
    let server = status(&pod, "containerStatuses", "server")?;
    assert_eq!(server["ready"], true, "{step}: {server}");
    assert_eq!(server["restartCount"], 0, "{step}: {server}");
    let ended = &migrate["state"]["terminated"];
    assert_eq!(ended["exitCode"], 0, "{step}: {migrate}");
    // Both times have the same form in UTC, so the order of the letters is the order of the times.
    let ended = ended["finishedAt"].as_str().ok_or("migrate has no end")?;
    let started = server["state"]["running"]["startedAt"].as_str();
    let started = started.ok_or("the server has no start")?;
    assert!(ended <= started, "{step}: {ended} is after {started}");

    let ready = cluster.get("http", "/readyz").await.map_err(in_step)?;
    assert_eq!(ready, r#"{"status":"ready"}"#, "{step}");
    let counts = cluster.get("metrics", "/metrics").await.map_err(in_step)?;
    let has_requests = counts.contains("fixes_http_requests_total{");
    assert!(has_requests, "{step}: {counts}");
    Ok(())
}

/// The end of the last try of `migrate`, which is in `lastState` while Kubernetes waits for the next try.
async fn failed_migrate(cluster: &Cluster) -> TestResult<Value> {
    let begin = Instant::now();
    loop {
        let pod = cluster.pod()?;
        // The server never starts, also not between two tries.
        let server = status(&pod, "containerStatuses", "server")?;
        assert!(server["state"]["running"].is_null(), "{server}");
        assert_eq!(server["lastState"], json!({}), "{server}");
        assert_eq!(server["restartCount"], 0, "{server}");
        let migrate = status(&pod, "initContainerStatuses", "migrate")?;
        for state in ["state", "lastState"] {
            if migrate[state]["terminated"].is_object() {
                return Ok(migrate[state]["terminated"].clone());
            }
        }
        if begin.elapsed() > STATUS_LIMIT {
            return Err(format!("migrate did not end: {migrate}").into());
        }
        sleep(Duration::from_millis(500)).await;
    }
}

/// AC2: the failure stops the new version and names itself, and after the repair the data is still there.
async fn upgrade_with_a_failure(cluster: &Cluster) -> TestResult<BTreeMap<String, Value>> {
    let values = new_database(cluster, "upgraded").await?;
    let mut owner = cluster.connect(OWNER, "upgraded").await?;
    sqlx::migrate!().run_to(3, &mut owner).await?;
    for row in OLD_ROWS {
        sqlx::query(row).execute(&mut owner).await?;
    }
    // Migration 4 makes this schema.
    run(&mut owner, "CREATE SCHEMA agent".to_owned()).await?;
    let before = rows(&mut owner).await?;

    let upgraded = cluster.helm("upgrade", &values, SHORT);
    assert!(upgraded.is_err(), "helm reports a good upgrade");
    let end = failed_migrate(cluster).await?;
    assert_eq!(end["exitCode"], 1, "{end}");
    // `kubectl describe pod` shows this message. Its last line is the last line of the log.
    let message = end["message"].as_str().unwrap_or_default();
    let line: Value = serde_json::from_str(message.lines().last().unwrap_or_default())?;
    let cause = line["cause"].as_str().unwrap_or_default();
    assert!(cause.contains("migration 4"), "{message}");
    assert!(
        cause.contains(r#"schema "agent" already exists"#),
        "{message}"
    );
    assert_eq!(rows(&mut owner).await?, before);

    run(&mut owner, "DROP SCHEMA agent".to_owned()).await?;
    cluster.helm("upgrade", &values, LONG)?;
    assert_runs(cluster, "the upgrade after the repair").await?;
    let after = rows(&mut owner).await?;
    for table in ["access.people", "access.audit_entries"] {
        let kept = before.get(table).ok_or("the test has no old rows")?;
        assert_eq!(kept.as_array().map(Vec::len), Some(1), "{table}");
        // A later version can add a column, and each old value stays.
        let old = kept[0].as_object().ok_or("the old row is no object")?;
        let new = &after.get(table).ok_or("a table is away")?[0];
        for (column, value) in old {
            assert_eq!(new.get(column), Some(value), "{table} {column}");
        }
    }
    owner.close().await?;
    Ok(after)
}

/// AC4: `pg_dump` and `pg_restore` with the options of "Back up and restore" in the README, into a new database.
async fn restore(cluster: &Cluster, saved: &BTreeMap<String, Value>) -> TestResult {
    let user = format!("--username={OWNER}");
    let connect = ["--host=127.0.0.1", user.as_str()];
    let backup = ["pg_dump", "--format=custom", "--file=/tmp/fixes.dump"];
    cluster.in_the_database(&[&backup[..], &connect, &["--dbname=upgraded"]].concat())?;
    let values = new_database(cluster, "restored").await?;
    let restore = ["pg_restore", "--exit-on-error", "--single-transaction"];
    let to = ["--dbname=restored", "/tmp/fixes.dump"];
    cluster.in_the_database(&[&restore[..], &connect, &to].concat())?;

    cluster.helm("upgrade", &values, LONG)?;
    assert_runs(cluster, "the restore").await?;
    let mut owner = cluster.connect(OWNER, "restored").await?;
    assert_eq!(&rows(&mut owner).await?, saved);
    // The rows come from `pg_restore`, so only a connection of the server shows that the release uses them.
    let connections =
        "SELECT count(*) FROM pg_stat_activity WHERE datname = 'restored' AND usename = $1";
    let connections: i64 = sqlx::query_scalar(connections)
        .bind(SERVER)
        .fetch_one(&mut owner)
        .await?;
    assert!(connections > 0, "the server uses another database");
    // A restore keeps the protection of the entries.
    let change = sqlx::query("DELETE FROM access.audit_entries");
    let refused = change.execute(&mut owner).await.err();
    let refused = refused.ok_or("the owner deleted the entries")?.to_string();
    assert!(
        refused.contains("an audit entry cannot be changed"),
        "{refused}"
    );
    Ok(owner.close().await?)
}

/// One test, because a cluster and an image take minutes. Each step needs the release of the step before it.
#[tokio::test]
async fn container_helm_installs_upgrades_and_restores_fixes() -> TestResult {
    let cluster = Cluster::start()?;
    let mut postgres = cluster.connect("postgres", "postgres").await?;
    for user in [OWNER, SERVER] {
        run(
            &mut postgres,
            format!("CREATE ROLE {user} LOGIN PASSWORD '{}'", cluster.password),
        )
        .await?;
    }
    postgres.close().await?;
    cluster.secret("encryption", "key", KEY)?;

    let values = new_database(&cluster, "installed").await?;
    cluster.helm("install", &values, LONG)?;
    assert_runs(&cluster, "the install").await?;

    let saved = upgrade_with_a_failure(&cluster).await?;
    restore(&cluster, &saved).await
}
