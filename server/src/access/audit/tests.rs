//! A module that does an action of the audit record writes entries.
//! Limit: this sees a module without a call, not one missing call in a module. The review of each story checks that.

use std::fs;
use std::path::{Path, PathBuf};

use uuid::Uuid;

/// Each module that does an action of the audit record, with that action.
const MODULES: [(&str, &str); 9] = [
    ("access", "a role change"),
    ("agent", "a change of the model settings"),
    ("approvals", "an approval"),
    ("github", "a connection of a GitHub App"),
    ("projects", "a new Project or a change of its limits"),
    ("publish", "a Fix PR"),
    ("runs", "a Run"),
    ("runtime", "a Runtime action"),
    ("secrets", "a credential change"),
];
/// A module that exists, but whose action comes later: the module, and the story that adds the action.
const NOT_YET: [(&str, &str); 0] = [];
const CALL: &str = "audit::record(";

/// The code of a Rust file without its comments and without the items that only a test build has.
/// ponytail: this reads text, not Rust syntax. A `//` or a brace in a string can hide or show code.
fn code_of(text: &str) -> String {
    let mut code = String::new();
    let mut rest = text;
    while let Some((before, comment)) = rest.split_once("/*") {
        code += before;
        rest = comment.split_once("*/").map_or("", |(_, after)| after);
    }
    code += rest;
    let lines = code
        .lines()
        .map(|line| line.split("//").next().unwrap_or(""));
    let code = lines.collect::<Vec<_>>().join("\n");

    let mut kept = String::new();
    let mut rest = code.as_str();
    while let Some((before, item)) = rest.split_once("#[cfg(test)]") {
        kept += before;
        let end = item.find([';', '{']).unwrap_or(item.len());
        rest = if item[end..].starts_with('{') {
            after_the_block(&item[end..])
        } else {
            item.get(end + 1..).unwrap_or("")
        };
    }
    kept + rest
}

/// What follows the block that starts at the first sign of `text`.
fn after_the_block(text: &str) -> &str {
    let mut depth = 0_usize;
    for (position, sign) in text.char_indices() {
        match sign {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 {
            return &text[position + 1..];
        }
    }
    ""
}

/// Says whether the code of a file calls `audit::record`.
fn calls(file: &Path) -> bool {
    code_of(&fs::read_to_string(file).unwrap()).contains(CALL)
}

/// Says whether a file in `folder` calls `audit::record` outside its tests.
fn has_call(folder: &Path) -> bool {
    let entries = fs::read_dir(folder).unwrap();
    entries.map(|entry| entry.unwrap().path()).any(|path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if path.is_dir() {
            return name != "tests" && has_call(&path);
        }
        name.ends_with(".rs") && name != "tests.rs" && calls(&path)
    })
}

/// Each module in `source` that breaks the rule. A module without a folder and without a file does not exist yet.
fn problems(source: &Path, not_yet: &[(&str, &str)]) -> Vec<String> {
    let mut problems = Vec::new();
    for (module, story) in not_yet {
        if !MODULES.iter().any(|(listed, _)| listed == module) {
            problems.push(format!(
                "{module} (Story {story}) has no action of the audit record"
            ));
        }
    }
    for (module, action) in MODULES {
        // A module is `<module>/`, `<module>.rs`, or both.
        let (folder, file) = (source.join(module), source.join(format!("{module}.rs")));
        if !folder.is_dir() && !file.is_file() {
            continue;
        }
        let later = not_yet.iter().find(|(named, _)| *named == module);
        let writes = (folder.is_dir() && has_call(&folder)) || (file.is_file() && calls(&file));
        match (writes, later) {
            (true, None) | (false, Some(_)) => {}
            (false, None) => problems.push(format!(
                "{module} does {action}, but no code of it calls audit::record"
            )),
            (true, Some((_, story))) => problems.push(format!(
                "{module} writes entries now: remove it and Story {story} from the list"
            )),
        }
    }
    problems
}

/// A source folder of its own for one test, which goes away with it.
struct Planted(PathBuf);

impl Planted {
    fn new(files: &[(&str, &str)]) -> Self {
        let folder = std::env::temp_dir().join(format!("fixes-audit-rule-{}", Uuid::now_v7()));
        for (file, text) in files {
            let file = folder.join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        Self(folder)
    }

    fn problems(files: &[(&str, &str)], not_yet: &[(&str, &str)]) -> Vec<String> {
        let planted = Self::new(files);
        problems(&planted.0, not_yet)
    }
}

impl Drop for Planted {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            println!("the planted folder is still there: {error}");
        }
    }
}

#[test]
fn each_module_with_a_listed_action_writes_entries() {
    let source = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src"));
    assert!(source.join("access").is_dir(), "the check reads no module");
    assert_eq!(problems(source, &NOT_YET), Vec::<String>::new());
}

#[test]
fn a_module_without_a_call_fails_the_same_check() {
    const WRITES: &str = "async fn save(transaction: &mut Tx) {\n    audit::record(transaction, action, by, of).await?;\n}\n";
    let no_call = "secrets does a credential change, but no code of it calls audit::record";
    let none = Vec::<String>::new();

    assert_eq!(Planted::problems(&[("secrets/mod.rs", WRITES)], &[]), none);
    assert_eq!(
        Planted::problems(&[("secrets/store/keys.rs", WRITES)], &[]),
        none
    );
    assert_eq!(Planted::problems(&[("secrets.rs", WRITES)], &[]), none);
    let beside_its_folder = [("secrets.rs", WRITES), ("secrets/keys.rs", "fn key() {}\n")];
    assert_eq!(Planted::problems(&beside_its_folder, &[]), none);
    // Code after an item of the tests counts, as in a `mod.rs` that names its tests first.
    let after_tests = format!(
        "#[cfg(test)]\nmod tests;\n\n#[cfg(test)]\nmod more {{\n    fn one() {{}}\n}}\n\n{WRITES}"
    );
    assert_eq!(
        Planted::problems(&[("secrets/mod.rs", &after_tests)], &[]),
        none
    );
    // A module that does no listed action needs no call.
    assert_eq!(
        Planted::problems(&[("httpapi/mod.rs", "fn route() {}\n")], &[]),
        none
    );

    let in_tests = format!("fn save() {{}}\n\n#[cfg(test)]\nmod tests {{\n    {WRITES}}}\n");
    for (case, files) in [
        ("no call", vec![("secrets/mod.rs", "fn save() {}\n")]),
        (
            "a module of one file",
            vec![("secrets.rs", "fn save() {}\n")],
        ),
        ("no file", vec![("secrets/README.md", WRITES)]),
        (
            "a comment",
            vec![(
                "secrets/mod.rs",
                "// audit::record(transaction)\nfn save() {}\n",
            )],
        ),
        (
            "the documentation",
            vec![(
                "secrets/mod.rs",
                "/// Calls audit::record(transaction).\nfn save() {}\n",
            )],
        ),
        (
            "a long comment",
            vec![(
                "secrets/mod.rs",
                "/* audit::record(\n transaction) */\nfn save() {}\n",
            )],
        ),
        ("a test module", vec![("secrets/mod.rs", in_tests.as_str())]),
        (
            "a file of tests",
            vec![
                ("secrets/mod.rs", "fn save() {}\n"),
                ("secrets/tests.rs", WRITES),
            ],
        ),
        (
            "a folder of tests",
            vec![
                ("secrets/mod.rs", "fn save() {}\n"),
                ("secrets/tests/saving.rs", WRITES),
            ],
        ),
        (
            "another module",
            vec![
                ("secrets/mod.rs", "fn save() {}\n"),
                ("httpapi/mod.rs", WRITES),
            ],
        ),
    ] {
        assert_eq!(Planted::problems(&files, &[]), [no_call], "{case}");
    }

    // A module whose action comes with a later story is named, and only until it writes entries.
    let later = [("secrets", "1.6")];
    assert_eq!(
        Planted::problems(&[("secrets/mod.rs", "fn save() {}\n")], &later),
        none
    );
    let stale = Planted::problems(&[("secrets/mod.rs", WRITES)], &later);
    assert_eq!(
        stale,
        ["secrets writes entries now: remove it and Story 1.6 from the list"]
    );
    let unknown = Planted::problems(&[], &[("httpapi", "1.6")]);
    assert_eq!(
        unknown,
        ["httpapi (Story 1.6) has no action of the audit record"]
    );
    // Each listed module is checked, not only the first one.
    let two = Planted::problems(
        &[
            ("access/mod.rs", WRITES),
            ("runs/mod.rs", "fn start() {}\n"),
        ],
        &[],
    );
    assert_eq!(
        two,
        ["runs does a Run, but no code of it calls audit::record"]
    );
}
