//! The author's own folders for entries. An entry is in one folder or in none, the same in every timeline.
//! Every change goes through `file`, which keeps the rules; what it returns undoes it.
//! Design: docs/superpowers/specs/2026-12-23-folders-design.md.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, ToSql, named_params, params};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::browse::{BY_IDS, LIVE, SUMMARY_COLUMNS, split_aliases};
use crate::entries::refused;
use crate::resolve::{Fact, resolved};
use crate::{CoreError, EntrySummary, Universe};

const MAX_LEVELS: usize = 20;
const MAX_NAME: usize = 100;
/// How many entries the filter lists.
const LIMIT: usize = 200;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Folder {
    pub id: String,
    pub name: String,
    /// Always a folder that is in the list too, and never one inside this folder.
    pub parent_id: Option<String>,
    /// The entries the timeline shows in it and in the folders inside.
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Folders {
    /// By name, whatever folder they are in.
    pub folders: Vec<Folder>,
    /// How many entries the timeline shows that are in no folder.
    pub unfiled: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FiledEntry {
    pub entry: EntrySummary,
    pub folder_id: Option<String>,
}

/// What the sidebar's filter finds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FiledMatches {
    /// The folders whose own name matches.
    pub folders: Vec<String>,
    pub entries: Vec<FiledEntry>,
    /// There are more entries than are listed.
    pub more: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FolderPlace {
    pub name: String,
    pub parent_id: Option<String>,
}

/// `before` is null for a new folder, `after` for a deleted one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FolderChange {
    pub id: String,
    pub before: Option<FolderPlace>,
    pub after: Option<FolderPlace>,
}

/// The folder an entry was in and is in now; null is none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EntryMove {
    pub id: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// What a change to the folders did, for `undo_filing`. Both lists are empty if nothing changed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Filing {
    pub folders: Vec<FolderChange>,
    pub entries: Vec<EntryMove>,
}

type Places = BTreeMap<String, FolderPlace>;

pub(crate) fn folder_entries_sql() -> String {
    let filter = format!(
        "{LIVE} AND x.entity_id IN (SELECT entity_id FROM entity_folder WHERE folder_id = :id)"
    );
    format!(
        "SELECT {SUMMARY_COLUMNS} FROM ({}) q",
        resolved(Fact::Entity, &filter)
    )
}

/// A row that names a folder that is gone counts as none, so that its entry isn't hidden.
pub(crate) fn unfiled_sql() -> String {
    let filter = format!(
        "{LIVE} AND NOT EXISTS (SELECT 1 FROM entity_folder ef JOIN folder f ON f.id = ef.folder_id
                                WHERE ef.entity_id = x.entity_id)"
    );
    format!(
        "SELECT {SUMMARY_COLUMNS} FROM ({}) q",
        resolved(Fact::Entity, &filter)
    )
}

/// `columns` of every live entry, and the folder it is in.
pub(crate) fn filed_sql(columns: &str) -> String {
    format!(
        "SELECT {columns}, (SELECT ef.folder_id FROM entity_folder ef WHERE ef.entity_id = q.entity_id) AS folder_id
         FROM ({}) q",
        resolved(Fact::Entity, LIVE)
    )
}

/// The order of a list: big and small letters are the same, and numbers count as numbers (2 before 10).
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    /// Without leading zeros, its length first: exact for any number of digits.
    Number(usize, String),
    Text(String),
}

fn sort_key(name: &str) -> Vec<Part> {
    let name: Vec<char> = name.to_lowercase().chars().collect();
    name.chunk_by(|a, b| a.is_ascii_digit() == b.is_ascii_digit())
        .map(|part| {
            let text: String = part.iter().collect();
            match part[0].is_ascii_digit() {
                true => {
                    let digits = text.trim_start_matches('0');
                    Part::Number(digits.len(), digits.into())
                }
                false => Part::Text(text),
            }
        })
        .collect()
}

fn by_name(entries: &mut [EntrySummary]) {
    entries.sort_by_cached_key(|e| (sort_key(&e.name), e.id.clone()));
}

fn read(conn: &Connection) -> Result<Places, CoreError> {
    let mut stmt = conn.prepare("SELECT id, name, parent_id FROM folder")?;
    let rows = stmt.query_map([], |r| {
        let (name, parent_id) = (r.get(1)?, r.get(2)?);
        Ok((r.get(0)?, FolderPlace { name, parent_id }))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Every folder's level, those above first. In a damaged universe a folder may be missing the one it is in,
/// or be inside itself: it is put at the top, so that nothing in it is hidden. Returns those as well.
fn levels(folders: &mut Places) -> (Vec<(String, usize)>, Vec<String>) {
    let ids: HashSet<String> = folders.keys().cloned().collect();
    let mut moved = vec![];
    let mut inside: HashMap<String, Vec<String>> = HashMap::new();
    let mut waiting = vec![];
    for (id, place) in folders.iter_mut() {
        if let Some(parent) = &place.parent_id
            && ids.contains(parent)
        {
            inside.entry(parent.clone()).or_default().push(id.clone());
            continue;
        }
        if place.parent_id.take().is_some() {
            moved.push(id.clone());
        }
        waiting.push((id.clone(), 1));
    }
    let (mut order, mut seen) = (vec![], HashSet::new());
    let mut rest = folders.keys().cloned().collect::<Vec<_>>().into_iter();
    loop {
        while let Some((id, level)) = waiting.pop() {
            if seen.insert(id.clone()) {
                let below = inside.remove(&id).unwrap_or_default();
                waiting.extend(below.into_iter().map(|b| (b, level + 1)));
                order.push((id, level));
            }
        }
        // What the top doesn't lead to runs in a circle, or hangs on one.
        let Some(mut at) = rest.find(|id| !seen.contains(id)) else {
            return (order, moved);
        };
        let mut way = HashSet::new();
        while way.insert(at.clone()) {
            at = folders[&at].parent_id.clone().expect("not at the top");
        }
        folders.get_mut(&at).expect("a folder").parent_id = None;
        moved.push(at.clone());
        waiting.push((at, 1));
    }
}

/// The names of folders that are inside themselves, one for each circle.
pub(crate) fn circles(conn: &Connection) -> Result<Vec<String>, CoreError> {
    let stored = read(conn)?;
    let (_, mut moved) = levels(&mut stored.clone());
    moved.retain(|id| {
        let parent = stored[id].parent_id.as_ref();
        parent.is_some_and(|p| stored.contains_key(p))
    });
    Ok(moved.iter().map(|id| stored[id].name.clone()).collect())
}

/// What only one folder may have: its name, whatever the letters' size, in the folder it is in.
fn spot(place: &FolderPlace) -> (Option<&str>, String) {
    (place.parent_id.as_deref(), place.name.to_lowercase())
}

/// What the app would refuse about the folders of an import, if anything.
pub(crate) fn not_allowed(conn: &Connection) -> Result<Option<String>, CoreError> {
    if let Some(name) = circles(conn)?.first() {
        return Ok(Some(format!("the folder {name} is inside itself")));
    }
    let places = read(conn)?;
    let mut spots = HashSet::new();
    Ok(places.values().find_map(|p| {
        if p.name.trim().is_empty() {
            return Some("a folder has no name".into());
        }
        let twice = !spots.insert(spot(p));
        twice.then(|| format!("two folders in one place are called {}", p.name))
    }))
}

fn checked(name: &str) -> Result<String, CoreError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(refused("A folder needs a name"));
    }
    if name.chars().count() > MAX_NAME {
        return Err(refused(format!(
            "A folder's name can have {MAX_NAME} characters at most"
        )));
    }
    Ok(name.into())
}

fn no_folder() -> CoreError {
    CoreError::NotFound("That folder".into())
}

impl Universe {
    /// The folders as they are shown, with their levels.
    fn places(&self) -> Result<(Places, Vec<(String, usize)>), CoreError> {
        let mut places = read(&self.conn)?;
        let (order, _) = levels(&mut places);
        Ok((places, order))
    }

    /// Every folder, whatever the timeline; the counts are the timeline's.
    pub fn folders(&self, timeline: &str) -> Result<Folders, CoreError> {
        let (places, order) = self.places()?;
        let mut counts: HashMap<&str, u32> = places.keys().map(|id| (id.as_str(), 0)).collect();
        let mut unfiled = 0;
        let ids = self.ids_then(timeline)?;
        let mut of: Vec<(&str, &dyn ToSql)> = vec![(":tl", &timeline)];
        let mut filter = String::new();
        if let Some(ids) = &ids {
            of.push((":ids", ids));
            filter = format!("WHERE {BY_IDS}");
        }
        let mut stmt = self.conn.prepare(&format!(
            "SELECT folder_id, count(*) FROM ({}) x {filter} GROUP BY folder_id",
            filed_sql("q.entity_id")
        ))?;
        let mut rows = stmt.query(&of[..])?;
        while let Some(r) = rows.next()? {
            let folder: Option<String> = r.get(0)?;
            let count: u32 = r.get(1)?;
            match folder.and_then(|f| counts.get_mut(f.as_str())) {
                Some(n) => *n = count,
                None => unfiled += count,
            }
        }
        for (id, _) in order.iter().rev() {
            if let Some(parent) = &places[id].parent_id {
                let inside = counts[id.as_str()];
                *counts.get_mut(parent.as_str()).expect("a folder") += inside;
            }
        }
        let mut folders: Vec<Folder> = places
            .iter()
            .map(|(id, place)| Folder {
                id: id.clone(),
                name: place.name.clone(),
                parent_id: place.parent_id.clone(),
                count: counts[id.as_str()],
            })
            .collect();
        folders.sort_by_cached_key(|f| (sort_key(&f.name), f.id.clone()));
        Ok(Folders { folders, unfiled })
    }

    /// The entries the timeline shows directly in a folder, or in none.
    pub fn folder_entries(
        &self,
        timeline: &str,
        folder: Option<&str>,
    ) -> Result<Vec<EntrySummary>, CoreError> {
        let mut entries = match folder {
            Some(id) => self.summaries(
                timeline,
                &folder_entries_sql(),
                named_params! {":tl": timeline, ":id": id},
            )?,
            None => self.summaries(timeline, &unfiled_sql(), named_params! {":tl": timeline})?,
        };
        by_name(&mut entries);
        Ok(entries)
    }

    /// Folders and entries with `text` in their name, or in another name of an entry.
    pub fn filter_filed(&self, timeline: &str, text: &str) -> Result<FiledMatches, CoreError> {
        let needle = text.trim().to_lowercase();
        let mut found = FiledMatches {
            folders: vec![],
            entries: vec![],
            more: false,
        };
        if needle.is_empty() {
            return Ok(found);
        }
        let (places, _) = self.places()?;
        let matches = |name: &str| name.to_lowercase().contains(&needle);
        let named = places.iter().filter(|(_, place)| matches(&place.name));
        found.folders = named.map(|(id, _)| id.clone()).collect();
        // shortcut: reads every name, because SQLite only folds A to Z; an index if it gets too slow.
        let mut stmt = self.conn.prepare(&filed_sql(SUMMARY_COLUMNS))?;
        let mut rows = stmt.query(named_params! {":tl": timeline})?;
        while let Some(r) = rows.next()? {
            let entry = EntrySummary {
                id: r.get(0)?,
                name: r.get(1)?,
                summary: r.get(2)?,
                aliases: split_aliases(r.get(3)?),
                perhaps: false,
            };
            if matches(&entry.name) || entry.aliases.iter().any(|a| matches(a)) {
                let folder_id: Option<String> = r.get(4)?;
                found.entries.push(FiledEntry {
                    entry,
                    folder_id: folder_id.filter(|id| places.contains_key(id)),
                });
            }
        }
        self.keep_then(timeline, &mut found.entries, |f| &mut f.entry)?;
        let key = |f: &FiledEntry| (sort_key(&f.entry.name), f.entry.id.clone());
        found.entries.sort_by_cached_key(key);
        found.more = found.entries.len() > LIMIT;
        found.entries.truncate(LIMIT);
        Ok(found)
    }

    pub fn create_folder(&self, name: &str, parent: Option<&str>) -> Result<Filing, CoreError> {
        self.change_folder(FolderChange {
            id: uuid::Uuid::now_v7().to_string(),
            before: None,
            after: Some(FolderPlace {
                name: checked(name)?,
                parent_id: parent.map(String::from),
            }),
        })
    }

    pub fn rename_folder(&self, id: &str, name: &str) -> Result<Filing, CoreError> {
        let name = checked(name)?;
        let place = self.places()?.0.remove(id).ok_or_else(no_folder)?;
        let parent_id = place.parent_id.clone();
        self.change_folder(FolderChange {
            id: id.into(),
            before: Some(place),
            after: Some(FolderPlace { name, parent_id }),
        })
    }

    fn change_folder(&self, change: FolderChange) -> Result<Filing, CoreError> {
        self.file(Filing {
            folders: vec![change],
            entries: vec![],
        })
    }

    /// Moves entries and folders into the folder `to`, or out of every folder. What is inside a folder that is
    /// moved too goes along with it.
    pub fn move_to_folder(
        &self,
        entries: &[String],
        folders: &[String],
        to: Option<&str>,
    ) -> Result<Filing, CoreError> {
        let (places, _) = self.places()?;
        let to = to.map(String::from);
        let chosen: BTreeSet<&String> = folders.iter().collect();
        let goes_along = |folder: &Option<String>| {
            let mut at = folder.as_ref();
            while let Some(id) = at {
                if chosen.contains(id) {
                    return true;
                }
                at = places[id].parent_id.as_ref();
            }
            false
        };
        let mut filing = Filing::default();
        for id in &chosen {
            let before = places.get(*id).ok_or_else(no_folder)?;
            if !goes_along(&before.parent_id) {
                filing.folders.push(FolderChange {
                    id: id.to_string(),
                    before: Some(before.clone()),
                    after: Some(FolderPlace {
                        name: before.name.clone(),
                        parent_id: to.clone(),
                    }),
                });
            }
        }
        for id in entries.iter().collect::<BTreeSet<_>>() {
            let before = self.folder_of(id)?;
            let before = before.ok_or_else(|| CoreError::NotFound("That entry".into()))?;
            if !goes_along(&before) {
                filing.entries.push(EntryMove {
                    id: id.clone(),
                    before,
                    after: to.clone(),
                });
            }
        }
        self.file(filing)
    }

    /// Deletes the folder alone: what is in it, archived entries too, moves up to where the folder was.
    pub fn delete_folder(&self, id: &str) -> Result<Filing, CoreError> {
        let (mut places, _) = self.places()?;
        let gone = places.remove(id).ok_or_else(no_folder)?;
        let up = gone.parent_id.clone();
        let names_in = |folder: Option<&str>| -> HashSet<String> {
            let there = places.values().filter(|p| p.parent_id.as_deref() == folder);
            there.map(|p| p.name.to_lowercase()).collect()
        };
        let (mut taken, own) = (names_in(up.as_deref()), names_in(Some(id)));
        let mut filing = Filing::default();
        for (child, place) in &places {
            if place.parent_id.as_deref() != Some(id) {
                continue;
            }
            let mut name = place.name.clone();
            if taken.contains(&name.to_lowercase()) {
                let numbered = (2..).map(|n| {
                    let end = format!(" ({n})");
                    let start: String = place.name.chars().take(MAX_NAME - end.len()).collect();
                    start + &end
                });
                // Not a name another folder in here has and may keep.
                let mut free = numbered.filter(|name| {
                    let name = name.to_lowercase();
                    !taken.contains(&name) && !own.contains(&name)
                });
                name = free.next().expect("an unused name exists");
            }
            taken.insert(name.to_lowercase());
            filing.folders.push(FolderChange {
                id: child.clone(),
                before: Some(place.clone()),
                after: Some(FolderPlace {
                    name,
                    parent_id: up.clone(),
                }),
            });
        }
        let mut stmt = self
            .conn
            .prepare("SELECT entity_id FROM entity_folder WHERE folder_id = ?1")?;
        for entry in stmt.query_map([id], |r| r.get(0))? {
            filing.entries.push(EntryMove {
                id: entry?,
                before: Some(id.into()),
                after: up.clone(),
            });
        }
        filing.folders.push(FolderChange {
            id: id.into(),
            before: Some(gone),
            after: None,
        });
        self.file(filing)
    }

    /// Takes back what `filing` did. All of it or, if something in it has changed since, nothing; entries
    /// deleted since are left out. The result does it again.
    pub fn undo_filing(&self, filing: &Filing) -> Result<Filing, CoreError> {
        let blank = |p: &FolderPlace| p.name.trim().is_empty();
        if filing
            .folders
            .iter()
            .any(|f| f.before.as_ref().is_some_and(blank))
        {
            return Err(refused("A folder needs a name"));
        }
        let filing = filing.clone();
        let folders = filing.folders.into_iter().map(|f| FolderChange {
            before: f.after,
            after: f.before,
            ..f
        });
        let entries = filing.entries.into_iter().map(|e| EntryMove {
            before: e.after,
            after: e.before,
            ..e
        });
        self.file(Filing {
            folders: folders.collect(),
            entries: entries.collect(),
        })
    }

    /// The folder an entry is in. The outer `None`: there is no such entry.
    fn folder_of(&self, entry: &str) -> Result<Option<Option<String>>, CoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT f.id FROM entity e LEFT JOIN entity_folder ef ON ef.entity_id = e.id
             LEFT JOIN folder f ON f.id = ef.folder_id WHERE e.id = ?1",
        )?;
        Ok(stmt.query_row([entry], |r| r.get(0)).optional()?)
    }

    /// Makes the changes, if everything still is as each `before` says and the rules hold afterwards.
    fn file(&self, mut filing: Filing) -> Result<Filing, CoreError> {
        let stale = || {
            CoreError::Stale("The folders have changed in the meantime, so nothing was done".into())
        };
        let (mut folders, mut entries) = (HashSet::new(), HashSet::new());
        if !filing.folders.iter().all(|f| folders.insert(&f.id))
            || !filing.entries.iter().all(|e| entries.insert(&e.id))
        {
            return Err(refused(
                "A folder or an entry can't be changed twice at once",
            ));
        }
        let tx = self.conn.unchecked_transaction()?;
        filing.folders.retain(|f| f.before != f.after);
        let mut entries = vec![];
        for entry in filing.entries.into_iter().filter(|e| e.before != e.after) {
            match self.folder_of(&entry.id)? {
                Some(now) if now == entry.before => entries.push(entry),
                Some(_) => return Err(stale()),
                None => {}
            }
        }
        filing.entries = entries;

        let mut now = read(&tx)?;
        let (order, damaged) = levels(&mut now);
        let mut then = now.clone();
        for f in &filing.folders {
            if now.get(&f.id) != f.before.as_ref() {
                return Err(stale());
            }
            match &f.after {
                Some(place) => then.insert(f.id.clone(), place.clone()),
                None => then.remove(&f.id),
            };
        }
        let places = filing.folders.iter().filter_map(|f| f.after.as_ref());
        let mut goals = places
            .filter_map(|p| p.parent_id.as_ref())
            .chain(filing.entries.iter().filter_map(|e| e.after.as_ref()));
        if goals.any(|id| !then.contains_key(id)) {
            return Err(no_folder());
        }
        let mut names: HashMap<_, usize> = HashMap::new();
        for place in then.values() {
            *names.entry(spot(place)).or_default() += 1;
        }
        for place in filing.folders.iter().filter_map(|f| f.after.as_ref()) {
            if names[&spot(place)] > 1 {
                return Err(refused(format!(
                    "There is already a folder called \"{}\" there",
                    place.name
                )));
            }
        }
        // A new folder that is deleted again must be empty.
        if then.values().any(|p| {
            p.parent_id
                .as_ref()
                .is_some_and(|id| !then.contains_key(id))
        }) {
            return Err(stale());
        }
        let (order_then, circles) = levels(&mut then);
        if !circles.is_empty() {
            return Err(refused(
                "A folder can't go into itself or into a folder inside it",
            ));
        }
        // An import may have more levels: those can still be moved up.
        let was: HashMap<String, usize> = order.into_iter().collect();
        if order_then
            .iter()
            .any(|(id, level)| *level > MAX_LEVELS && was.get(id).is_none_or(|was| level > was))
        {
            return Err(refused(format!(
                "Folders can go {MAX_LEVELS} levels deep at most"
            )));
        }

        if filing.folders.is_empty() && filing.entries.is_empty() {
            return Ok(filing);
        }
        tx.execute_batch("PRAGMA defer_foreign_keys = ON")?;
        for id in damaged {
            tx.execute("UPDATE folder SET parent_id = NULL WHERE id = ?1", [id])?;
        }
        for f in &filing.folders {
            if let Some(place) = &f.after {
                tx.execute(
                    "INSERT INTO folder(id, name, parent_id) VALUES (?1, ?2, ?3)
                     ON CONFLICT(id) DO UPDATE SET name = excluded.name, parent_id = excluded.parent_id",
                    params![f.id, place.name, place.parent_id],
                )?;
            }
        }
        let mut put = tx.prepare(
            "INSERT INTO entity_folder(entity_id, folder_id) VALUES (?1, ?2)
             ON CONFLICT(entity_id) DO UPDATE SET folder_id = excluded.folder_id",
        )?;
        let mut take_out = tx.prepare("DELETE FROM entity_folder WHERE entity_id = ?1")?;
        for e in &filing.entries {
            match &e.after {
                Some(folder) => put.execute([&e.id, folder])?,
                None => take_out.execute([&e.id])?,
            };
        }
        drop((put, take_out));
        for f in filing.folders.iter().filter(|f| f.after.is_none()) {
            let used: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM entity_folder WHERE folder_id = ?1)",
                [&f.id],
                |r| r.get(0),
            )?;
            if used {
                return Err(stale());
            }
            tx.execute("DELETE FROM folder WHERE id = ?1", [&f.id])?;
        }
        tx.commit()?;
        Ok(filing)
    }
}
