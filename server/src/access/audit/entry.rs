//! One entry: its row in PostgreSQL, and its form in the list and in the file.

use jiff::Timestamp;
use serde::Serialize;
use sqlx::FromRow;
use uuid::Uuid;

/// A person as an entry keeps it.
#[derive(Debug, Serialize)]
pub struct Party {
    pub id: Uuid,
    pub name: String,
    pub email: Option<String>,
}

/// Only its ID, because a Run has no name.
#[derive(Debug, Serialize)]
pub struct AuditRun {
    pub id: Uuid,
}

/// What a change is about.
#[derive(Debug, Serialize)]
pub struct AuditSubject {
    /// `person` or `project`.
    pub kind: String,
    pub id: Uuid,
    pub name: String,
    /// Only a person can have one.
    pub email: Option<String>,
}

/// A Project as an entry keeps it.
#[derive(Debug, Serialize)]
pub struct AuditProject {
    pub id: Uuid,
    pub name: String,
}

/// The doer is a person or a Run. The database refuses both and nobody.
#[derive(Debug, Serialize)]
pub struct AuditEntry {
    pub id: Uuid,
    /// In UTC, the same text in the list and in the file.
    pub created_at: String,
    pub action: String,
    pub person: Option<Party>,
    pub run: Option<AuditRun>,
    /// `None` for a change of the install.
    pub subject: Option<AuditSubject>,
    pub project: Option<AuditProject>,
}

#[derive(FromRow)]
pub struct Row {
    pub id: Uuid,
    pub created_at: jiff_sqlx::Timestamp,
    action: String,
    person_id: Option<Uuid>,
    person_name: Option<String>,
    person_email: Option<String>,
    run_id: Option<Uuid>,
    subject_kind: Option<String>,
    subject_id: Option<Uuid>,
    subject_name: Option<String>,
    subject_email: Option<String>,
    project_id: Option<Uuid>,
    project_name: Option<String>,
}

impl From<Row> for AuditEntry {
    fn from(row: Row) -> Self {
        // The database refuses half a person, half an object and half a Project.
        let person = row.person_id.zip(row.person_name);
        let subject = row.subject_kind.zip(row.subject_id).zip(row.subject_name);
        let project = row.project_id.zip(row.project_name);
        Self {
            id: row.id,
            created_at: format!("{:.6}", Timestamp::from(row.created_at)),
            action: row.action,
            person: person.map(|(id, name)| Party {
                id,
                name,
                email: row.person_email,
            }),
            run: row.run_id.map(|id| AuditRun { id }),
            subject: subject.map(|((kind, id), name)| AuditSubject {
                kind,
                id,
                name,
                email: row.subject_email,
            }),
            project: project.map(|(id, name)| AuditProject { id, name }),
        }
    }
}

/// The columns of an entry of a person, for the tests of this module. `kind` is the kind of its object.
#[cfg(test)]
pub fn row_of_a_person(email: Option<&str>, kind: Option<&str>) -> Row {
    use jiff_sqlx::ToSqlx;

    let is_project = kind == Some("project");
    let subject = Uuid::now_v7();
    let name = if is_project {
        "Billing"
    } else {
        "Grace Hopper"
    };
    Row {
        id: Uuid::now_v7(),
        created_at: Timestamp::constant(1_583_841_600, 0).to_sqlx(),
        action: super::Action::RoleGiven.name().to_owned(),
        person_id: Some(Uuid::now_v7()),
        person_name: Some("Ada Lovelace".to_owned()),
        person_email: email.map(str::to_owned),
        run_id: None,
        subject_kind: kind.map(str::to_owned),
        subject_id: kind.map(|_| subject),
        subject_name: kind.map(|_| name.to_owned()),
        subject_email: email.filter(|_| kind == Some("person")).map(str::to_owned),
        project_id: is_project.then_some(subject),
        project_name: is_project.then(|| name.to_owned()),
    }
}

/// The same entry with a Run as the doer.
#[cfg(test)]
pub fn row_of_a_run(run: Uuid) -> Row {
    Row {
        person_id: None,
        person_name: None,
        person_email: None,
        run_id: Some(run),
        ..row_of_a_person(None, Some("project"))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn an_entry_has_its_doer_its_object_its_project_and_a_time_with_6_digits() {
        let ada = Some("ada@example.com");
        for kind in [Some("person"), Some("project"), None] {
            let row = row_of_a_person(ada, kind);
            let (id, person, subject) = (row.id, row.person_id, row.subject_id);
            let subject = match kind {
                Some("person") => {
                    json!({"kind": "person", "id": subject, "name": "Grace Hopper", "email": ada})
                }
                Some(_) => {
                    json!({"kind": "project", "id": subject, "name": "Billing", "email": null})
                }
                None => Value::Null,
            };
            let project = json!({"id": subject["id"], "name": "Billing"});
            let expected = json!({
                "id": id, "created_at": "2020-03-10T12:00:00.000000Z", "action": "role_given",
                "person": {"id": person, "name": "Ada Lovelace", "email": ada}, "run": null,
                "subject": subject,
                "project": if kind == Some("project") { project } else { Value::Null },
            });
            assert_eq!(json!(AuditEntry::from(row)), expected, "{kind:?}");
        }
    }

    #[test]
    fn an_entry_of_a_run_has_no_person() {
        let run = Uuid::now_v7();
        let entry = json!(AuditEntry::from(row_of_a_run(run)));
        assert_eq!(entry["person"], Value::Null);
        assert_eq!(entry["run"], json!({"id": run}));
        assert_eq!(entry["project"]["name"], "Billing");
    }
}
