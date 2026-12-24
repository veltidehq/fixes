//! One database after a change of provider: a person belongs to one issuer.

use crate::{ADA, ADMINS, PEOPLE, TestResult, install};

#[tokio::test]
async fn container_an_admin_of_an_earlier_provider_still_counts() -> TestResult {
    let install = install("earlier_provider", "ada@example.com").await?;
    let before = install.person_after_sign_in(ADA).await?;
    assert_eq!(before["is_admin"], true);
    // After a change of provider, the rows of the earlier one keep its issuer.
    let earlier = "UPDATE access.people SET issuer = 'https://earlier.example'";
    let changed = sqlx::query(earlier).execute(&install.fixes.database);
    assert_eq!(changed.await?.rows_affected(), 1);

    let after = install.person_after_sign_in(ADA).await?;
    assert_ne!(after["id"], before["id"], "another issuer, another person");
    assert_eq!(after["is_admin"], false, "the earlier Admin still counts");
    assert_eq!(install.fixes.number(PEOPLE).await?, 2);

    // The recovery of the README gives the role to the named person of this provider.
    let recover = "UPDATE access.people SET is_admin = false";
    sqlx::query(recover)
        .execute(&install.fixes.database)
        .await?;
    let named = install.person_after_sign_in(ADA).await?;
    assert_eq!(named["id"], after["id"]);
    assert_eq!(named["is_admin"], true);
    assert_eq!(install.fixes.number(ADMINS).await?, 1);
    install.end(&[]).await
}
