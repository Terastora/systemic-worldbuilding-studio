//! What stands in the file of one entry: a head in YAML, the article, its sources, and its relationships as sentences.
//! The author's notes (`author_notes`) are for the author alone and are never read here.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use pulldown_cmark::{CodeBlockKind, Event, Tag};
use rusqlite::named_params;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::calculated::{Plan, Source};
use crate::dates::{Calendars, whole};
use crate::links::{escape, parser, readdress, without_pictures};
use crate::relationships::{EveryRelationship, Related, entered, named, object};
use crate::resolve::{Fact, resolved};
use crate::sides::{in_words, row_in_words};
use crate::{CoreError, FieldDef, FieldKind, Universe};

/// An entry as the timeline shows it.
pub(super) struct Page {
    pub id: String,
    pub name: String,
    pub folder: Option<String>,
    summary: String,
    body: String,
    values: Map<String, Value>,
    dates: Map<String, Value>,
    caption: String,
    sources: String,
    status: String,
    type_id: String,
    type_name: String,
    aliases: Vec<String>,
    tags: Vec<String>,
}

impl Page {
    fn source(&self) -> Source<'_> {
        Source {
            type_id: &self.type_id,
            name: &self.name,
            values: &self.values,
            dates: &self.dates,
        }
    }
}

/// Every live entry of the timeline, the oldest first, and the name of every entry, archived ones too.
pub(super) fn pages(
    u: &Universe,
    timeline: &str,
) -> Result<(Vec<Page>, HashMap<String, String>), CoreError> {
    let mut stmt = u.conn.prepare(&format!(
        "SELECT x.entity_id, x.name, x.summary, x.body_md, x.attributes, x.dates_meta, x.canon_status, e.type_id,
                t.name, (SELECT folder_id FROM entity_folder WHERE entity_id = x.entity_id),
                (SELECT json_group_array(alias ORDER BY alias COLLATE NOCASE, alias) FROM entity_alias
                 WHERE entity_id = x.entity_id),
                (SELECT json_group_array(g.name ORDER BY g.name COLLATE NOCASE, g.name)
                 FROM entity_tag et JOIN tag g ON g.id = et.tag_id WHERE et.entity_id = x.entity_id),
                e.archived_at IS NOT NULL, x.box_caption,
                x.exists_from_lo, x.exists_from_hi, x.exists_to_lo, x.exists_to_hi, coalesce(x.source_ref, '')
         FROM ({}) x JOIN entity e ON e.id = x.entity_id JOIN entity_type t ON t.id = e.type_id
         ORDER BY x.entity_id",
        resolved(Fact::Entity, "1")
    ))?;
    let mut rows = stmt.query(named_params! {":tl": timeline})?;
    let (mut pages, mut names) = (vec![], HashMap::new());
    while let Some(r) = rows.next()? {
        let text = |column: usize| r.get::<_, String>(column);
        let list = |column| -> rusqlite::Result<Vec<String>> {
            Ok(serde_json::from_str(&text(column)?).unwrap_or_default())
        };
        names.insert(text(0)?, text(1)?);
        if r.get(12)? {
            continue;
        }
        pages.push(Page {
            id: text(0)?,
            name: text(1)?,
            summary: text(2)?,
            body: text(3)?,
            values: object(&text(4)?),
            dates: whole(
                &text(5)?,
                (r.get(14)?, r.get(15)?),
                (r.get(16)?, r.get(17)?),
            ),
            caption: text(13)?,
            sources: text(18)?,
            status: text(6)?,
            type_id: text(7)?,
            type_name: text(8)?,
            folder: r.get(9)?,
            aliases: list(10)?,
            tags: list(11)?,
        });
    }
    Ok((pages, names))
}

pub(super) struct Writer<'a> {
    names: HashMap<String, String>,
    /// Where the file of each entry goes.
    places: HashMap<String, String>,
    fields: HashMap<String, Vec<FieldDef>>,
    statuses: HashMap<String, String>,
    relationships: EveryRelationship<'a>,
    /// By entry and checksum: what a picture is called where the text gives it no caption.
    captions: HashMap<(String, String), String>,
    plans: HashMap<String, Plan>,
    /// By id.
    pages: HashMap<&'a str, &'a Page>,
    calendars: Calendars,
    /// When the time for calculations is used up.
    until: Instant,
}

/// Text that is Markdown already, but where a line begins: there `- `, `# `, `> `, `1. ` or `---` would make it a
/// list, a heading, a quotation or a rule.
fn line_start(text: &str) -> String {
    let ends = |rest: &str| rest.chars().next().is_none_or(char::is_whitespace);
    let marks = text.trim_start_matches('#');
    let after = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let digits = text.len() - after.len();
    if text.starts_with('>')
        || (text.starts_with(['-', '+']) && (ends(&text[1..]) || text.starts_with("--")))
        || (text.starts_with('#') && ends(marks))
    {
        format!("\\{text}")
    } else if digits > 0 && after.starts_with(['.', ')']) && ends(&after[1..]) {
        format!("{}\\{after}", &text[..digits])
    } else {
        text.into()
    }
}

/// Plain text on one line, as Markdown.
fn one_line(text: &str) -> String {
    escape(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

impl<'a> Writer<'a> {
    pub fn new(
        u: &'a Universe,
        timeline: &'a str,
        pages: &'a [Page],
        names: HashMap<String, String>,
        places: HashMap<String, String>,
        until: Instant,
    ) -> Result<Self, CoreError> {
        let types: HashSet<&String> = pages.iter().map(|p| &p.type_id).collect();
        // A damaged type (`sws validate` names it) takes only its own fields out of the files.
        let plans = types
            .iter()
            .map(|t| (t.to_string(), u.plan(t).unwrap_or_default()));
        let plans = plans.collect();
        let fields = types
            .into_iter()
            .map(|t| (t.clone(), u.effective_fields(t).unwrap_or_default()));
        let mut stmt = u.conn.prepare("SELECT key, label FROM canon_status")?;
        let statuses = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut stmt = (u.conn).prepare(
            "SELECT entity_id, sha256, caption FROM attachment WHERE trim(caption) <> ''",
        )?;
        let captions = stmt.query_map([], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))?;
        Ok(Writer {
            captions: captions.collect::<Result<_, _>>()?,
            fields: fields.collect(),
            statuses: statuses.collect::<Result<_, _>>()?,
            relationships: u.every_relationship(timeline)?,
            names,
            places,
            plans,
            pages: pages.iter().map(|p| (p.id.as_str(), p)).collect(),
            calendars: u.calendars()?,
            until,
        })
    }

    /// The text of the file at `place`. `old` gives the one it has now, or nothing.
    pub fn text(
        &self,
        page: &Page,
        place: &str,
        old: &dyn Fn() -> String,
    ) -> Result<String, CoreError> {
        let fields = &self.fields[&page.type_id];
        let mut out = format!(
            "---\ntitle: {}\ntype: {}\n",
            yaml(&page.name),
            yaml(&page.type_name)
        );
        for (key, list) in [("aliases", &page.aliases), ("tags", &page.tags)] {
            if !list.is_empty() {
                out += &format!("{key}: {}\n", yaml(list));
            }
        }
        out += &format!("status: {}\n", yaml(self.status(&page.status)));
        for end in ["from", "to"] {
            let date = entered(&page.dates, end);
            if !date.is_empty() {
                out += &format!("{end}: {}\n", yaml(date));
            }
        }
        if !page.caption.trim().is_empty() {
            out += &format!("caption: {}\n", yaml(&self.led(place, &page.caption)));
        }
        let related = self.relationships.of(&page.id, fields, &page.values)?;
        out += &self.head_fields(place, fields, &page.values, &related);
        out += &self.calculated(page, old);
        out += &format!("---\n\n# {}\n", self.name(&page.name));
        if !page.summary.trim().is_empty() {
            let summary = escape(page.summary.trim());
            let lines: Vec<_> = summary.lines().map(line_start).collect();
            out += &format!("\n{}\n", lines.join("\n"));
        }
        if !page.body.trim().is_empty() {
            // The pictures themselves are not among these files.
            let body = without_pictures(&page.body, |sha, caption| {
                let kept = self.captions.get(&(page.id.clone(), sha.into()));
                let own = Some(caption).filter(|c| !c.trim().is_empty());
                match own.or(kept.map(|c| &**c)) {
                    Some(caption) => format!("*Picture: {}*", self.name(caption)),
                    None => "*Picture*".into(),
                }
            });
            let body = self.led(place, &body);
            let body = body.trim_end();
            out += &format!("\n{body}\n{}", missing_fence(body));
        }
        if !page.sources.trim().is_empty() {
            out += "\n## Sources\n\n";
            for source in page.sources.lines().filter(|s| !s.trim().is_empty()) {
                out += &format!("- {}\n", line_start(&one_line(source)));
            }
        }
        if !related.is_empty() {
            out += "\n## Relationships\n\n";
            for r in &related {
                out += &self.sentence(page, place, r);
            }
        }
        Ok(out)
    }

    /// The text with its links leading to the files of the entries.
    fn led(&self, place: &str, text: &str) -> String {
        let to = |id: &str| Some((self.name(self.names.get(id)?), self.address(place, id)?));
        readdress(text, to).unwrap_or_else(|| text.into())
    }

    fn head_fields(
        &self,
        place: &str,
        fields: &[FieldDef],
        values: &Map<String, Value>,
        related: &[Related],
    ) -> String {
        let fields = fields.iter().filter(|f| f.kind != FieldKind::Calculated);
        let value = |f: &FieldDef| match f.kind {
            FieldKind::Relationships => Some(row_in_words(f, related, &self.relationships)),
            FieldKind::Sides => Some(in_words(
                f,
                values.get(&f.key),
                related,
                &self.relationships,
            )),
            _ => Some(self.value(place, f, values.get(&f.key)?)),
        };
        let values = fields.filter_map(|f| Some((f, value(f)?)));
        section("fields", values.filter(|(_, v)| !is_empty(v)))
    }

    /// Under a heading of their own: nobody typed these, and they change by themselves. What there was no time for
    /// keeps its line, or the file would change with the speed of the computer.
    fn calculated(&self, page: &Page, old: &dyn Fn() -> String) -> String {
        let linked = |id: &str| self.pages.get(id).map(|p| p.source());
        let plan = &self.plans[&page.type_id];
        let mut all = plan.work_out(page.source(), &linked, &self.calendars, Some(self.until));
        if all.iter().any(|c| c.out_of_time()) {
            let old = worked_out(&old());
            for c in all.iter_mut().filter(|c| c.out_of_time()) {
                let field = self.fields[&page.type_id].iter().find(|f| f.key == c.key);
                let line = field.and_then(|f| old.get(&label(f)));
                c.shown = line.cloned().unwrap_or_default();
            }
        }
        let fields = &self.fields[&page.type_id];
        let shown = all.iter().filter(|c| !c.shown.is_empty());
        let shown =
            shown.filter_map(|c| Some((fields.iter().find(|f| f.key == c.key)?, json!(c.shown))));
        section("worked_out", shown)
    }

    /// A field's value as the author knows it: names and labels, not ids and keys.
    fn value(&self, place: &str, f: &FieldDef, value: &Value) -> Value {
        match (f.kind, value) {
            (FieldKind::RichText, Value::String(text)) => json!(self.led(place, text)),
            (FieldKind::Enum, Value::String(key)) => {
                let option = f.options.iter().find(|o| o.key == *key);
                json!(option.map_or(key, |o| &o.label))
            }
            (FieldKind::Reference, Value::String(id)) => json!(self.names.get(id).unwrap_or(id)),
            (FieldKind::ReferenceList, Value::Array(ids)) => {
                let name = |id: &Value| match id.as_str().and_then(|id| self.names.get(id)) {
                    Some(name) => json!(name),
                    None => id.clone(),
                };
                ids.iter().map(name).collect()
            }
            (FieldKind::Date, Value::Object(date)) => {
                let ends = ["from", "to"].map(|end| (end.to_string(), json!(entered(date, end))));
                Value::Object(ends.into_iter().filter(|(_, d)| !is_empty(d)).collect())
            }
            _ => value.clone(),
        }
    }

    fn status<'b>(&'b self, key: &'b str) -> &'b str {
        self.statuses.get(key).map_or(key, |label| label)
    }

    /// A name on one line, as Markdown.
    fn name(&self, name: &str) -> String {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        escape(named(&name))
    }

    /// The way from the file at `place` to that of an entry, if it has one.
    fn address(&self, place: &str, id: &str) -> Option<String> {
        let from: Vec<&str> = place.split('/').collect();
        let to: Vec<&str> = self.places.get(id)?.split('/').collect();
        let up = &from[..from.len() - 1];
        let same = up.iter().zip(&to).take_while(|(a, b)| a == b).count();
        let way = "../".repeat(up.len() - same) + &to[same..].join("/");
        // What an address or Markdown would read as something else. Names have no `<`, `>` or `\`.
        let mut out = String::new();
        for c in way.chars() {
            match c {
                '%' | '#' | '&' | '`' => out += &format!("%{:02X}", c as u32),
                c => out.push(c),
            }
        }
        Some(out)
    }

    fn sentence(&self, page: &Page, place: &str, r: &Related) -> String {
        let link = |id: &str, name: &str| match self.address(place, id) {
            Some(address) => format!("[{}](<{address}>)", self.name(name)),
            None => self.name(name),
        };
        let mut out = format!(
            "- {} {} {}",
            self.name(&page.name),
            one_line(&r.phrase),
            link(&r.other.id, &r.other.name)
        );
        match (r.from.trim(), r.to.trim()) {
            ("", "") => {}
            (from, "") => out += &format!(", from {}", one_line(from)),
            ("", to) => out += &format!(", until {}", one_line(to)),
            (from, to) => out += &format!(", from {} to {}", one_line(from), one_line(to)),
        }
        let mut more = vec![];
        if !r.status.trim().is_empty() {
            more.push(one_line(&r.status));
        }
        if r.canon_status != page.status {
            more.push(one_line(self.status(&r.canon_status)));
        }
        if let Some(who) = &r.claimed_by {
            more.push(format!("according to {}", link(&who.id, &who.name)));
        }
        if !more.is_empty() {
            out += &format!(" ({})", more.join("; "));
        }
        out + "\n"
    }
}

/// The line that ends a code block the article leaves open, which would swallow what follows.
fn missing_fence(body: &str) -> String {
    if !body.contains("```") && !body.contains("~~~") {
        return String::new();
    }
    let more = format!("{body}\n\n# x");
    let open = parser(&more)
        .into_offset_iter()
        .find(|(event, range)| {
            matches!(
                event,
                Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(_)))
            ) && range.end == more.len()
        })
        .map(|(_, range)| more[range].trim_start());
    let Some(open) = open else {
        return String::new();
    };
    let sign = open.chars().next().unwrap_or('`');
    let fence: String = open.chars().take_while(|c| *c == sign).collect();
    fence + "\n"
}

fn label(f: &FieldDef) -> String {
    f.label.chars().take(150).collect()
}

/// What stands under `worked_out` in a file of the app.
fn worked_out(text: &str) -> HashMap<String, String> {
    let lines = text.lines().skip_while(|l| *l != "worked_out:").skip(1);
    let lines = lines.take_while(|l| l.starts_with("  "));
    // Label and value are JSON strings.
    let read = |line: &str| {
        let mut parts = serde_json::Deserializer::from_str(line).into_iter::<String>();
        let label = parts.next()?.ok()?;
        let rest = line[parts.byte_offset()..].strip_prefix(": ")?;
        Some((label, serde_json::from_str(rest).ok()?))
    };
    lines.filter_map(|l| read(l.trim_start())).collect()
}

/// Labels and values under a heading in the head of a file; nothing at all without any.
fn section<'a>(title: &str, values: impl Iterator<Item = (&'a FieldDef, Value)>) -> String {
    let mut out = String::new();
    let mut used = HashSet::new();
    for (f, value) in values {
        // The same key twice, or one of more than 1024 characters, would make the head unreadable.
        let label = label(f);
        let label = (1..)
            .map(|n| match n {
                1 => label.clone(),
                n => format!("{label} ({n})"),
            })
            .find(|label| used.insert(label.clone()))
            .expect("an unused label exists");
        out += &format!("  {}: {}\n", yaml(&label), yaml(&value));
    }
    match out.is_empty() {
        true => out,
        false => format!("{title}:\n{out}"),
    }
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => false,
    }
}

/// Any value on one line. JSON is YAML, but for a few characters that YAML wants escaped as well; they can only
/// stand in quoted text.
fn yaml(value: &(impl Serialize + ?Sized)) -> String {
    let json = serde_json::to_string(value).expect("plain values");
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        match c {
            '\u{7f}'..='\u{9f}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{feff}'
            | '\u{fffe}'
            | '\u{ffff}' => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_text_stays_one_quoted_line_that_reads_back_as_itself() {
        let nasty = "a\"b\\c\n---\r\n\t\0\u{1b}\u{7f}\u{85}\u{2028}\u{2029}\u{feff}\u{ffff} - #: {x} 'é' حكاية 🜁";
        let quoted = yaml(nasty);
        assert!(quoted.starts_with('"') && quoted.ends_with('"'));
        // The characters YAML allows in a file, without its line breaks.
        assert!(quoted.chars().all(|c| matches!(c,
            ' '..='~' | '\u{a0}'..='\u{2027}' | '\u{202a}'..='\u{fefe}' | '\u{ff00}'..='\u{fffd}' | '\u{10000}'..)));
        assert_eq!(serde_json::from_str::<String>(&quoted).unwrap(), nasty);
    }
}
