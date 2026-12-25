//! AC3 and AC5: Fixes refuses a filter that it cannot read, and the role comes before the filter.

use super::list_and_file::{address, entries_of};
use super::{ENTRIES, EXPORT};
use crate::people_access::{GRACE, end, refusal, signed_in};
use crate::{ADA, TestResult, install};

/// The matrix row "List", error handling: Fixes refuses what it cannot read, and never ignores it.
#[tokio::test]
async fn container_a_filter_that_fixes_cannot_read_is_refused() -> TestResult {
    let install = install("audit_filter", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    let (mut grace, _) = signed_in(&install, GRACE).await?;
    let good_time = "2020-03-10T12:00:00Z";
    let mut wrong: Vec<Vec<(&str, &str)>> = vec![
        vec![("person_id", "")],
        vec![("person_id", "ada")],
        vec![("person_id", &*ada_id), ("person_id", &*ada_id)],
        vec![("action", "")],
        vec![("action", "role_lost")],
        vec![("action", "ROLE_GIVEN")],
        vec![("action", "role_given,")],
        vec![("action", ",role_given")],
        vec![("action", "role_given role_taken")],
        vec![("action", "role_given"), ("action", "role_taken")],
        vec![("project_id", &*ada_id)],
        vec![("limit", "5")],
        vec![("person", &*ada_id)],
        vec![("to", good_time)],
        vec![("cursor", "")],
        vec![("cursor", "x")],
        vec![("person_id", &*ada_id), ("nothing", "")],
    ];
    for name in ["from", "until"] {
        for time in [
            "",
            "2020-03-10",
            "2020-03-10T12:00:00",
            "2020-02-30T12:00:00Z",
            "10 March 2020",
            "1583841600",
        ] {
            wrong.push(vec![(name, time)]);
        }
        wrong.push(vec![(name, good_time), (name, good_time)]);
    }
    let refused = (400, "invalid_request".to_owned());
    let forbidden = (403, "forbidden".to_owned());
    for path in [ENTRIES, EXPORT] {
        for filter in &wrong {
            let address = address(path, filter);
            let answer = ada.get(&address).await?;
            assert_eq!(refusal(&answer), refused, "{address}");
            // AC5: the role comes before the parameters, so a person below the role learns nothing about them.
            let answer = grace.get(&address).await?;
            assert_eq!(refusal(&answer), forbidden, "{address}");
            let head = grace.send("HEAD", &address, None).await?;
            assert_eq!((head.status, head.body.as_str()), (403, ""), "{address}");
        }
        // The same question with each parameter right passes, so each refusal had its own cause.
        let good = [
            ("person_id", &*ada_id),
            ("action", "role_given"),
            ("from", good_time),
            ("until", good_time),
        ];
        let answer = ada.get(&address(path, &good)).await?;
        assert_eq!(answer.status, 200, "{answer:?}");
        let answer = grace.get(&address(path, &good)).await?;
        assert_eq!(refusal(&answer), forbidden, "{path}");
        let mut nobody = install.fixes.browser();
        let answer = nobody.get(&address(path, &good)).await?;
        assert_eq!(refusal(&answer), (401, "signed_out".to_owned()), "{path}");
    }

    // All 30 have the same time, so only the ID says which entries are on the second page.
    let ids = (0..30).map(|number| format!("019b0000-0000-7000-9000-0000000000{number:02x}"));
    for id in ids {
        let added = sqlx::query(
            "INSERT INTO access.audit_entries (id, created_at, action, person_id, person_name, subject_id, subject_name)
             VALUES ($1::uuid, '2020-03-10T12:00:00Z', 'role_given', $2::uuid, 'Ada Lovelace', $2::uuid, 'Ada Lovelace')",
        );
        let added = added.bind(id).bind(&ada_id);
        assert_eq!(
            added
                .execute(&install.fixes.database)
                .await?
                .rows_affected(),
            1
        );
    }
    let first = ada.get(ENTRIES).await?.json()?;
    let cursor = first["next_cursor"].as_str().ok_or("no cursor")?;
    let second = ada.get(&address(ENTRIES, &[("cursor", cursor)])).await?;
    assert_eq!(second.status, 200, "{second:?}");
    assert_eq!(entries_of(&second.json()?).len(), 6);
    // The file is whole, so it has no pages: also a cursor of the list is refused there.
    let file = ada.get(&address(EXPORT, &[("cursor", cursor)])).await?;
    assert_eq!(refusal(&file), refused);
    let half: String = cursor.chars().take(cursor.len() / 2).collect();
    let answer = ada
        .get(&address(ENTRIES, &[("cursor", half.as_str())]))
        .await?;
    assert_eq!(refusal(&answer), refused, "half of a cursor");
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}
