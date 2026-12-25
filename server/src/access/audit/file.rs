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
const FORMULA_STARTS: [char; 11] = ['=', '+', '-', '@', '\t', '\r', '\n', '＝', '＋', '－', '＠'];
/// Where Excel uses `;` between cells, it can start a new cell after each of these inside a value.
const SEPARATORS: [char; 4] = [';', '\t', '\r', '\n'];

/// A header row, then one row for each entry.
pub fn of(entries: &[AuditEntry]) -> String {
    let mut file = String::from(BYTE_ORDER_MARK);
    add_row(&mut file, COLUMNS);
    for entry in entries {
        let (person, subject) = (&entry.person, entry.subject.as_ref());
        let subject_id = subject.map(|subject| subject.id.to_string());
        let row: [&str; COLUMNS.len()] = [
            &entry.id.to_string(),
            &entry.created_at,
            &entry.action,
            &person.id.to_string(),
            &person.name,
            person.email.as_deref().unwrap_or_default(),
            subject_id.as_deref().unwrap_or_default(),
            subject.map_or("", |subject| subject.name.as_str()),
            subject
                .and_then(|subject| subject.email.as_deref())
                .unwrap_or_default(),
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
            subject: Some(Party {
                id: Uuid::from_u128(3),
                ..party("Grace Hopper", Some("grace@example.com"))
            }),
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
    fn an_entry_without_a_changed_person_has_three_empty_cells() {
        let entry = AuditEntry {
            id: Uuid::from_u128(1),
            created_at: "2020-03-10T12:00:00.000000Z".to_owned(),
            action: "model_changed".to_owned(),
            person: party("Ada Lovelace", None),
            subject: None,
        };
        let file = of(&[entry]);
        assert!(
            file.ends_with("\"Ada Lovelace\",\"\",\"\",\"\",\"\"\r\n"),
            "{file}"
        );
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
                person: party(name, email),
                subject: Some(party(name, email)),
            };
            let row = format!(
                "\"{ID}\",\"2020-03-10T12:00:00.000000Z\",\"role_given\",\"{ID}\",{cells},\"{ID}\",{cells}\r\n"
            );
            let two = format!("{HEADER}{row}{row}");
            assert_eq!(of(&[entry(), entry()]), two, "{name}");
        }
    }
}
