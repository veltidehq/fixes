//! The list of Projects in the order of their names, page by page.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use super::Error;
use super::input::is_name;
use super::project::{Project, Row};
use crate::access::actor::VisibleProjects;
use crate::access::audit::limits::{begin, in_time};

const PAGE_SIZE: usize = 25;

#[derive(Debug, Serialize)]
pub struct ProjectPage {
    pub projects: Vec<Project>,
    pub next_cursor: Option<String>,
}

/// The place of a Project in the list: by the name, then by the ID.
#[derive(Debug, PartialEq)]
pub struct Cursor {
    id: Uuid,
    name: String,
}

impl Cursor {
    fn write(&self) -> String {
        URL_SAFE_NO_PAD.encode([self.id.as_bytes(), self.name.as_bytes()].concat())
    }

    fn read(text: &str) -> Option<Self> {
        let bytes = URL_SAFE_NO_PAD.decode(text).ok()?;
        let (id, name) = bytes.split_first_chunk()?;
        let name = String::from_utf8(name.to_vec()).ok()?;
        is_name(&name).then_some(Self {
            id: Uuid::from_bytes(*id),
            name,
        })
    }

    /// The cursor in the query of a request. `None` is the first page.
    pub fn of_query(query: Option<&str>) -> Result<Option<Self>, Error> {
        let query = query.unwrap_or_default().as_bytes();
        let mut cursors = url::form_urlencoded::parse(query).filter(|(name, _)| name == "cursor");
        let Some((_, cursor)) = cursors.next() else {
            return Ok(None);
        };
        let cursor = Self::read(&cursor).filter(|_| cursors.next().is_none());
        cursor.ok_or(Error::InvalidRequest).map(Some)
    }
}

/// The visible Projects after the cursor. Nothing in the page says that there are others.
pub async fn list(
    pool: &PgPool,
    visible: &VisibleProjects,
    after: Option<Cursor>,
) -> Result<ProjectPage, Error> {
    let (is_all, only) = match visible {
        VisibleProjects::All => (true, &[][..]),
        VisibleProjects::Only(ids) => (false, &ids[..]),
    };
    // One row more than the page has, which says whether there is a next page.
    let limit = i64::try_from(PAGE_SIZE + 1).unwrap_or(i64::MAX);
    let rows = async {
        let mut transaction = begin(pool, "BEGIN READ ONLY").await?;
        // ponytail: no index has this order, so each page sorts all Projects. Add one on (lower(name), id) for thousands.
        sqlx::query_as(
            "SELECT * FROM projects.projects
             WHERE ($1::text IS NULL OR (lower(name), id) > (lower($1), $2))
                 AND ($4 OR id = ANY($5))
             ORDER BY lower(name), id LIMIT $3",
        )
        .bind(after.as_ref().map(|cursor| cursor.name.as_str()))
        .bind(after.as_ref().map(|cursor| cursor.id))
        .bind(limit)
        .bind(is_all)
        .bind(only)
        .fetch_all(&mut *transaction)
        .await
    };
    let mut rows: Vec<Row> = in_time::<_, sqlx::Error>(rows).await??;
    let has_next = rows.len() > PAGE_SIZE;
    rows.truncate(PAGE_SIZE);
    let next_cursor = rows.last().filter(|_| has_next).map(|row| {
        let (id, name) = (row.id, row.name.clone());
        Cursor { id, name }.write()
    });
    Ok(ProjectPage {
        projects: rows.into_iter().map(Project::from).collect(),
        next_cursor,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cursor_is_an_id_and_a_name_and_nothing_else() {
        for name in ["Billing", "Zoë & \"co\"", "x"] {
            let cursor = Cursor {
                id: Uuid::now_v7(),
                name: name.to_owned(),
            };
            assert_eq!(Cursor::read(&cursor.write()), Some(cursor));
        }
        let of = |bytes: &[u8]| Cursor::read(&URL_SAFE_NO_PAD.encode(bytes));
        let with_name = |name: &[u8]| of(&[&[7; 16], name].concat());
        assert!(with_name(&[b'a'; 100]).is_some());
        for name in [&b""[..], &[b'a'; 101], &[0xff], b"a\0b", b"a\nb"] {
            assert_eq!(with_name(name), None, "{name:?}");
        }
        assert_eq!(of(&[7; 15]), None);
        for text in ["", "x", "not a cursor", "%", "null"] {
            assert_eq!(Cursor::read(text), None, "{text}");
        }
    }

    #[test]
    fn a_query_has_one_cursor_at_most() {
        let cursor = Cursor {
            id: Uuid::now_v7(),
            name: "Billing".to_owned(),
        };
        let text = cursor.write();
        assert!(matches!(Cursor::of_query(None), Ok(None)));
        let one = Cursor::of_query(Some(&format!("cursor={text}")));
        assert_eq!(one.unwrap(), Some(cursor));
        for query in [
            "cursor=",
            "cursor",
            "cursor=x",
            &format!("cursor={text}&cursor={text}"),
        ] {
            let refused = Cursor::of_query(Some(query));
            assert!(matches!(refused, Err(Error::InvalidRequest)), "{query}");
        }
    }
}
