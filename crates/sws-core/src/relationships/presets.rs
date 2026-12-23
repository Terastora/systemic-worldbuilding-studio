//! Saved views of the chart of ties (#22). A view is what to follow, not a place, so it can be used from any
//! entry. Design: docs/superpowers/specs/2026-12-23-relationship-graph-design.md.

use rusqlite::Connection;

use super::*;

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

/// Every saved view by name, and the names of those that can't be read.
fn read(conn: &Connection) -> Result<(Vec<GraphPreset>, Vec<String>), CoreError> {
    let (mut views, mut unreadable) = (vec![], vec![]);
    let mut stmt =
        conn.prepare("SELECT id, name, body FROM saved_query WHERE kind = 'graph' ORDER BY id")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let (id, name, body): (_, String, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
        match serde_json::from_str::<Body>(&body) {
            Ok(b) if (1..=4).contains(&b.depth) => views.push(GraphPreset {
                id,
                name,
                depth: b.depth,
                kinds: b.kinds,
                archived: b.archived,
                unsure: b.unsure,
            }),
            _ => unreadable.push(name),
        }
    }
    views.sort_by_cached_key(|v| v.name.to_lowercase());
    Ok((views, unreadable))
}

/// What no universe made by the app holds, in words; for imports and `validate`.
pub(crate) fn not_allowed(conn: &Connection) -> Result<Vec<String>, CoreError> {
    let names = read(conn)?.1.into_iter();
    Ok(names
        .map(|name| format!("the saved view \"{name}\" can't be read"))
        .collect())
}

impl Universe {
    /// The saved views by name. One that can't be read is left out here; `validate` names it.
    pub fn graph_presets(&self) -> Result<Vec<GraphPreset>, CoreError> {
        Ok(read(&self.conn)?.0)
    }

    /// Adds a view (an empty id) or writes over the one with this id, which also brings back a deleted one.
    pub fn save_graph_preset(&self, preset: &GraphPreset) -> Result<GraphPreset, CoreError> {
        let mut p = preset.clone();
        p.name = p.name.trim().into();
        if p.name.is_empty() {
            return Err(refused("A saved view needs a name"));
        }
        if !(1..=4).contains(&p.depth) {
            return Err(refused("The ties of an entry are shown for 1 to 4 steps"));
        }
        let tx = self.writing()?;
        let name = p.name.to_lowercase();
        let same = |v: &GraphPreset| v.id != p.id && v.name.to_lowercase() == name;
        if let Some(other) = self.graph_presets()?.into_iter().find(same) {
            return Err(refused(format!(
                "There is already a saved view called \"{}\"",
                other.name
            )));
        }
        if p.id.is_empty() {
            p.id = uuid::Uuid::now_v7().to_string();
        }
        let body = Body {
            depth: p.depth,
            kinds: p.kinds.clone(),
            archived: p.archived,
            unsure: p.unsure,
        };
        tx.execute(
            "INSERT INTO saved_query(id, kind, name, body) VALUES (?1, 'graph', ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, body = excluded.body",
            [&p.id, &p.name, &json!(body).to_string()],
        )?;
        tx.commit()?;
        Ok(p)
    }

    pub fn delete_graph_preset(&self, id: &str) -> Result<(), CoreError> {
        let sql = "DELETE FROM saved_query WHERE id = ?1 AND kind = 'graph'";
        match self.conn.execute(sql, [id])? {
            0 => Err(CoreError::NotFound("this saved view is gone".into())),
            _ => Ok(()),
        }
    }
}
