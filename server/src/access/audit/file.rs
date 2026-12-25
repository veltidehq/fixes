//! The file of the export: CSV that a spreadsheet opens without running a formula.

use super::entries::AuditEntry;

const COLUMNS: [&str; 9] = [
    "id",
    "created_at",
    "action",
    "person_id",
    "person_name",
    "person_email",
    "subject_id",
    "subject_name",
    "subject_email",
];
/// Without it, Excel reads the file in another character set and shows "Zoë" wrongly.
const BYTE_ORDER_MARK: char = '\u{feff}';
/// A spreadsheet reads a cell that starts with one of these as a formula, also when the cell is in quotes.
const FORMULA_STARTS: [char; 6] = ['=', '+', '-', '@', '\t', '\r'];

/// A header row, then one row for each entry.
pub fn of(entries: &[AuditEntry]) -> String {
    let mut file = String::from(BYTE_ORDER_MARK);
    add_row(&mut file, COLUMNS);
    for entry in entries {
        let (person, subject) = (&entry.person, &entry.subject);
        let row = [
            &entry.id.to_string(),
            &entry.created_at,
            &entry.action,
            &person.id.to_string(),
            &person.name,
            person.email.as_deref().unwrap_or_default(),
            &subject.id.to_string(),
            &subject.name,
            subject.email.as_deref().unwrap_or_default(),
        ];
        add_row(&mut file, row);
    }
    file
}

fn add_row(file: &mut String, row: [&str; COLUMNS.len()]) {
    for (position, text) in row.into_iter().enumerate() {
        file.push_str(if position == 0 { "\"" } else { ",\"" });
        if text.starts_with(FORMULA_STARTS) {
            file.push('\'');
        }
        file.push_str(&text.replace('"', "\"\""));
        file.push('"');
    }
    file.push_str("\r\n");
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::super::entries::Party;
    use super::*;

    const HEADER: &str = "\u{feff}\"id\",\"created_at\",\"action\",\"person_id\",\"person_name\",\"person_email\",\"subject_id\",\"subject_name\",\"subject_email\"\r\n";

    fn party(name: &str, email: Option<&str>) -> Party {
        Party {
            id: Uuid::nil(),
            name: name.to_owned(),
            email: email.map(str::to_owned),
        }
    }

    #[test]
    fn a_file_without_entries_has_only_the_header() {
        assert_eq!(of(&[]), HEADER);
    }

    #[test]
    fn each_cell_is_in_its_own_column() {
        let entry = AuditEntry {
            id: Uuid::from_u128(1),
            created_at: "2020-03-10T12:00:00.000000Z".to_owned(),
            action: "role_taken".to_owned(),
            person: Party {
                id: Uuid::from_u128(2),
                ..party("Ada Lovelace", Some("ada@example.com"))
            },
            subject: Party {
                id: Uuid::from_u128(3),
                ..party("Grace Hopper", Some("grace@example.com"))
            },
        };
        let row = concat!(
            r#""00000000-0000-0000-0000-000000000001","2020-03-10T12:00:00.000000Z","role_taken","#,
            r#""00000000-0000-0000-0000-000000000002","Ada Lovelace","ada@example.com","#,
            r#""00000000-0000-0000-0000-000000000003","Grace Hopper","grace@example.com""#,
            "\r\n"
        );
        assert_eq!(of(&[entry]), format!("{HEADER}{row}"));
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
        ] {
            let entry = || AuditEntry {
                id: Uuid::nil(),
                created_at: "2020-03-10T12:00:00.000000Z".to_owned(),
                action: "role_given".to_owned(),
                person: party(name, email),
                subject: party(name, email),
            };
            let row = format!(
                "\"{ID}\",\"2020-03-10T12:00:00.000000Z\",\"role_given\",\"{ID}\",{cells},\"{ID}\",{cells}\r\n"
            );
            let two = format!("{HEADER}{row}{row}");
            assert_eq!(of(&[entry(), entry()]), two, "{name}");
        }
    }
}
