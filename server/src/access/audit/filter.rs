//! The filter of the list and the file, and the place of an entry in the list.
//! Each value that Fixes cannot read is refused: without it, the answer would have too many entries.

use std::collections::BTreeMap;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use jiff::Timestamp;
use uuid::Uuid;

use super::Action;

/// Each parameter of a query with its value. `None` when one is empty or there two times.
pub fn parameters(query: Option<&str>) -> Option<BTreeMap<String, String>> {
    let mut parameters = BTreeMap::new();
    for (name, value) in url::form_urlencoded::parse(query.unwrap_or_default().as_bytes()) {
        if value.is_empty() {
            return None;
        }
        if parameters
            .insert(name.into_owned(), value.into_owned())
            .is_some()
        {
            return None;
        }
    }
    Some(parameters)
}

/// Which entries match. A field without a value permits each entry.
#[derive(Debug, Default, PartialEq)]
pub struct Filter {
    /// The person who did it.
    pub person: Option<Uuid>,
    pub actions: Option<Vec<&'static str>>,
    pub project: Option<Uuid>,
    /// An entry at this time matches.
    pub from: Option<Timestamp>,
    /// An entry at this time does not match.
    pub until: Option<Timestamp>,
}

impl Filter {
    pub fn read(parameters: BTreeMap<String, String>) -> Option<Self> {
        let mut filter = Self::default();
        for (name, value) in parameters {
            match name.as_str() {
                "person_id" => filter.person = Some(Uuid::parse_str(&value).ok()?),
                "project_id" => filter.project = Some(Uuid::parse_str(&value).ok()?),
                "action" => filter.actions = Some(actions(&value)?),
                "from" => filter.from = Some(time(&value)?),
                "until" => filter.until = Some(time(&value)?),
                _ => return None,
            }
        }
        Some(filter)
    }
}

fn actions(text: &str) -> Option<Vec<&'static str>> {
    let known = |part: &str| {
        Action::ALL
            .map(Action::name)
            .into_iter()
            .find(|name| *name == part)
    };
    text.split(',').map(known).collect()
}

/// The year 0, the first one of RFC 3339. PostgreSQL reports an error for a much earlier time.
const EARLIEST: Timestamp = Timestamp::constant(-62_167_219_200, 0);

/// PostgreSQL has no smaller part than a microsecond. The next one up keeps both limits exact.
fn time(text: &str) -> Option<Timestamp> {
    let time: Timestamp = text.parse().ok()?;
    let micros = (time.as_nanosecond() + 999).div_euclid(1000);
    from_micros(i64::try_from(micros).ok()?)
}

fn from_micros(micros: i64) -> Option<Timestamp> {
    let time = Timestamp::from_microsecond(micros).ok()?;
    (time >= EARLIEST).then_some(time)
}

/// The place of an entry in the list: the newest time first, then the largest ID.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cursor {
    pub created_at: Timestamp,
    pub id: Uuid,
}

impl Cursor {
    pub fn write(self) -> String {
        let mut bytes = self.created_at.as_microsecond().to_be_bytes().to_vec();
        bytes.extend(self.id.as_bytes());
        URL_SAFE_NO_PAD.encode(bytes)
    }

    pub fn read(text: &str) -> Option<Self> {
        let bytes = URL_SAFE_NO_PAD.decode(text).ok()?;
        let (time, id) = bytes.split_first_chunk()?;
        let created_at = from_micros(i64::from_be_bytes(*time))?;
        let id = Uuid::from_slice(id).ok()?;
        Some(Self { created_at, id })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PERSON: &str = "019b4f2a-7c1e-7d3a-9a55-0d1c6f3b8e21";
    const PROJECT: &str = "019b7000-0000-7000-8000-000000000001";

    fn read(query: &str) -> Option<Filter> {
        Filter::read(parameters(Some(query))?)
    }

    #[test]
    fn a_filter_has_each_value_of_the_query() {
        assert_eq!(parameters(None), Some(BTreeMap::new()));
        assert_eq!(read(""), Some(Filter::default()));
        let query = format!(
            "until=2020-03-20T06%3A30%3A00-05%3A30&action=role_taken,first_admin_named&person_id={PERSON}&project_id={PROJECT}&from=2020-03-10T13:00:00%2B01:00"
        );
        let expected = Filter {
            person: Some(Uuid::parse_str(PERSON).unwrap()),
            actions: Some(vec!["role_taken", "first_admin_named"]),
            project: Some(Uuid::parse_str(PROJECT).unwrap()),
            from: Some("2020-03-10T12:00:00Z".parse().unwrap()),
            until: Some("2020-03-20T12:00:00Z".parse().unwrap()),
        };
        assert_eq!(read(&query), Some(expected));
        // The same action two times, and an end before the start: the server permits both.
        let twice = read("action=role_given,role_given").and_then(|filter| filter.actions);
        assert_eq!(twice, Some(vec!["role_given", "role_given"]));
        assert!(read("from=2020-03-20T12:00:00Z&until=2020-03-10T12:00:00Z").is_some());
    }

    #[test]
    fn a_time_between_two_microseconds_counts_as_the_later_one() {
        for (text, expected) in [
            ("2020-03-10T12:00:00.000001Z", "2020-03-10T12:00:00.000001Z"),
            (
                "2020-03-10T12:00:00.0000001Z",
                "2020-03-10T12:00:00.000001Z",
            ),
            ("2020-03-10T12:00:00.999999999Z", "2020-03-10T12:00:01Z"),
            ("1969-12-31T23:59:59.9999991Z", "1970-01-01T00:00:00Z"),
            ("0000-01-01T00:00:00Z", "0000-01-01T00:00:00Z"),
        ] {
            assert_eq!(time(text), Some(expected.parse().unwrap()), "{text}");
        }
    }

    #[test]
    fn a_query_that_fixes_cannot_read_is_refused() {
        for query in [
            "person_id",
            "person_id=",
            "person_id=ada",
            "person_id=%FF",
            "project_id=",
            "project_id=billing",
            "project=019b7000-0000-7000-8000-000000000001",
            "action=",
            "action=role_lost",
            "action=ROLE_GIVEN",
            "action=role_given,",
            "action=,role_given",
            "action=role_given,,role_taken",
            "action=role_given&action=role_taken",
            "action=role_given&action=role_given",
            "from=2020-03-10",
            "from=2020-03-10T12:00:00",
            // A `+` in an address is a space.
            "from=2020-03-10T12:00:00+01:00",
            "until=2020-02-30T12:00:00Z",
            "until=1583841600",
            // One second before the first time that Fixes reads.
            "from=-000001-12-31T23:59:59Z",
            "until=2020-03-10T12:00:00Z&until=2020-03-10T12:00:00Z",
            "cursor=x",
            "limit=5",
            "Action=role_given",
            "=x",
        ] {
            assert_eq!(read(query), None, "{query}");
        }
    }

    #[test]
    fn a_cursor_is_a_time_and_an_id_and_nothing_else() {
        let created_at = "2020-03-10T11:59:59.999999Z".parse().unwrap();
        let id = Uuid::now_v7();
        let cursor = Cursor { created_at, id };
        assert_eq!(Cursor::read(&cursor.write()), Some(cursor));

        let of = |micros: i64, length: usize| {
            let bytes = [micros.to_be_bytes().to_vec(), vec![7; length]].concat();
            Cursor::read(&URL_SAFE_NO_PAD.encode(bytes))
        };
        assert!(of(0, 16).is_some());
        let earliest = EARLIEST.as_microsecond();
        assert!(of(earliest, 16).is_some());
        for (micros, length) in [
            (0, 15),
            (0, 17),
            (0, 0),
            (earliest - 1, 16),
            (i64::MAX, 16),
            (i64::MIN, 16),
        ] {
            assert_eq!(of(micros, length), None, "{micros} {length}");
        }
        for text in ["", "x", "not a cursor", "%", "null"] {
            assert_eq!(Cursor::read(text), None, "{text}");
        }
    }
}
