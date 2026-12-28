//! The list and the file have exactly the entries that match the filter, the newest first.

use serde_json::{Value, json};
use url::form_urlencoded::Serializer;
use uuid::Uuid;

use super::{ENTRIES, EXPORT};
use crate::identity_provider::Person;
use crate::people_access::{end, signed_in};
use crate::running_fixes::Browser;
use crate::{ADA, Install, TestResult, install};

const HEADER: [&str; 13] = [
    "id",
    "created_at",
    "action",
    "person_id",
    "person_name",
    "person_email",
    "subject_id",
    "subject_name",
    "subject_email",
    "run_id",
    "subject_kind",
    "project_id",
    "project_name",
];
const ACTIONS: [&str; 3] = ["role_given", "role_taken", "first_admin_named"];
/// `FROM` is in the filter, and `UNTIL` is not.
const FROM: &str = "2020-03-10T12:00:00.000000Z";
const UNTIL: &str = "2020-03-20T12:00:00.000000Z";
/// 25 entries are from this time on, as many as a page has.
const FULL_PAGE_FROM: &str = "2020-03-09T12:00:00.000000Z";
/// 26 entries are from this time on.
const TWO_PAGES_FROM: &str = "2020-03-08T12:00:00.000000Z";
/// The entry of the sign-in in the test is newer than each entry that the test adds.
const NOW: &str = "9999";

/// The words of the people who are only in the record, for the search in the log.
const ADA_BYRON: Person = Person {
    subject: "only-in-the-record-1",
    email: Some("byron@example.com"),
    email_verified: None,
    name: Some("Ada Byron"),
};
const HEDY: Person = Person {
    subject: "only-in-the-record-2",
    email: None,
    email_verified: None,
    name: Some("Hedy Lamarr"),
};

#[derive(Clone, Debug, PartialEq)]
struct Party {
    id: String,
    name: &'static str,
    email: Option<&'static str>,
}

impl Party {
    /// A person who never signed in. An entry needs no row of the person.
    fn new(number: u8, name: &'static str, email: Option<&'static str>) -> Self {
        let id = format!("019b0000-0000-7000-8000-0000000000{number:02x}");
        Self { id, name, email }
    }

    fn json(&self) -> Value {
        json!({"id": self.id, "name": self.name, "email": self.email})
    }

    /// The same person as the object of an entry.
    fn as_subject(&self) -> Value {
        let mut subject = self.json();
        subject["kind"] = json!("person");
        subject
    }
}

/// An entry that the test expects in the record.
#[derive(Clone, Debug)]
struct Row {
    id: String,
    /// Always with 6 digits after the second and `Z`, so the order of the texts is the order of the times.
    at: String,
    action: &'static str,
    by: Party,
    of: Party,
}

/// A filter, what says whether an entry matches it, and the number of entries that match.
type Case<'a> = (
    Vec<(&'a str, &'a str)>,
    Box<dyn Fn(&Row) -> bool + 'a>,
    usize,
);

/// Names and addresses that a CSV file or a spreadsheet can read wrongly.
fn subjects() -> [Party; 5] {
    [
        Party::new(0x0a, "Zoë \"Zed\" O'Hara, PhD", Some("zoe@example.com")),
        Party::new(
            0x0b,
            "=HYPERLINK(\"https://evil.example\")",
            Some("+15550100@example.com"),
        ),
        Party::new(0x0c, "-2+3", None),
        Party::new(0x0d, "@SUM(A1)\r\nsecond line", None),
        Party::new(0x0e, "\tTabbed", Some("\rreturn@example.com")),
    ]
}

/// 32 entries of March 2020: one each day at 12:00, and two that are 1 µs before `FROM` and `UNTIL`.
fn earlier_entries(actors: &[Party; 3]) -> Vec<Row> {
    let subjects = subjects();
    let mut rows: Vec<Row> = (0..30_usize)
        .map(|number| Row {
            id: String::new(),
            at: format!("2020-03-{:02}T12:00:00.000000Z", number + 1),
            action: ACTIONS[number % 3],
            by: actors[(number / 3) % 3].clone(),
            of: subjects[number % 5].clone(),
        })
        .collect();
    for (day, by, of) in [
        (10, &actors[1], &subjects[0]),
        (20, &actors[2], &subjects[1]),
    ] {
        rows.push(Row {
            id: String::new(),
            at: format!("2020-03-{day}T11:59:59.999999Z"),
            action: ACTIONS[day / 10 - 1],
            by: by.clone(),
            of: of.clone(),
        });
    }
    // A newer entry has a smaller ID, so an order by the ID is not the order by the time.
    for (number, row) in rows.iter_mut().enumerate() {
        row.id = format!("019b0000-0000-7000-9000-0000000000{:02x}", 99 - number);
    }
    rows
}

async fn add(install: &Install, row: &Row) -> TestResult {
    let added = sqlx::query(
        "INSERT INTO access.audit_entries (id, created_at, action, person_id, person_name,
             person_email, subject_kind, subject_id, subject_name, subject_email)
         VALUES ($1::uuid, $2::timestamptz, $3, $4::uuid, $5, $6, 'person', $7::uuid, $8, $9)",
    )
    .bind(&row.id)
    .bind(&row.at)
    .bind(row.action)
    .bind(&row.by.id)
    .bind(row.by.name)
    .bind(row.by.email)
    .bind(&row.of.id)
    .bind(row.of.name)
    .bind(row.of.email);
    assert_eq!(
        added
            .execute(&install.fixes.database)
            .await?
            .rows_affected(),
        1
    );
    Ok(())
}

pub(super) fn address(path: &str, filter: &[(&str, &str)]) -> String {
    if filter.is_empty() {
        return path.to_owned();
    }
    let query = Serializer::new(String::new()).extend_pairs(filter).finish();
    format!("{path}?{query}")
}

/// Each page of the list for a filter, as Next page opens them.
async fn pages(browser: &mut Browser, filter: &[(&str, &str)]) -> TestResult<Vec<Value>> {
    let mut pages: Vec<Value> = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let mut filter = filter.to_vec();
        if let Some(cursor) = &cursor {
            filter.push(("cursor", cursor.as_str()));
        }
        let answer = browser.get(&address(ENTRIES, &filter)).await?;
        assert_eq!(answer.status, 200, "{filter:?}: {answer:?}");
        assert_eq!(answer.header("cache-control"), Some("no-store"));
        let page = answer.json()?;
        let mut fields: Vec<_> = page.as_object().into_iter().flatten().collect();
        fields.sort_unstable_by_key(|(name, _)| name.as_str());
        let names: Vec<_> = fields.iter().map(|(name, _)| name.as_str()).collect();
        let expected = ["audit_entries", "next_cursor", "people", "projects"];
        assert_eq!(names, expected, "{page}");
        cursor = page["next_cursor"].as_str().map(str::to_owned);
        assert_eq!(cursor.is_none(), page["next_cursor"].is_null(), "{page}");
        pages.push(page);
        if cursor.is_none() {
            return Ok(pages);
        }
        assert!(pages.len() < 3, "the third page names one more page");
    }
}

pub(super) fn entries_of(page: &Value) -> &[Value] {
    page["audit_entries"].as_array().map_or(&[], Vec::as_slice)
}

/// A cell of the file: always in quotes, and with `'` before a sign that starts a formula in a spreadsheet.
fn cell(text: &str) -> String {
    let starts_a_formula = text.starts_with(['=', '+', '-', '@', '\t', '\r']);
    let guard = if starts_a_formula { "'" } else { "" };
    format!("\"{guard}{}\"", text.replace('"', "\"\""))
}

/// The whole file for these entries. `times` has the time of each entry as the list gives it.
fn file_of(rows: &[&Row], times: &[String]) -> String {
    // The byte order mark, without which Excel reads the file in another character set.
    let mut file = "\u{feff}".to_owned() + &HEADER.map(cell).join(",") + "\r\n";
    for (row, time) in rows.iter().zip(times) {
        let (by, of) = (&row.by, &row.of);
        let cells = [
            &row.id,
            time,
            row.action,
            &by.id,
            by.name,
            by.email.unwrap_or(""),
            &of.id,
            of.name,
            of.email.unwrap_or(""),
            "",
            "person",
            "",
            "",
        ];
        file += &(cells.map(cell).join(",") + "\r\n");
    }
    file
}

#[tokio::test]
async fn container_the_file_has_exactly_the_entries_that_match() -> TestResult {
    let install = install("audit_file", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    // An order by the bytes, because most databases ignore capitals, and then a mistake in the order of the names is hidden.
    sqlx::query("ALTER TABLE access.audit_entries ALTER person_name TYPE text COLLATE \"C\"")
        .execute(&install.fixes.database)
        .await?;
    let own: Vec<String> = sqlx::query_scalar("SELECT id::text FROM access.audit_entries")
        .fetch_all(&install.fixes.database)
        .await?;
    let [own_id] = &own[..] else {
        return Err(format!("not one entry after the sign-in: {own:?}").into());
    };
    let ada_now = Party {
        id: ada_id.clone(),
        name: "Ada Lovelace",
        email: Some("ada@example.com"),
    };
    let ada_earlier = Party {
        name: "Ada Byron",
        email: Some("byron@example.com"),
        ..ada_now.clone()
    };
    let grace_earlier = Party::new(1, "Grace Murray", Some("murray@example.com"));
    // A small letter, which comes after each capital letter in an order by the bytes.
    let grace = Party::new(1, "grace hopper", Some("grace@example.com"));
    let hedy = Party::new(2, "Hedy Lamarr", None);
    let mut rows = earlier_entries(&[ada_earlier, grace_earlier, hedy.clone()]);
    // Only the newest entry has this name, and an earlier one has a larger ID.
    let of_grace = rows.iter_mut().filter(|row| row.by.id == grace.id);
    let newest = of_grace.max_by(|one, other| one.at.cmp(&other.at));
    newest.ok_or("Grace has no entry")?.by = grace.clone();
    for row in &rows {
        add(&install, row).await?;
    }
    rows.push(Row {
        id: own_id.clone(),
        at: NOW.to_owned(),
        action: "first_admin_named",
        by: ada_now.clone(),
        of: ada_now.clone(),
    });
    // The newest first.
    rows.sort_by(|one, other| other.at.cmp(&one.at));
    let nobody = Uuid::now_v7().to_string();
    let only_subject = subjects()[0].id.clone();
    let is_between = |row: &Row| FROM <= row.at.as_str() && row.at.as_str() < UNTIL;

    let cases: Vec<Case> = vec![
        (vec![], Box::new(|_: &Row| true), 33),
        // The person who did it. The subject of an entry does not count.
        (
            vec![("person_id", ada_id.as_str())],
            Box::new(|row: &Row| row.by.id == ada_id),
            13,
        ),
        (
            vec![("person_id", hedy.id.as_str())],
            Box::new(|row: &Row| row.by == hedy),
            10,
        ),
        (
            vec![("person_id", only_subject.as_str())],
            Box::new(|_: &Row| false),
            0,
        ),
        (
            vec![("person_id", nobody.as_str())],
            Box::new(|_: &Row| false),
            0,
        ),
        (
            vec![("action", "role_given")],
            Box::new(|row: &Row| row.action == "role_given"),
            11,
        ),
        (
            vec![("action", "role_taken,first_admin_named")],
            Box::new(|row: &Row| row.action != "role_given"),
            22,
        ),
        // The same action two times counts one time.
        (
            vec![("action", "role_given,role_given")],
            Box::new(|row: &Row| row.action == "role_given"),
            11,
        ),
        (
            vec![("from", FROM)],
            Box::new(|row: &Row| FROM <= row.at.as_str()),
            23,
        ),
        // One full page, without a next one.
        (
            vec![("from", FULL_PAGE_FROM)],
            Box::new(|row: &Row| FULL_PAGE_FROM <= row.at.as_str()),
            25,
        ),
        // The second page has the filter too.
        (
            vec![("from", TWO_PAGES_FROM)],
            Box::new(|row: &Row| TWO_PAGES_FROM <= row.at.as_str()),
            26,
        ),
        (
            vec![("until", UNTIL)],
            Box::new(|row: &Row| row.at.as_str() < UNTIL),
            21,
        ),
        (
            vec![("from", FROM), ("until", UNTIL)],
            Box::new(is_between),
            11,
        ),
        // The same moments with other offsets and without the digits after the second.
        (
            vec![
                ("from", "2020-03-10T13:00:00+01:00"),
                ("until", "2020-03-20T06:30:00-05:30"),
            ],
            Box::new(is_between),
            11,
        ),
        (
            vec![("from", UNTIL), ("until", FROM)],
            Box::new(|_: &Row| false),
            0,
        ),
        (
            vec![("from", FROM), ("until", FROM)],
            Box::new(|_: &Row| false),
            0,
        ),
        (
            vec![
                ("person_id", grace.id.as_str()),
                ("action", "role_given,role_taken"),
                ("from", FROM),
                ("until", UNTIL),
            ],
            Box::new(|row: &Row| {
                row.by.id == grace.id && row.action != "first_admin_named" && is_between(row)
            }),
            2,
        ),
    ];

    // First, so that a mistake in the entries of this test does not look like a mistake of Fixes.
    for (filter, matches, number) in &cases {
        let matching = rows.iter().filter(|row| matches(row)).count();
        assert_eq!(matching, *number, "the test has other entries: {filter:?}");
    }

    // Each person who did something, one time, with the name of the newest entry, in the order of the names.
    let people = json!([ada_now.json(), grace.json(), hedy.json()]);
    for (filter, matches, _) in &cases {
        let expected: Vec<&Row> = rows.iter().filter(|row| matches(row)).collect();
        let pages = pages(&mut ada, filter).await?;
        let sizes: Vec<_> = pages.iter().map(|page| entries_of(page).len()).collect();
        let full_pages = vec![25; expected.len() / 25];
        let last_page = expected.len() % 25;
        let expected_sizes = if last_page > 0 || expected.is_empty() {
            [full_pages, vec![last_page]].concat()
        } else {
            full_pages
        };
        assert_eq!(sizes, expected_sizes, "{filter:?}");
        let listed: Vec<&Value> = pages.iter().flat_map(entries_of).collect();
        let mut times = Vec::new();
        for (entry, row) in listed.iter().zip(&expected) {
            let time = entry["created_at"].as_str().ok_or("no created_at")?;
            let same = json!({
                "id": row.id, "created_at": time, "action": row.action,
                "person": row.by.json(), "run": null, "subject": row.of.as_subject(), "project": null,
            });
            assert_eq!(**entry, same, "{filter:?}");
            times.push(time.to_owned());
        }
        assert_eq!(listed.len(), expected.len(), "{filter:?}");
        for page in &pages {
            assert_eq!(
                page["people"], people,
                "the people do not depend on the filter"
            );
        }

        let file = ada.get(&address(EXPORT, filter)).await?;
        assert_eq!(file.status, 200, "{filter:?}: {file:?}");
        assert_eq!(file.header("content-type"), Some("text/csv; charset=utf-8"));
        assert_eq!(file.header("cache-control"), Some("no-store"));
        let attachment = file.header("content-disposition");
        let expected_name = "attachment; filename=\"fixes-audit-record.csv\"";
        assert_eq!(attachment, Some(expected_name));
        assert_eq!(file.body, file_of(&expected, &times), "{filter:?}");

        if filter.is_empty() {
            // Each time is in UTC with 6 digits after the second, and PostgreSQL reads it as the moment of the entry.
            let is_exact = |time: &String| time.len() == 27 && time.ends_with('Z');
            assert!(times.iter().all(is_exact), "{times:?}");
            let ids: Vec<&str> = expected.iter().map(|row| row.id.as_str()).collect();
            let same: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM unnest($1::text[], $2::text[]) AS listed (id, at)
                 JOIN access.audit_entries AS entry
                 ON entry.id = listed.id::uuid AND entry.created_at = listed.at::timestamptz",
            )
            .bind(&ids)
            .bind(&times)
            .fetch_one(&install.fixes.database)
            .await?;
            assert_eq!(same, 33);
            // Without the entry of the sign-in, whose time the test does not know.
            let listed: Vec<_> = times[1..].iter().map(|time| second_of(time)).collect();
            let added: Vec<_> = expected[1..].iter().map(|row| second_of(&row.at)).collect();
            assert_eq!(listed, added);
        }
    }
    for path in [ENTRIES, EXPORT] {
        let head = ada.send("HEAD", path, None).await?;
        assert_eq!((head.status, head.body.as_str()), (200, ""), "{path}");
    }
    end(install, &[&ada], &[ADA, ADA_BYRON, HEDY]).await
}

/// The date, the hour, the minute and the second, with which each RFC 3339 text starts.
fn second_of(time: &str) -> &str {
    time.get(..19).unwrap_or(time)
}
