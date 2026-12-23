//! Pictures and files attached to entries (#24). Like tags, the list belongs to the entry in every timeline.
//! Design: docs/superpowers/specs/2026-12-23-attachments-design.md.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::path::{Path, PathBuf};

use image::ImageReader;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, named_params};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::archive::{copy_hashed, is_asset, list, not_during_backup};
use crate::entries::refused;
use crate::pictures::{Framing, KEPT_SIDE, MAX_FILE, Picture, page_of, picture_ext};
use crate::universe::folder_name;
use crate::{CoreError, Universe};

/// The extension of every stored file that isn't a picture: a double-click in `assets/` starts nothing.
const OTHER: &str = "bin";

/// What a double-click runs on some system. This stops accidents, not a determined attacker.
/// Disk images and archives of Windows are here too: what comes out of them can lose its "from the internet" mark.
const PROGRAMS: &str = "accde action ade apk app appimage appinstaller application appref-ms appx appxbundle bash bat \
    cab chm cjs cmd com command cpl csh deb desktop diagcab diagpkg dll dmg exe fish flatpakref gadget \
    hlp hta img inf iqy iso jar jnlp js jse ksh library-ms lnk mde mjs msc msi msix msixbundle msp mst \
    msu ocx php pif pkg pl ps1 ps1xml psc1 psd1 psm1 py pyc pyw pyz pyzw rb rbw rdp reg rpm run scf scr \
    sct search-ms settingcontent-ms sh shb shs snap sys theme udl url vb vbe vbs vhd vhdx webloc website \
    workflow ws wsb wsc wsf wsh xbap xll zsh";

/// One picture or file of an entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Attachment {
    pub sha256: String,
    /// The file's name as it was added.
    pub name: String,
    pub caption: String,
    /// Whether it can be drawn; anything else is only listed.
    pub picture: bool,
    /// What it is, for reading: `PNG`, `PDF`; empty if the name doesn't say.
    pub kind: String,
    pub bytes: f64,
    /// 0 for anything but a picture.
    pub width: u32,
    pub height: u32,
    /// Whether it is one of the pictures of the entry's fact box, and how it is placed there.
    pub in_box: bool,
    pub framing: Framing,
}

/// The fact box has places for no more.
const IN_BOX: usize = 6;

/// An attachment as `set_attachments` takes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AttachmentEdit {
    pub sha256: String,
    pub caption: String,
    pub in_box: bool,
    pub framing: Framing,
}

/// What came of adding a file: the entry's list, and which of them the file is; it may have been there already.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Attached {
    pub sha256: String,
    pub list: Vec<Attachment>,
}

/// An attachment as the history knows it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PastAttachment {
    pub sha256: String,
    pub name: String,
    pub caption: String,
    pub in_box: bool,
    pub framing: Framing,
    /// The file was deleted since, so it can't come back.
    pub gone: bool,
}

impl From<Attachment> for PastAttachment {
    fn from(a: Attachment) -> Self {
        PastAttachment {
            sha256: a.sha256,
            name: a.name,
            caption: a.caption,
            in_box: a.in_box,
            framing: a.framing,
            gone: false,
        }
    }
}

/// Files in `assets/` that nothing shows any more. They are never deleted automatically.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UnusedFiles {
    pub count: u32,
    pub bytes: f64,
    pub files: Vec<UnusedFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UnusedFile {
    /// Its name in `assets/`, which `delete_unused_files` takes.
    pub file: String,
    /// The name the author knows it by, or `file` if there is none.
    pub name: String,
    pub kind: String,
    pub bytes: f64,
    /// The entry, type or universe that showed it last, and until when; `None` if the history doesn't say.
    pub last_used_in: Option<String>,
    pub used_until: Option<String>,
}

/// A checked file, ready to attach. Making one can take a second, so it needs no universe (and no lock).
pub struct Upload(Picture);

impl Upload {
    /// A picture as `Picture::read` takes it; anything else byte for byte.
    pub fn read(name: &str, bytes: &[u8]) -> Result<Self, CoreError> {
        if bytes.len() > MAX_FILE {
            return Err(refused("The file is larger than 40 MB"));
        }
        let safe = clean(name);
        if is_program(&safe) {
            return Err(refused(format!(
                "“{safe}” is a program, a script or a shortcut. Those can't be attached"
            )));
        }
        let name = match name.trim() {
            "" => "File",
            name => name,
        };
        Ok(Self(match picture_ext(bytes) {
            Some(_) => Picture::read(name, bytes)?,
            None => Picture::new(name, bytes.to_vec(), OTHER, 0, 0),
        }))
    }

    /// Of the file as it will be stored: a large picture is shrunk.
    pub fn sha256(&self) -> &str {
        &self.0.sha256
    }
}

/// A stored file to copy. Found with the universe; copied without it, and without the lock.
#[derive(Debug)]
pub struct StoredCopy {
    from: PathBuf,
    sha256: String,
    name: String,
}

impl StoredCopy {
    /// Copies it into `folder` under its own name, never over anything; returns where it is.
    pub fn save(&self, folder: &Path) -> Result<String, CoreError> {
        if is_program(&self.name) {
            return Err(refused(format!(
                "“{}” is a program, a script or a shortcut, so the app doesn't save a copy of it",
                self.name
            )));
        }
        if !folder.is_dir() {
            return Err(refused(format!(
                "The folder {} can't be found",
                folder.display()
            )));
        }
        let from = File::open(&self.from).map_err(|_| lost())?;
        let (stem, end) = match self.name.rfind('.') {
            Some(dot) if dot > 0 => self.name.split_at(dot),
            _ => (&*self.name, ""),
        };
        let mut number = 1;
        let (path, mut out) = loop {
            let path = folder.join(match number {
                1 => self.name.clone(),
                n => format!("{stem} ({n}){end}"),
            });
            number += 1;
            // Windows says "access denied", not "exists", where a folder has the name.
            if path.symlink_metadata().is_ok() {
                continue;
            }
            match File::create_new(&path) {
                Ok(out) => break (path, out),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(unwritten(e)),
            }
        };
        let copied = copy_hashed(from, &mut out, |_| damaged())
            .and_then(|(_, sha)| match sha == self.sha256 {
                true => Ok(out.sync_all()?),
                false => Err(damaged()),
            })
            .map_err(|e| match e {
                CoreError::Io(why) => unwritten(why),
                e => e,
            });
        drop(out);
        if copied.is_err() {
            let _ = std::fs::remove_file(&path); // this call created it
        }
        copied.map(|()| path.display().to_string())
    }
}

fn lost() -> CoreError {
    refused("The file is missing from the universe's assets folder")
}

fn damaged() -> CoreError {
    refused("The stored file is damaged: it isn't the one that was added")
}

fn unwritten(why: impl std::fmt::Display) -> CoreError {
    refused(format!("The copy couldn't be saved: {why}"))
}

/// The name without what a file system doesn't take, and without the unseen marks that turn the direction of
/// text: they can make "exe" read as "pdf". Names may come from someone else's universe.
fn clean(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let turns = |c| matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let name = &name.replace(turns, "");
    folder_name(name)
        .or_else(|_| folder_name(&format!("File {name}")))
        .unwrap_or_else(|_| "File".into())
}

/// Takes a cleaned name: Windows ignores dots and spaces at its end.
fn is_program(name: &str) -> bool {
    let end = name.rsplit_once('.').map(|(_, end)| end.to_lowercase());
    end.is_some_and(|end| PROGRAMS.split(' ').any(|p| p == end))
}

/// The name for a copy: short enough for every system, and a picture's ends in what the stored file is.
fn copy_name(name: &str, ext: &str) -> String {
    let name = clean(name);
    let (mut stem, mut end) = match name.rsplit_once('.') {
        Some((stem, end)) if !stem.is_empty() && end.len() <= 20 => (stem, end),
        _ => (&*name, ""),
    };
    if ext != OTHER {
        match &*end.to_lowercase() {
            same if same == ext || (same == "jpeg" && ext == "jpg") => {}
            "png" | "jpg" | "jpeg" | "webp" | "gif" => end = ext,
            _ => (stem, end) = (&*name, ext),
        }
    }
    let fits = |(at, c): &(usize, char)| at + c.len_utf8() <= 150;
    let short: String = stem.char_indices().take_while(fits).map(|c| c.1).collect();
    clean(&format!("{short}.{end}"))
}

fn kind(name: &str, ext: &str) -> String {
    match ext {
        "png" => "PNG".into(),
        "jpg" => "JPEG".into(),
        "webp" => "WebP".into(),
        "gif" => "GIF".into(),
        _ => match name.rsplit_once('.') {
            Some((_, end)) if end.len() <= 10 && end.bytes().all(|b| b.is_ascii_alphanumeric()) => {
                end.to_uppercase()
            }
            _ => String::new(),
        },
    }
}

/// A stored picture for the page to draw. Whatever its record says, only a real picture is handed out.
pub fn read_picture(path: &Path) -> Result<Vec<u8>, CoreError> {
    let size = path.metadata().map_err(|_| lost())?.len();
    if size > MAX_FILE as u64 {
        return Err(damaged());
    }
    let bytes = std::fs::read(path).map_err(|_| lost())?;
    let sides = picture_ext(&bytes).and_then(|_| {
        let reader = ImageReader::new(std::io::Cursor::new(&bytes));
        reader.with_guessed_format().ok()?.into_dimensions().ok()
    });
    match sides {
        Some((width, height)) if width.max(height) <= KEPT_SIDE => Ok(bytes),
        _ => Err(damaged()),
    }
}

/// The attachments of entry `:id`, in the author's order.
pub(crate) const LIST_SQL: &str = "
    SELECT t.sha256, t.name, t.caption, a.ext, a.bytes, a.width, a.height, t.in_box, t.framing
    FROM attachment t JOIN asset a ON a.sha256 = t.sha256
    WHERE t.entity_id = :id ORDER BY t.position, t.sha256";

/// Files mentioned in texts, `![caption](swu://asset/<sha256> "right 40%")`: `$from` gives the texts as
/// `body`. Each is split at the address, and the checksum starts every part but the first.
macro_rules! mentioned {
    ($from:literal) => {
        concat!(
            "SELECT substr(p.value, 1, 64) FROM (",
            $from,
            ") b, json_each('[' || replace(json_quote(b.body), 'swu://asset/', '\",\"') || ']') p
             WHERE instr(b.body, 'swu://asset/') AND p.key > 0"
        )
    };
}

/// Every file something shows now, in any timeline.
pub(crate) const SHOWN: &str = concat!(
    "SELECT sha256 FROM picture WHERE sha256 IS NOT NULL UNION SELECT sha256 FROM attachment UNION ",
    mentioned!(
        "SELECT body_md || ' ' || box_caption || ' ' || attributes AS body FROM entity_version"
    )
);

/// Every file that isn't unused: also what a text had that History can bring back.
const USED: &str = concat!(
    "SELECT sha256 FROM picture WHERE sha256 IS NOT NULL UNION SELECT sha256 FROM attachment UNION ",
    mentioned!(
        "SELECT body_md || ' ' || box_caption || ' ' || attributes AS body FROM entity_version"
    ),
    " UNION ",
    mentioned!(
        "SELECT state AS body FROM revision
         WHERE record_kind = 'entity_version' AND instr(state, 'swu://asset/')
           AND state ->> 'entity_id' IN (SELECT id FROM entity)"
    )
);

/// Id, name and timeline of every entry whose text has a picture that isn't stored.
pub(crate) const LOST_IN_TEXT: &str = "
    SELECT v.entity_id, v.name, v.timeline_id FROM entity_version v
    WHERE v.tombstone = 0 AND instr(v.body_md, 'swu://asset/') AND EXISTS (
      SELECT 1 FROM json_each('[' || replace(json_quote(v.body_md), 'swu://asset/', '\",\"') || ']') p
      WHERE p.key > 0 AND substr(p.value, 1, 64) NOT IN (SELECT sha256 FROM asset))
    ORDER BY v.vid";

/// What no universe made by the app holds, in words; for imports and `validate`.
pub(crate) fn not_allowed(conn: &Connection) -> Result<Option<String>, CoreError> {
    let sha: Option<String> = conn
        .query_row(
            "SELECT sha256 FROM asset
             WHERE typeof(bytes) <> 'integer' OR bytes NOT BETWEEN 0 AND ?1
                OR typeof(width) <> 'integer' OR width NOT BETWEEN 0 AND ?2
                OR typeof(height) <> 'integer' OR height NOT BETWEEN 0 AND ?2 LIMIT 1",
            [MAX_FILE as i64, i64::from(KEPT_SIDE)],
            |r| r.get(0),
        )
        .optional()?;
    Ok(sha.map(|sha| format!("the stored file {sha} has an impossible size")))
}

/// Where the log saw a file last.
struct LastUse {
    /// As for pictures, backgrounds too.
    owner: String,
    name: Option<String>,
    until: String,
}

impl Universe {
    /// Waits for other windows of the app: nobody deletes a file between storing it and using it.
    pub(crate) fn writing(&self) -> Result<Transaction<'_>, CoreError> {
        let now = TransactionBehavior::Immediate;
        Ok(Transaction::new_unchecked(&self.conn, now)?)
    }

    pub(crate) fn attachments(&self, id: &str) -> Result<Vec<Attachment>, CoreError> {
        let mut stmt = self.conn.prepare(LIST_SQL)?;
        let rows = stmt.query_map(named_params! {":id": id}, |r| {
            // One impossible size must not keep the author from the entry.
            let side = |at| {
                Ok::<_, rusqlite::Error>(r.get::<_, i64>(at)?.clamp(0, u32::MAX.into()) as u32)
            };
            let (name, ext): (String, String) = (r.get(1)?, r.get(3)?);
            Ok(Attachment {
                sha256: r.get(0)?,
                caption: r.get(2)?,
                picture: ext != OTHER,
                kind: kind(&name, &ext),
                bytes: r.get::<_, i64>(4)? as f64,
                width: side(5)?,
                height: side(6)?,
                in_box: r.get(7)?,
                framing: Framing::read(&r.get::<_, String>(8)?),
                name,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Adds a file at the end of the entry's list, which it returns. A file the entry already has stays as it
    /// is there.
    pub fn attach(&self, id: &str, upload: &Upload) -> Result<Vec<Attachment>, CoreError> {
        let tx = self.writing()?;
        self.require_entity(id)?;
        let sha = self.store(&upload.0)?;
        let now = self.attachments(id)?;
        if !now.iter().any(|a| a.sha256 == sha) {
            let mut wanted: Vec<PastAttachment> = now.into_iter().map(Into::into).collect();
            wanted.push(PastAttachment {
                sha256: sha,
                name: upload.0.filename.clone(),
                ..Default::default()
            });
            self.write_attachments(id, &wanted)?;
        }
        let list = self.attachments(id)?;
        tx.commit()?;
        Ok(list)
    }

    /// The entry's whole list: captions, order, and what isn't in it is removed (its file stays). `known` is what
    /// the page showed, as SHA-256s: what came to the entry since stays, at the end. A stored file the entry
    /// doesn't have is added under the name it was first stored with.
    pub fn set_attachments(
        &self,
        id: &str,
        known: &[String],
        list: &[AttachmentEdit],
    ) -> Result<Vec<Attachment>, CoreError> {
        let tx = self.writing()?;
        self.require_entity(id)?;
        let now = self.attachments(id)?;
        let (marked, before) = (
            list.iter().filter(|e| e.in_box).count(),
            now.iter().filter(|a| a.in_box).count(),
        );
        if marked > IN_BOX.max(before) {
            return Err(refused("At most six pictures fit in the fact box"));
        }
        let names: HashMap<&str, &str> = now.iter().map(|a| (&*a.sha256, &*a.name)).collect();
        let (mut seen, mut wanted) = (HashSet::new(), vec![]);
        for edit in list.iter().filter(|e| seen.insert(&e.sha256)) {
            let name = match names.get(&*edit.sha256) {
                Some(name) => name.to_string(),
                None => self.stored(&edit.sha256)?.ok_or_else(|| {
                    refused("One of these files is no longer stored in this universe. Nothing was changed")
                })?,
            };
            wanted.push(PastAttachment {
                sha256: edit.sha256.clone(),
                name,
                caption: edit.caption.clone(),
                in_box: edit.in_box,
                framing: edit.framing.clone(),
                gone: false,
            });
        }
        let new = (now.iter()).filter(|a| !seen.contains(&a.sha256) && !known.contains(&a.sha256));
        wanted.extend(new.cloned().map(PastAttachment::from));
        self.write_attachments(id, &wanted)?;
        let list = self.attachments(id)?;
        tx.commit()?;
        Ok(list)
    }

    /// Makes `wanted` the entry's list, inside the caller's transaction. The log gets
    /// only the rows that differ.
    pub(crate) fn write_attachments(
        &self,
        id: &str,
        wanted: &[PastAttachment],
    ) -> Result<(), CoreError> {
        let shas: Vec<&String> = wanted.iter().map(|w| &w.sha256).collect();
        self.conn.execute(
            "DELETE FROM attachment WHERE entity_id = ?1 AND sha256 NOT IN (SELECT value FROM json_each(?2))",
            [id, &serde_json::json!(shas).to_string()],
        )?;
        let mut write = self.conn.prepare(
            "INSERT INTO attachment(entity_id, sha256, name, caption, position, in_box, framing)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(entity_id, sha256) DO UPDATE SET name = excluded.name, caption = excluded.caption,
               position = excluded.position, in_box = excluded.in_box, framing = excluded.framing",
        )?;
        for (position, a) in wanted.iter().enumerate() {
            let (at, framing) = (position as i64, a.framing.text()?);
            write.execute((id, &a.sha256, &a.name, &a.caption, at, a.in_box, framing))?;
        }
        Ok(())
    }

    /// The name a file was first stored with, if its record and the file itself are there.
    pub(crate) fn stored(&self, sha: &str) -> Result<Option<String>, CoreError> {
        let found = self.asset(sha)?;
        Ok(found.and_then(|(name, _, path)| path.is_file().then_some(name)))
    }

    /// A stored file's name, extension and path. All of it may come from someone else, so the path is only
    /// made from our own kind of name.
    fn asset(&self, sha: &str) -> Result<Option<(String, String, PathBuf)>, CoreError> {
        let found: Option<(String, String)> = self
            .conn
            .query_row(
                "SELECT filename, ext FROM asset WHERE sha256 = ?1",
                [sha],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((name, ext)) = found else {
            return Ok(None);
        };
        let start: String = sha.chars().take(2).collect();
        let path = format!("assets/{start}/{sha}.{ext}");
        if !is_asset(&path) {
            return Err(refused("A stored file's record is damaged"));
        }
        let name = match name.trim() {
            "" => "File".into(),
            _ => name,
        };
        Ok(Some((name, ext, self.folder().join(path))))
    }

    /// Where a stored picture is, for `read_picture`.
    pub fn picture_path(&self, sha: &str) -> Result<PathBuf, CoreError> {
        match self.asset(sha)? {
            Some((_, ext, path)) if ext != OTHER => Ok(path),
            Some(_) => Err(refused("This file isn't a picture")),
            None => Err(lost()),
        }
    }

    /// Shows a stored picture for `owner`, as `set_picture` takes it. `None`: the drawn map, whatever else has a
    /// picture; only for a background.
    pub fn use_as_picture(&self, owner: &str, sha: Option<&str>) -> Result<(), CoreError> {
        let tx = self.writing()?;
        self.require_owner(owner)?;
        match sha {
            Some(sha) if !self.picture_path(sha)?.is_file() => return Err(lost()),
            None if page_of(owner) == owner => {
                return Err(refused("Only a background can be the drawn map"));
            }
            _ => {}
        }
        self.choose_picture(owner, sha)?;
        Ok(tx.commit()?)
    }

    /// An attachment of the entry, ready to be saved elsewhere.
    pub fn copy_of(&self, id: &str, sha: &str) -> Result<StoredCopy, CoreError> {
        let name: Option<String> = self
            .conn
            .query_row(
                "SELECT name FROM attachment WHERE entity_id = ?1 AND sha256 = ?2",
                [id, sha],
                |r| r.get(0),
            )
            .optional()?;
        let name = name.ok_or_else(|| refused("This file is no longer attached to the entry"))?;
        let (_, ext, from) = self.asset(sha)?.ok_or_else(lost)?;
        Ok(StoredCopy {
            from,
            sha256: sha.into(),
            name: copy_name(&name, &ext),
        })
    }

    fn used_files(&self) -> Result<HashSet<String>, CoreError> {
        let mut stmt = self.conn.prepare(USED)?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The app's files in `assets/` that nothing shows, the last used first. What else lies there is the
    /// author's own.
    pub fn unused_files(&self) -> Result<UnusedFiles, CoreError> {
        let used = self.used_files()?;
        let mut found: Vec<(String, String, u64)> = vec![];
        for sub in list(&self.folder().join("assets"))? {
            // Not through a link: it could lead anywhere.
            if !sub.symlink_metadata()?.is_dir() {
                continue;
            }
            for path in list(&sub)? {
                let part = |p: &Path| p.file_name().and_then(|n| n.to_str()).map(String::from);
                let (Some(start), Some(file)) = (part(&sub), part(&path)) else {
                    continue;
                };
                let (sha, ext) = file.split_once('.').unwrap_or((&file, ""));
                // A .tmp is what a crash left of a file being stored.
                let whole = if ext == "tmp" { OTHER } else { ext };
                if is_asset(&format!("assets/{start}/{sha}.{whole}"))
                    && (ext == "tmp" || !used.contains(sha))
                {
                    match path.symlink_metadata() {
                        Ok(there) => found.push((sha.into(), ext.into(), there.len())),
                        // Another window just finished or deleted it.
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                        Err(e) => return Err(e.into()),
                    }
                }
            }
        }
        let uses = match found.is_empty() {
            true => HashMap::new(),
            false => self.last_uses()?,
        };
        let mut places = HashMap::new();
        let mut files = vec![];
        for (sha, ext, size) in found {
            let file = format!("{sha}.{ext}");
            let last = uses.get(&sha).filter(|_| ext != "tmp");
            let recorded = || -> Result<Option<String>, CoreError> {
                let sql = "SELECT filename FROM asset WHERE sha256 = ?1 AND ext = ?2";
                let name = self.conn.query_row(sql, [&sha, &ext], |r| r.get(0));
                Ok(name.optional()?)
            };
            let name = match last.and_then(|l| l.name.clone()) {
                Some(name) => Some(name),
                None => recorded()?,
            };
            let last_used_in = match last {
                Some(last) => match places.get(&last.owner) {
                    Some(place) => Option::clone(place),
                    None => {
                        let place = self.place(&last.owner)?;
                        places.insert(last.owner.clone(), place.clone());
                        place
                    }
                },
                None => None,
            };
            files.push(UnusedFile {
                kind: name.as_deref().map_or_else(String::new, |n| kind(n, &ext)),
                name: name.unwrap_or_else(|| file.clone()),
                file,
                bytes: size as f64,
                last_used_in,
                used_until: last.map(|l| l.until.clone()),
            });
        }
        files.sort_by(|a, b| (&b.used_until, &a.name).cmp(&(&a.used_until, &b.name)));
        Ok(UnusedFiles {
            count: files.len() as u32,
            bytes: files.iter().map(|f| f.bytes).sum(),
            files,
        })
    }

    /// Of every file whose use the log saw end: the last time, by SHA-256.
    fn last_uses(&self) -> Result<HashMap<String, LastUse>, CoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT record_kind, record_key, op, state ->> 'sha256', state ->> 'entity_id', state ->> 'name', changed_at
             FROM revision WHERE record_kind IN ('attachment', 'picture') ORDER BY seq",
        )?;
        let mut rows = stmt.query([])?;
        let (mut last, mut shown) = (HashMap::new(), HashMap::<String, Option<String>>::new());
        while let Some(r) = rows.next()? {
            let (table, key, op): (String, String, String) = (r.get(0)?, r.get(1)?, r.get(2)?);
            // None: the drawn map.
            let (sha, until): (Option<String>, String) = (r.get(3)?, r.get(6)?);
            let (ended, owner, name) = match (&*table, &*op) {
                ("attachment", "delete") => {
                    let owner = format!("entry:{}", r.get::<_, String>(4)?);
                    (sha, owner, r.get(5)?)
                }
                ("attachment", _) => continue,
                (_, "delete") => {
                    shown.remove(&key);
                    (sha, key, None)
                }
                _ => {
                    let before = shown.insert(key.clone(), sha.clone());
                    (
                        before.flatten().filter(|b| Some(b) != sha.as_ref()),
                        key,
                        None,
                    )
                }
            };
            if let Some(sha) = ended {
                last.insert(sha, LastUse { owner, name, until });
            }
        }
        Ok(last)
    }

    /// What the owner of a file is called, or was when it was deleted.
    fn place(&self, owner: &str) -> Result<Option<String>, CoreError> {
        let (sql, id) = match page_of(owner).split_once(':') {
            Some(("entry", id)) => (
                "SELECT coalesce(
                   (SELECT name FROM entity_version WHERE entity_id = ?1 ORDER BY timeline_id <> 'canon', vid LIMIT 1),
                   (SELECT state ->> 'name' FROM revision WHERE record_kind = 'entity_version' AND op = 'delete'
                      AND state ->> 'entity_id' = ?1 ORDER BY state ->> 'timeline_id' <> 'canon', seq LIMIT 1))",
                id,
            ),
            Some((_, id)) => (
                "SELECT coalesce((SELECT name FROM entity_type WHERE id = ?1),
                   (SELECT state ->> 'name' FROM revision WHERE record_kind = 'entity_type' AND record_key = ?1
                    ORDER BY seq DESC LIMIT 1))",
                id,
            ),
            None => return Ok(Some(self.info().name)),
        };
        Ok(self.conn.query_row(sql, [id], |r| r.get(0))?)
    }

    /// Deletes the records of unused files that aren't there: of those just deleted, and of those a crash left
    /// after deleting the file.
    fn forget_lost_files(&self) -> Result<(), CoreError> {
        let mut stmt = (self.conn).prepare(&format!(
            "SELECT sha256, ext FROM asset WHERE sha256 NOT IN ({USED})"
        ))?;
        let unused: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (sha, ext) in unused {
            let start: String = sha.chars().take(2).collect();
            let path = format!("assets/{start}/{sha}.{ext}");
            // Only if it surely isn't there, not if the drive can't say.
            if is_asset(&path) && matches!(self.folder().join(path).try_exists(), Ok(false)) {
                self.conn
                    .execute("DELETE FROM asset WHERE sha256 = ?1", [sha])?;
            }
        }
        Ok(())
    }

    /// Deletes files chosen from `unused_files`, for good. If one of them isn't unused at this moment, nothing
    /// is deleted.
    pub fn delete_unused_files(&self, files: &[String]) -> Result<(), CoreError> {
        let _quiet = not_during_backup()?;
        let tx = self.writing()?;
        let unused = self.unused_files()?.files;
        let known: HashSet<&String> = unused.iter().map(|f| &f.file).collect();
        if let Some(file) = files.iter().find(|f| !known.contains(f)) {
            let sha = file.split('.').next().unwrap_or_default();
            return Err(refused(match self.used_files()?.contains(sha) {
                true => "One of these files is in use. Nothing was deleted",
                false => {
                    "One of these isn't, or is no longer, an unused file of this universe. Nothing was deleted"
                }
            }));
        }
        let chosen: HashSet<&String> = files.iter().collect();
        let mut left = vec![];
        for f in unused.iter().filter(|f| chosen.contains(&f.file)) {
            let path = self.folder().join("assets").join(&f.file[..2]);
            match std::fs::remove_file(path.join(&f.file)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => left.push(&*f.name),
                _ => {}
            }
        }
        self.forget_lost_files()?;
        tx.commit()?;
        match left.is_empty() {
            true => Ok(()),
            false => Err(refused(format!(
                "Not deleted, perhaps because another program has it open: {}",
                left.join(", ")
            ))),
        }
    }
}
