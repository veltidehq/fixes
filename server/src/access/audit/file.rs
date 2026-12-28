//! The file of the export: CSV that a spreadsheet opens without running a formula.

use super::entry::AuditEntry;

const COLUMNS: [&str; 13] = [
    "id",
    "created_at",
    "action",
    "person_id",
    "person_name",
    "person_email",
    "subject_id",
    "subject_name",
    "subject_email",
    // NOTE: the nine names before keep their order, because the scripts of an Admin can read them.
    "run_id",
    "subject_kind",
    "project_id",
    "project_name",
];
/// Without it, Excel reads the file in another character set and shows "Zoë" wrongly.
const BYTE_ORDER_MARK: char = '\u{feff}';
/// A spreadsheet reads a cell that starts with one of these as a formula, also when the cell is in quotes.
const FORMULA_STARTS: [char; 11] = ['=', '+', '-', '@', '\t', '\r', '\n', '＝', '＋', '－', '＠'];
/// Where Excel uses `;` between cells, it can start a new cell after each of these inside a value.
const SEPARATORS: [char; 4] = [';', '\t', '\r', '\n'];

/// A header row, then one row for each entry.
pub fn of(entries: &[AuditEntry]) -> String {
    let mut file = String::from(BYTE_ORDER_MARK);
    add_row(&mut file, COLUMNS);
    for entry in entries {
        let (person, subject) = (entry.person.as_ref(), entry.subject.as_ref());
        let project = entry.project.as_ref();
        let person_id = person.map(|person| person.id.to_string());
        let subject_id = subject.map(|subject| subject.id.to_string());
        let run_id = entry.run.as_ref().map(|run| run.id.to_string());
        let project_id = project.map(|project| project.id.to_string());
        let row: [&str; COLUMNS.len()] = [
            &entry.id.to_string(),
            &entry.created_at,
            &entry.action,
            person_id.as_deref().unwrap_or_default(),
            person.map_or("", |person| person.name.as_str()),
            person
                .and_then(|person| person.email.as_deref())
                .unwrap_or_default(),
            subject_id.as_deref().unwrap_or_default(),
            subject.map_or("", |subject| subject.name.as_str()),
            subject
                .and_then(|subject| subject.email.as_deref())
                .unwrap_or_default(),
            run_id.as_deref().unwrap_or_default(),
            subject.map_or("", |subject| subject.kind.as_str()),
            project_id.as_deref().unwrap_or_default(),
            project.map_or("", |project| project.name.as_str()),
        ];
        add_row(&mut file, row);
    }
    file
}

fn add_row(file: &mut String, row: [&str; COLUMNS.len()]) {
    for (position, text) in row.into_iter().enumerate() {
        file.push_str(if position == 0 { "\"" } else { ",\"" });
        file.push_str(&without_formulas(text).replace('"', "\"\""));
        file.push('"');
    }
    file.push_str("\r\n");
}

/// Puts a `'` before each place where a spreadsheet can start a formula. Each other text stays as it is.
fn without_formulas(text: &str) -> String {
    let mut safe = String::with_capacity(text.len() + 1);
    if starts_a_formula(text) {
        safe.push('\'');
    }
    let mut signs = text.chars();
    while let Some(sign) = signs.next() {
        safe.push(sign);
        let rest = signs.as_str();
        // CRLF is one line break.
        let is_whole = !(sign == '\r' && rest.starts_with('\n'));
        if is_whole && SEPARATORS.contains(&sign) && starts_a_formula(rest) {
            safe.push('\'');
        }
    }
    safe
}

/// Also behind spaces or quotes, which a spreadsheet can drop.
fn starts_a_formula(cell: &str) -> bool {
    let is_dropped =
        |sign: char| sign == '"' || (sign.is_whitespace() && !FORMULA_STARTS.contains(&sign));
    cell.trim_start_matches(is_dropped)
        .starts_with(FORMULA_STARTS)
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::super::entry::{AuditProject, AuditRun, AuditSubject, Party};
    use super::*;

    const HEADER: &str = "\u{feff}\"id\",\"created_at\",\"action\",\"person_id\",\"person_name\",\"person_email\",\"subject_id\",\"subject_name\",\"subject_email\",\"run_id\",\"subject_kind\",\"project_id\",\"project_name\"\r\n";

    fn party(name: &str, email: Option<&str>) -> Party {
        Party {
            id: Uuid::nil(),
            name: name.to_owned(),
            email: email.map(str::to_owned),
        }
    }

    fn changed(id: u128, name: &str, email: Option<&str>) -> AuditSubject {
        AuditSubject {
            kind: "person".to_owned(),
            id: Uuid::from_u128(id),
            name: name.to_owned(),
            email: email.map(str::to_owned),
        }
    }

    /// An entry of Ada about the install.
    fn entry(action: &str) -> AuditEntry {
        AuditEntry {
            id: Uuid::from_u128(1),
            created_at: "2020-03-10T12:00:00.000000Z".to_owned(),
            action: action.to_owned(),
            person: Some(Party {
                id: Uuid::from_u128(2),
                ..party("Ada Lovelace", Some("ada@example.com"))
            }),
            run: None,
            subject: None,
            project: None,
        }
    }

    #[test]
    fn a_file_without_entries_has_only_the_header() {
        assert_eq!(of(&[]), HEADER);
    }

    #[test]
    fn each_cell_is_in_its_own_column() {
        const START: &str =
            r#""00000000-0000-0000-0000-000000000001","2020-03-10T12:00:00.000000Z""#;
        const ADA: &str =
            r#""00000000-0000-0000-0000-000000000002","Ada Lovelace","ada@example.com""#;
        const PROJECT: &str = r#""00000000-0000-0000-0000-000000000004","Billing""#;
        let project = || {
            Some(AuditProject {
                id: Uuid::from_u128(4),
                name: "Billing".to_owned(),
            })
        };
        let of_a_person = AuditEntry {
            subject: Some(changed(3, "Grace Hopper", Some("grace@example.com"))),
            ..entry("role_taken")
        };
        let of_a_project = AuditEntry {
            subject: Some(AuditSubject {
                kind: "project".to_owned(),
                ..changed(4, "Billing", None)
            }),
            project: project(),
            ..entry("project_added")
        };
        // Its person has empty cells, and so has an object that is not there.
        let of_a_run = AuditEntry {
            person: None,
            run: Some(AuditRun {
                id: Uuid::from_u128(5),
            }),
            project: project(),
            ..entry("project_limits_changed")
        };
        for (entry, cells) in [
            (
                of_a_person,
                format!(
                    r#""role_taken",{ADA},"00000000-0000-0000-0000-000000000003","Grace Hopper","grace@example.com","","person","","""#
                ),
            ),
            (
                of_a_project,
                format!(r#""project_added",{ADA},{PROJECT},"","","project",{PROJECT}"#),
            ),
            (
                entry("model_changed"),
                format!(r#""model_changed",{ADA},"","","","","","","""#),
            ),
            (
                of_a_run,
                format!(
                    r#""project_limits_changed","","","","","","","00000000-0000-0000-0000-000000000005","",{PROJECT}"#
                ),
            ),
        ] {
            assert_eq!(of(&[entry]), format!("{HEADER}{START},{cells}\r\n"));
        }
    }

    #[test]
    fn a_cell_cannot_end_early_or_start_a_formula() {
        const ID: &str = "00000000-0000-0000-0000-000000000000";
        for (name, email, cells) in [
            ("Zoë", None, r#""Zoë","""#),
            (
                "Ada \"A\", PhD",
                Some("a@example.com"),
                r#""Ada ""A"", PhD","a@example.com""#,
            ),
            ("one\r\ntwo", None, "\"one\r\ntwo\",\"\""),
            (
                "=1+1",
                Some("+1@example.com"),
                r#""'=1+1","'+1@example.com""#,
            ),
            ("-1", Some("@x"), r#""'-1","'@x""#),
            ("\tx", Some("\rx"), "\"'\tx\",\"'\rx\""),
            ("=\"x\"", None, r#""'=""x""","""#),
            ("a=b", None, r#""a=b","""#),
            (" =1", Some("\"=1"), r#""' =1","'""=1""#),
            (" a=b", None, r#"" a=b","""#),
            ("\nx", Some("＝1"), "\"'\nx\",\"'＝1\""),
            ("＋1", Some("－1"), r#""'＋1","'－1""#),
            ("＠x", None, r#""'＠x","""#),
            // Excel can split a value at these, and then the rest starts a cell.
            ("a;=1", Some("a;b;-1"), r#""a;'=1","a;b;'-1""#),
            ("a\t@x", Some("a\n+1"), "\"a\t'@x\",\"a\n'+1\""),
            ("a\r=1", Some("a\r\n=1"), "\"a\r'=1\",\"a\r\n'=1\""),
            (
                "a;  =1",
                Some("a;\u{a0}＝1"),
                "\"a;'  =1\",\"a;'\u{a0}＝1\"",
            ),
            ("a;\"=1\"", None, r#""a;'""=1""","""#),
            ("a; b=c", Some("x;y"), r#""a; b=c","x;y""#),
        ] {
            let entry = || AuditEntry {
                id: Uuid::nil(),
                created_at: "2020-03-10T12:00:00.000000Z".to_owned(),
                action: "role_given".to_owned(),
                person: Some(party(name, email)),
                run: None,
                subject: Some(changed(0, name, email)),
                project: Some(AuditProject {
                    id: Uuid::nil(),
                    name: name.to_owned(),
                }),
            };
            // The name of the Project is the same text, without the cell of the address.
            let (project, _) = cells.rsplit_once(",\"").unwrap();
            let row = format!(
                "\"{ID}\",\"2020-03-10T12:00:00.000000Z\",\"role_given\",\"{ID}\",{cells},\"{ID}\",{cells},\"\",\"person\",\"{ID}\",{project}\r\n"
            );
            let two = format!("{HEADER}{row}{row}");
            assert_eq!(of(&[entry(), entry()]), two, "{name}");
        }
    }
}
