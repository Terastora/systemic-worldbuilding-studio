//! Search over everything written (#11): words in the full-text index, narrowed by type, tag, status and one
//! field. Only the versions the timeline shows are found.

use std::collections::HashMap;

use rusqlite::{Connection, ToSql, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::browse::LIVE;
use crate::resolve::{Fact, resolved};
use crate::{CoreError, Universe};

const LIMIT: usize = 50;
/// Around a matched word in the index's answers and in `SearchHit`.
const START: char = '\u{2}';
const END: char = '\u{3}';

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
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FieldFilter {
    pub key: String,
    pub value: String,
    /// The whole value, instead of text that contains it.
    pub exact: bool,
}

/// Matched words in `name` and `excerpt` stand between U+0002 and U+0003.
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
        .filter(|w| w.contains(char::is_alphanumeric))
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
            || query.field.is_some();
        if words.is_empty() && (!filtered || !query.text.trim().is_empty()) {
            return Ok(results);
        }
        let all_words = words.join(" ");
        let rows = self.candidates(timeline, query, &all_words)?;
        results.more = rows.len() > LIMIT;
        for row in &rows[..rows.len().min(LIMIT)] {
            results.hits.push(self.hit(row, &all_words)?);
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
        let given: Vec<&str> = params.iter().map(|(name, _)| *name).collect();
        let mut stmt = self.conn.prepare(&candidates_sql(&given))?;
        let scores = match all_words {
            "" => HashMap::new(),
            q => scores(&self.conn, q)?,
        };
        let start = query.text.trim().to_lowercase();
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
                    !name.to_lowercase().starts_with(&start),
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

    fn hit(&self, row: &Row, all_words: &str) -> Result<SearchHit, CoreError> {
        let marked = if all_words.is_empty() {
            self.conn
                .prepare_cached(
                    "SELECT name, '', summary, body_md FROM entity_fts WHERE rowid = ?1",
                )?
                .query_row([row.vid], texts)?
        } else {
            self.conn
                .prepare_cached(
                    "SELECT highlight(entity_fts, 0, char(2), char(3)), highlight(entity_fts, 1, char(2), char(3)),
                            highlight(entity_fts, 2, char(2), char(3)), highlight(entity_fts, 3, char(2), char(3))
                     FROM entity_fts WHERE entity_fts MATCH ?1 AND rowid = ?2",
                )?
                .query_row(params![all_words, row.vid], texts)?
        };
        let [name, aliases, summary, body] = marked;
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

    /// The index holds the aliases joined by spaces, so the marked words are looked up in the list.
    fn matching_alias(&self, id: &str, marked: &str) -> Result<Option<String>, CoreError> {
        let word = marked.split(START).nth(1).unwrap_or("");
        let word = word.split(END).next().unwrap_or("");
        let mut stmt = self.conn.prepare_cached(
            "SELECT alias FROM entity_alias WHERE entity_id = ?1 AND instr(alias, ?2) LIMIT 1",
        )?;
        let mut rows = stmt.query(params![id, word])?;
        Ok(rows.next()?.map(|r| r.get(0)).transpose()?)
    }
}

/// `given`: which of the optional parameters `:q`, `:types`, `:tag`, `:status` and `:key` are bound.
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
        // A date: what the author typed.
        Value::Object(date) => date.get("entered").is_some_and(|v| holds(v, field)),
        Value::Null => false,
    }
}

fn texts(r: &rusqlite::Row) -> rusqlite::Result<[String; 4]> {
    Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?])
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
    let to = marked[from..]
        .char_indices()
        .nth(LENGTH)
        .map_or(marked.len(), |(i, _)| from + i);
    // `[]()` is what the index keeps of a link between entries.
    let text: String = marked[from..to]
        .replace("]()", "")
        .chars()
        .filter(|c| !matches!(c, '[' | ']' | '*' | '#' | '`' | '|' | '\\'))
        .collect();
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
            "# {} **\u{2}Salt\u{3}** [é]() {}",
            "wörd ".repeat(40),
            "ünd ".repeat(90)
        );
        let text = excerpt(&long);
        assert!(text.starts_with("…wörd") && text.ends_with('…'), "{text}");
        assert!(text.contains("wörd \u{2}Salt\u{3} é ünd"), "{text}");
        assert!(text.chars().count() < 185);
        assert_eq!(excerpt("short\n\n- text"), "short - text");
        let cut = excerpt(&format!("\u{2}{}\u{3}", "x".repeat(300)));
        assert_eq!(cut.matches(START).count(), cut.matches(END).count());
    }
}
