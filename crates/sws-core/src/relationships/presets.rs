//! Saved views of the chart of ties (#22). A view is what to follow, not a place, so it can be used from any
//! entry. Design: docs/superpowers/specs/2026-12-23-relationship-graph-design.md.

use std::collections::HashSet;

use rusqlite::Connection;

use super::*;

const MAX_NAME: usize = 100;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GraphPreset {
    /// Empty for a new one.
    pub id: String,
    pub name: String,
    /// Steps from the centre, 1 to 4.
    pub depth: u8,
    /// The kinds to follow; `None` is all of them. One that is no longer there stays, and matches nothing.
    pub kinds: Option<Vec<String>>,
    pub archived: bool,
    pub unsure: bool,
    /// It can't be read, so it can only be deleted; the rest of the fields say nothing.
    #[serde(default)]
    pub broken: bool,
}

/// What is stored of it as JSON.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Body {
    depth: u8,
    // Has to be there: without it a view of some kinds would silently show all of them.
    #[serde(deserialize_with = "Option::deserialize")]
    kinds: Option<Vec<String>>,
    archived: bool,
    unsure: bool,
}

fn gone() -> CoreError {
    CoreError::NotFound("This saved view".into())
}

fn read(conn: &Connection) -> Result<Vec<GraphPreset>, CoreError> {
    let mut views = vec![];
    let mut stmt = conn.prepare("SELECT id, name, body, kind FROM saved_query ORDER BY id")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let (body, kind): (String, String) = (row.get(2)?, row.get(3)?);
        let body = serde_json::from_str::<Body>(&body)
            .ok()
            .filter(|b| kind == "graph" && (1..=4).contains(&b.depth));
        let broken = body.is_none();
        // Follows nothing if it can't be read, never everything.
        let body = body.unwrap_or(Body {
            depth: 1,
            kinds: Some(vec![]),
            archived: false,
            unsure: false,
        });
        views.push(GraphPreset {
            id: row.get(0)?,
            name: row.get(1)?,
            depth: body.depth,
            kinds: body.kinds,
            archived: body.archived,
            unsure: body.unsure,
            broken,
        });
    }
    views.sort_by_cached_key(|v| v.name.to_lowercase());
    Ok(views)
}

/// Why a view can't have this name, whatever the others are called.
fn unfit(name: &str) -> Option<String> {
    if name.trim().is_empty() {
        return Some("A saved view needs a name".into());
    }
    if name.chars().count() > MAX_NAME {
        return Some(format!(
            "A saved view's name can have {MAX_NAME} characters at most"
        ));
    }
    name.chars()
        .any(char::is_control)
        .then(|| "A saved view's name can't have line breaks or other control characters".into())
}

/// What no universe made by the app holds, in words; for imports and `validate`.
pub(crate) fn not_allowed(conn: &Connection) -> Result<Vec<String>, CoreError> {
    let (mut found, mut names) = (vec![], HashSet::new());
    for view in read(conn)? {
        let name = &view.name;
        if view.broken {
            found.push(format!("the saved view \"{name}\" can't be read"));
        }
        found.extend(unfit(name));
        if !names.insert(name.trim().to_lowercase()) {
            found.push(format!("two saved views are called \"{name}\""));
        }
    }
    Ok(found)
}

impl Universe {
    /// The saved views by name, with those that can't be read.
    pub fn graph_presets(&self) -> Result<Vec<GraphPreset>, CoreError> {
        read(&self.conn)
    }

    /// Adds a view (an empty id) or writes over the one with this id, which has to be there still.
    pub fn save_graph_preset(&self, preset: &GraphPreset) -> Result<GraphPreset, CoreError> {
        let mut p = preset.clone();
        (p.name, p.broken) = (p.name.trim().into(), false);
        if let Some(why) = unfit(&p.name) {
            return Err(refused(why));
        }
        if !(1..=4).contains(&p.depth) {
            return Err(refused("The ties of an entry are shown for 1 to 4 steps"));
        }
        let tx = self.writing()?;
        let name = p.name.to_lowercase();
        let same = |v: &GraphPreset| v.id != p.id && v.name.trim().to_lowercase() == name;
        if let Some(other) = self.graph_presets()?.into_iter().find(same) {
            return Err(refused(format!(
                "There is already a saved view called \"{}\"",
                other.name
            )));
        }
        let sql = if p.id.is_empty() {
            p.id = uuid::Uuid::now_v7().to_string();
            "INSERT INTO saved_query(id, kind, name, body) VALUES (?1, 'graph', ?2, ?3)"
        } else {
            "UPDATE saved_query SET name = ?2, body = ?3 WHERE id = ?1 AND kind = 'graph'"
        };
        let body = Body {
            depth: p.depth,
            kinds: p.kinds.clone(),
            archived: p.archived,
            unsure: p.unsure,
        };
        if tx.execute(sql, [&p.id, &p.name, &json!(body).to_string()])? == 0 {
            return Err(gone());
        }
        tx.commit()?;
        Ok(p)
    }

    /// Also deletes one that can't be read, whatever its kind.
    pub fn delete_graph_preset(&self, id: &str) -> Result<(), CoreError> {
        let sql = "DELETE FROM saved_query WHERE id = ?1";
        match self.conn.execute(sql, [id])? {
            0 => Err(gone()),
            _ => Ok(()),
        }
    }
}
