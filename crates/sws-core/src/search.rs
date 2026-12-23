//! Search over everything written (#11): words in the full-text index, narrowed by type, tag, status and one
//! field. Only the versions the timeline shows are found.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, ToSql};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::browse::LIVE;
use crate::resolve::{Fact, resolved};
use crate::{CoreError, Universe};

const LIMIT: usize = 50;
/// Around a matched word in the index's answers and in `SearchHit`: characters Unicode keeps out of texts.
const START: char = '\u{FDD0}';
const END: char = '\u{FDD1}';
const START_TEXT: &str = "\u{FDD0}";
const END_TEXT: &str = "\u{FDD1}";
/// Private-use characters are letters in fonts for invented scripts, and the index holds them.
fn in_word(c: char) -> bool {
    c.is_alphanumeric() || ('\u{E000}'..='\u{F8FF}').contains(&c)
}

/// What to look for. Every part that is given must hold.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SearchQuery {
    pub text: String,
    /// This type or its descendants.
    pub type_id: Option<String>,
    pub tag: Option<String>,
    pub canon_status: Option<String>,
    pub field: Option<FieldFilter>,
    /// In this folder or a folder inside it; "" is in no folder.
    #[serde(default)]
    pub folder: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FieldFilter {
    pub key: String,
    pub value: String,
    /// The whole value, instead of text that contains it.
    pub exact: bool,
}

/// Matched words in `name` and `excerpt` stand between U+FDD0 and U+FDD1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SearchHit {
    pub id: String,
    pub name: String,
    pub type_name: String,
    pub canon_label: String,
    /// The matching alias when the name doesn't match.
    pub alias: Option<String>,
    pub excerpt: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SearchResults {
    pub hits: Vec<SearchHit>,
    /// There are more than are listed.
    pub more: bool,
}

/// The words of `text`, quoted, so that nothing typed is read as search syntax.
pub(crate) fn quoted_words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .filter(|w| w.contains(in_word))
        .map(|w| format!("\"{}\"", w.replace(['"', '\0'], " ")))
        .collect()
}

struct Row {
    vid: i64,
    id: String,
    name: String,
    /// Smaller is better.
    rank: (bool, f64),
}

impl Universe {
    /// Best first. An empty query finds nothing.
    pub fn search(&self, timeline: &str, query: &SearchQuery) -> Result<SearchResults, CoreError> {
        let mut words = quoted_words(&query.text);
        words.truncate(20);
        let words: Vec<String> = words.into_iter().map(|w| format!("{w}*")).collect();
        let mut results = SearchResults {
            hits: vec![],
            more: false,
        };
        let filtered = query.type_id.is_some()
            || query.tag.is_some()
            || query.canon_status.is_some()
            || query.field.is_some()
            || query.folder.is_some();
        if words.is_empty() && (!filtered || !query.text.trim().is_empty()) {
            return Ok(results);
        }
        let all_words = words.join(" ");
        let rows = self.candidates(timeline, query, &all_words)?;
        results.more = rows.len() > LIMIT;
        let rows = &rows[..rows.len().min(LIMIT)];
        let mut texts = self.texts(rows, &all_words)?;
        for row in rows {
            let texts = texts.remove(&row.vid).unwrap_or_default();
            results.hits.push(self.hit(row, texts)?);
        }
        Ok(results)
    }

    /// The tags in use.
    pub fn tags(&self) -> Result<Vec<String>, CoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT name FROM tag WHERE id IN (SELECT tag_id FROM entity_tag) ORDER BY name COLLATE NOCASE",
        )?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    fn candidates(
        &self,
        timeline: &str,
        query: &SearchQuery,
        all_words: &str,
    ) -> Result<Vec<Row>, CoreError> {
        let types = match &query.type_id {
            Some(id) => Some(serde_json::to_string(&self.subtree(id)?).unwrap_or_default()),
            None => None,
        };
        let mut params: Vec<(&str, &dyn ToSql)> = vec![(":tl", &timeline)];
        let key = query.field.as_ref().map(|f| &f.key);
        if !all_words.is_empty() {
            params.push((":q", &all_words));
        }
        if let Some(types) = &types {
            params.push((":types", types));
        }
        if let Some(tag) = &query.tag {
            params.push((":tag", tag));
        }
        if let Some(status) = &query.canon_status {
            params.push((":status", status));
        }
        if let Some(key) = &key {
            params.push((":key", key));
        }
        let folder = query.folder.as_deref().filter(|f| !f.is_empty());
        if let Some(folder) = &folder {
            params.push((":folder", folder));
        }
        let mut given: Vec<&str> = params.iter().map(|(name, _)| *name).collect();
        if query.folder.as_deref() == Some("") {
            given.push(UNFILED);
        }
        let mut stmt = self.conn.prepare(&candidates_sql(&given))?;
        let scores = match all_words {
            "" => HashMap::new(),
            q => scores(&self.conn, q)?,
        };
        // Names whose first words are the ones typed.
        let first: HashSet<i64> = match all_words {
            "" => HashSet::new(),
            _ => {
                let phrase = quoted_words(&query.text).join(" ").replace('"', "");
                let mut stmt = self
                    .conn
                    .prepare_cached("SELECT rowid FROM entity_fts WHERE entity_fts MATCH ?1")?;
                let rows =
                    stmt.query_map([format!("{{name}} : ^ \"{phrase}\" *")], |r| r.get(0))?;
                rows.collect::<Result<_, _>>()?
            }
        };
        let mut found = stmt.query(params.as_slice())?;
        let mut rows = vec![];
        while let Some(r) = found.next()? {
            if let Some(field) = &query.field {
                let stored: Option<String> = r.get(3)?;
                let stored = stored.and_then(|s| serde_json::from_str(&s).ok());
                if !stored.is_some_and(|s| holds(&s, field)) {
                    continue;
                }
            }
            let (vid, name): (i64, String) = (r.get(0)?, r.get(2)?);
            rows.push(Row {
                vid,
                id: r.get(1)?,
                rank: (
                    !first.contains(&vid),
                    scores.get(&vid).copied().unwrap_or(0.0),
                ),
                name,
            });
        }
        rows.sort_by_cached_key(|r| r.name.to_lowercase());
        rows.sort_by(|a, b| {
            let score = a.rank.1.total_cmp(&b.rank.1);
            a.rank.0.cmp(&b.rank.0).then(score)
        });
        Ok(rows)
    }

    /// Name, aliases, summary and article of each row, with the matches marked.
    fn texts(&self, rows: &[Row], all_words: &str) -> Result<HashMap<i64, [String; 4]>, CoreError> {
        let ids: Vec<i64> = rows.iter().map(|r| r.vid).collect();
        let ids = serde_json::to_string(&ids).unwrap_or_default();
        // One query for all: each MATCH costs the whole search again. The `+` keeps SQLite from making it
        // one per row.
        let (sql, params): (&str, &[&dyn ToSql]) = match all_words {
            "" => (
                "SELECT rowid, name, '', summary, body_md FROM entity_fts
                 WHERE rowid IN (SELECT value FROM json_each(?1))",
                &[&ids],
            ),
            _ => (
                "SELECT rowid, highlight(entity_fts, 0, ?3, ?4), highlight(entity_fts, 1, ?3, ?4),
                        highlight(entity_fts, 2, ?3, ?4), highlight(entity_fts, 3, ?3, ?4)
                 FROM entity_fts WHERE entity_fts MATCH ?2 AND +rowid IN (SELECT value FROM json_each(?1))",
                &[&ids, &all_words, &START_TEXT, &END_TEXT],
            ),
        };
        let mut stmt = self.conn.prepare_cached(sql)?;
        let found = stmt.query_map(params, |r| {
            Ok((r.get(0)?, [r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?]))
        })?;
        Ok(found.collect::<Result<_, _>>()?)
    }

    fn hit(&self, row: &Row, texts: [String; 4]) -> Result<SearchHit, CoreError> {
        let [name, aliases, summary, body] = texts;
        let alias = match name.contains(START) || !aliases.contains(START) {
            true => None,
            false => self.matching_alias(&row.id, &aliases)?,
        };
        let excerpt = match [&summary, &body].into_iter().find(|t| t.contains(START)) {
            Some(text) => excerpt(text),
            None if summary.trim().is_empty() => excerpt(&body),
            None => excerpt(&summary),
        };
        let (type_name, canon_label) = self
            .conn
            .prepare_cached(
                "SELECT t.name, c.label FROM entity_version v JOIN entity e ON e.id = v.entity_id
                 JOIN entity_type t ON t.id = e.type_id JOIN canon_status c ON c.key = v.canon_status
                 WHERE v.vid = ?1",
            )?
            .query_row([row.vid], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(SearchHit {
            id: row.id.clone(),
            name,
            type_name,
            canon_label,
            alias,
            excerpt,
        })
    }

    /// The alias with the most matched words. The index holds the aliases as one text, so the words marked
    /// there are looked up in each.
    fn matching_alias(&self, id: &str, marked: &str) -> Result<Option<String>, CoreError> {
        let matched: Vec<&str> = marked
            .split(START)
            .skip(1)
            .filter_map(|part| part.split(END).next())
            .flat_map(words_of)
            .collect();
        let mut stmt = self.conn.prepare_cached(
            "SELECT alias FROM entity_alias WHERE entity_id = ?1 ORDER BY alias DESC",
        )?;
        let aliases = stmt.query_map([id], |r| r.get(0))?;
        let aliases: Vec<String> = aliases.collect::<Result<_, _>>()?;
        Ok(aliases
            .into_iter()
            .max_by_key(|a| words_of(a).filter(|w| matched.contains(w)).count()))
    }
}

fn words_of(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c| !in_word(c)).filter(|w| !w.is_empty())
}

/// Asks `candidates_sql` for the entries in no folder; there is nothing to bind.
pub(crate) const UNFILED: &str = "unfiled";

/// `given`: which of the optional parameters `:q`, `:types`, `:tag`, `:status`, `:folder` and `:key` are bound,
/// and `UNFILED`.
pub(crate) fn candidates_sql(given: &[&str]) -> String {
    let mut filter = LIVE.to_string();
    for (name, condition) in [
        (
            ":q",
            "x.vid IN (SELECT rowid FROM entity_fts WHERE entity_fts MATCH :q)",
        ),
        (
            ":types",
            "x.entity_id IN (SELECT e.id FROM json_each(:types) j CROSS JOIN entity e ON e.type_id = j.value)",
        ),
        (
            ":tag",
            "x.entity_id IN (SELECT et.entity_id FROM entity_tag et WHERE et.tag_id = (SELECT id FROM tag WHERE name = :tag))",
        ),
        (":status", "x.canon_status = :status"),
        // UNION, so that folders in a circle end.
        (
            ":folder",
            "x.entity_id IN (WITH RECURSIVE inside(id) AS (SELECT id FROM folder WHERE id = :folder
                 UNION SELECT f.id FROM inside chain_f JOIN folder f ON f.parent_id = chain_f.id)
             SELECT ef.entity_id FROM inside chain_f CROSS JOIN entity_folder ef ON ef.folder_id = chain_f.id)",
        ),
        // As `folders::unfiled_sql`: a row that names a folder that is gone counts as none.
        (
            UNFILED,
            "NOT EXISTS (SELECT 1 FROM entity_folder ef JOIN folder f ON f.id = ef.folder_id
                         WHERE ef.entity_id = x.entity_id)",
        ),
    ] {
        if given.contains(&name) {
            filter.push_str(" AND ");
            filter.push_str(condition);
        }
    }
    let value = match given.contains(&":key") {
        true => "q.attributes -> :key",
        false => "NULL",
    };
    format!(
        "SELECT q.vid, q.entity_id, q.name, {value} FROM ({}) q",
        resolved(Fact::Entity, &filter)
    )
}

/// A match in the name counts most, then aliases, the summary and the article.
fn scores(conn: &Connection, q: &str) -> Result<HashMap<i64, f64>, CoreError> {
    let mut stmt = conn.prepare(
        "SELECT rowid, bm25(entity_fts, 10.0, 8.0, 3.0, 1.0) FROM entity_fts WHERE entity_fts MATCH ?1",
    )?;
    let rows = stmt.query_map([q], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn holds(stored: &Value, field: &FieldFilter) -> bool {
    let wanted = field.value.trim();
    match stored {
        Value::String(s) if field.exact => s == wanted,
        Value::String(s) => s.to_lowercase().contains(&wanted.to_lowercase()),
        Value::Number(n) => wanted.parse().is_ok_and(|w: f64| n.as_f64() == Some(w)),
        Value::Bool(b) => b.to_string() == wanted,
        Value::Array(items) => items.iter().any(|v| holds(v, field)),
        // A date: what the author typed at either end.
        Value::Object(date) => ["from", "to"]
            .iter()
            .filter_map(|end| date.get(*end)?.get("entered"))
            .any(|v| holds(v, field)),
        Value::Null => false,
    }
}

/// About a line of the text around its first match, without the Markdown signs.
fn excerpt(marked: &str) -> String {
    const BEFORE: usize = 50;
    const LENGTH: usize = 180;
    let first = marked.find(START).unwrap_or(0);
    // Only the surroundings are cleaned: an article can be long.
    let from = marked[..first]
        .char_indices()
        .rev()
        .nth(BEFORE)
        .map_or(0, |(i, _)| i);
    let from = match from {
        0 => 0,
        i => i + marked[i..first].find(char::is_whitespace).unwrap_or(0),
    };
    // Inside an address, back to where it begins, so that all of it is left out below.
    let from = match marked[..from].rfind("](") {
        Some(at) if !marked[at..from].contains(')') => at,
        _ => from,
    };
    let to = marked[from..]
        .char_indices()
        .nth(LENGTH)
        .map_or(marked.len(), |(i, _)| from + i);
    let mut text = String::new();
    // Nor what makes a link a picture.
    let part = marked[from..to].replace("![", "[");
    let mut rest = &*part;
    // The address of a link, a web page's too, is not shown.
    while let Some(at) = rest.find("](") {
        text.push_str(&rest[..at]);
        rest = &rest[at..];
        rest = rest.find(')').map_or("", |end| &rest[end + 1..]);
    }
    text.push_str(rest);
    let text = text
        .replace("<>", "")
        .replace(['[', ']', '*', '#', '`', '|', '\\'], "");
    let mut text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.matches(START).count() > text.matches(END).count() {
        text.push(END);
    }
    if from > 0 {
        text.insert(0, '…');
    }
    if to < marked.len() {
        text.push('…');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_excerpt_is_the_line_around_the_first_match() {
        let long = format!(
            "# {} **\u{FDD0}Salt\u{FDD1}** [é]() {}",
            "wörd ".repeat(40),
            "ünd ".repeat(90)
        );
        let text = excerpt(&long);
        assert!(text.starts_with("…wörd") && text.ends_with('…'), "{text}");
        assert!(text.contains("wörd \u{FDD0}Salt\u{FDD1} é ünd"), "{text}");
        assert!(text.chars().count() < 185);
        assert_eq!(excerpt("short\n\n- text"), "short - text");
        assert_eq!(
            excerpt("[w](https://e.x/y) [t]( \"title\") <> [cut](https://e"),
            "w t cut"
        );
        let cut = excerpt(&format!("\u{FDD0}{}\u{FDD1}", "x".repeat(300)));
        assert_eq!(cut.matches(START).count(), cut.matches(END).count());
    }
}
