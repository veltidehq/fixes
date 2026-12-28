//! Fixes can send GitHub only the calls of one closed list. None of them can merge, approve or write a branch.
//! Limit: this reads text, not Rust syntax. The Code Review reads the functions.

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::Path;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

/// Each address in `calls.rs`, with `{}` for each value. A new one needs a reason why it cannot change a branch.
const ADDRESSES: [&str; 5] = [
    "/app",
    "/app-manifests/{}/conversions",
    "/app/installations",
    "/app/installations/{}/access_tokens",
    "/installation/repositories",
];
/// Other texts with a `/`: the two forms of the API address, and the types of the answer and the body.
const OTHER_TEXTS: [&str; 6] = [
    "https://api.github.com",
    "https://github.com",
    "/api/v3",
    "{}/api/v3",
    "application/vnd.github+json",
    "application/json",
];
/// What sends a request, or makes a client that can.
const SENDS: [&str; 7] = [
    "reqwest",
    ".send(",
    ".execute(",
    "builder(",
    "secrets::client",
    "Octocrab",
    "::instance(",
];
/// No file has one of these: they can change something at GitHub, or hide which method goes out.
const METHODS: [&str; 12] = [
    "Method::PUT",
    "Method::PATCH",
    "Method::DELETE",
    ".post(",
    ".put(",
    ".patch(",
    ".delete(",
    "from_bytes",
    "Method::from_str",
    "Method::try_from",
    "parse::<Method>",
    "graphql",
];

/// How a statement goes to the database.
const SQL: &str = ".execute(&mut *transaction)";

/// The code without its comments and its statements for the database.
fn code_of(text: &str) -> String {
    let is_code = |line: &&str| !line.trim_start().starts_with("//");
    let code: Vec<_> = text.lines().filter(is_code).collect();
    code.join("\n").replace(SQL, "")
}

/// A text of the code with `{}` for each named value, and without the query.
fn template(text: &str) -> String {
    let path = text.split('?').next().unwrap_or("");
    let mut parts = path.split('{');
    let mut template = parts.next().unwrap_or("").to_owned();
    for part in parts {
        template += "{}";
        template += part.split_once('}').map_or("", |(_, after)| after);
    }
    template
}

/// Each problem in the files of the module: its name in the folder, and its text.
fn problems(files: &[(String, String)]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut addresses = BTreeSet::new();
    for (file, text) in files {
        let code = code_of(text);
        if file == "calls.rs" {
            let texts = code.split('"').skip(1).step_by(2);
            let texts = texts.filter(|text| text.contains('/')).map(template);
            addresses.extend(texts.filter(|text| !OTHER_TEXTS.contains(&&**text)));
            // A second way to send could go around the list.
            let sends = code.matches(".send()").count();
            if sends != 1 {
                problems.push(format!("{file} has .send() {sends} times"));
            }
        } else {
            let found = SENDS.iter().filter(|sender| code.contains(*sender));
            problems.extend(found.map(|sender| format!("{file} has {sender}")));
        }
        let found = METHODS.iter().filter(|method| code.contains(*method));
        problems.extend(found.map(|method| format!("{file} has {method}")));
    }
    let expected = ADDRESSES.map(str::to_owned).into();
    for address in addresses.symmetric_difference(&expected) {
        let problem = if expected.contains(address) {
            "is not in calls.rs"
        } else {
            "is not in the list of the test"
        };
        problems.push(format!("{address} {problem}"));
    }
    problems
}

/// Each file of the module outside its tests.
fn files_of(folder: &Path, inside: &str) -> TestResult<Vec<(String, String)>> {
    let mut files = Vec::new();
    let entries = fs::read_dir(folder)
        .map_err(|error| format!("the module {} is not there: {error}", folder.display()))?;
    for entry in entries {
        let path = entry?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let name = format!("{inside}{name}");
        if path.is_dir() && !name.ends_with("tests") {
            files.extend(files_of(&path, &format!("{name}/"))?);
        } else if name.ends_with(".rs") && !name.ends_with("tests.rs") {
            files.push((name, fs::read_to_string(&path)?));
        }
    }
    Ok(files)
}

#[test]
fn only_the_closed_list_goes_to_github() -> TestResult {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/github");
    let files = files_of(&folder, "")?;
    assert_eq!(problems(&files), Vec::<String>::new());
    Ok(())
}

#[test]
fn another_call_fails_the_same_check() {
    let good = "/// `/repos/x/merge` is not here.\nconst CALLS: [&str; 5] = [\"/app\", \"/app-manifests/{code}/conversions\",\n \
         \"/app/installations?per_page=100\", \"/app/installations/{id}/access_tokens\",\n \
         \"/installation/repositories\"];\nfn api() { \"{address}/api/v3\" }\nfn go() { client.send() }\n";
    let check = |calls: &str, form: &str| {
        let file = |name: &str, text: &str| (name.to_owned(), text.to_owned());
        problems(&[file("calls.rs", calls), file("form.rs", form)])
    };
    let form = "fn page() { \"<form>\" }\nfn save() { statement.execute(&mut *transaction) }\n";
    assert_eq!(check(good, form), Vec::<String>::new());

    let more = |line: &str| format!("{good}{line}\n");
    for (calls, form, expected) in [
        (
            more("fn merge() { format!(\"/repos/{owner}/{name}/pulls/{number}/merge\") }"),
            form,
            "/repos/{}/{}/pulls/{}/merge is not in the list of the test",
        ),
        (
            more("fn push() { \"repos/x/git/refs\" }"),
            form,
            "repos/x/git/refs is not in the list of the test",
        ),
        (
            more("fn change() { http.post(path, body) }"),
            form,
            "calls.rs has .post(",
        ),
        (
            more("fn again() { client.send() }"),
            form,
            "calls.rs has .send() 2 times",
        ),
        (
            more("fn change() { Method::PATCH }"),
            form,
            "calls.rs has Method::PATCH",
        ),
        (
            more("fn change() { Method::try_from(word) }"),
            form,
            "calls.rs has Method::try_from",
        ),
        (
            good.replace("\"/installation/repositories\"", ""),
            form,
            "/installation/repositories is not in calls.rs",
        ),
        (
            good.to_owned(),
            "fn go() { request.send() }",
            "form.rs has .send(",
        ),
        (
            good.to_owned(),
            "use reqwest::Client;",
            "form.rs has reqwest",
        ),
        (
            good.to_owned(),
            "fn go() { client::builder(address) }",
            "form.rs has builder(",
        ),
        (
            good.to_owned(),
            "fn go() { http.execute(request) }",
            "form.rs has .execute(",
        ),
        (
            good.to_owned(),
            "fn merge() { http.put(address) }",
            "form.rs has .put(",
        ),
    ] {
        assert_eq!(check(&calls, form), [expected]);
    }
    assert_eq!(problems(&[]).len(), ADDRESSES.len());
}
