//! Pictures the author chooses for a universe, a type, an entry or the start page (#24). Files are stored
//! by their SHA-256, so the same picture is kept once however often it is used.

use std::collections::HashMap;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use image::{
    DynamicImage, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, Limits,
    metadata::Orientation,
};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;

use crate::{CoreError, Session, Universe};

const MAX_FILE: usize = 40 * 1024 * 1024;
/// The most pixels one side may have, and the most memory decoding may take.
const MAX_SIDE: u32 = 16_000;
const MAX_DECODED: u64 = 512 * 1024 * 1024;
/// Larger pictures are stored shrunk to this: enough for a full-width page, and kind to the author's disk.
const KEPT_SIDE: u32 = 2560;

/// A checked picture, ready to store. Making one can take a second, so it needs no universe (and no lock).
pub struct Picture {
    bytes: Vec<u8>,
    ext: &'static str,
    filename: String,
    width: u32,
    height: u32,
}

/// Files in `assets/` that nothing shows any more. They are never deleted automatically.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UnusedFiles {
    pub count: u32,
    pub bytes: f64,
}

fn refused(why: impl Into<String>) -> CoreError {
    CoreError::Refused(why.into())
}

impl Picture {
    /// Decodes the whole picture within the limits, so a hostile file is never stored. (A JPEG that was cut
    /// short still opens, with its end missing, and is accepted.)
    pub fn read(filename: &str, bytes: &[u8]) -> Result<Self, CoreError> {
        if bytes.len() > MAX_FILE {
            return Err(refused("the picture is larger than 40 MB"));
        }
        let unreadable =
            |_| refused("this isn't a picture the app can read; use a PNG, JPEG, WebP or GIF file");
        let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
        let ext = match reader.format() {
            Some(ImageFormat::Png) => "png",
            Some(ImageFormat::Jpeg) => "jpg",
            Some(ImageFormat::WebP) => "webp",
            Some(ImageFormat::Gif) => "gif",
            _ => return Err(unreadable(())),
        };
        let mut limits = Limits::default();
        limits.max_image_width = Some(MAX_SIDE);
        limits.max_image_height = Some(MAX_SIDE);
        limits.max_alloc = Some(MAX_DECODED);
        reader.limits(limits);
        let explain = |e: image::ImageError| match e {
            image::ImageError::Limits(_) => refused("the picture has too many pixels to open"),
            _ => unreadable(()),
        };
        let mut decoder = reader.into_decoder().map_err(explain)?;
        let turned = decoder.orientation().unwrap_or(Orientation::NoTransforms);
        // Written again with the picture, or a phone's photo loses its colours. Only an RGB profile: grey and
        // CMYK pictures come out of the decoder as RGB.
        let profile = decoder.icc_profile().ok().flatten();
        let profile = profile.filter(|p| p.get(16..20) == Some(b"RGB "));
        if decoder.total_bytes() > MAX_DECODED {
            return Err(refused("the picture has too many pixels to open"));
        }
        let mut image = DynamicImage::from_decoder(decoder).map_err(explain)?;
        let (mut kept, mut ext) = (bytes.to_vec(), ext);
        if image.width().max(image.height()) > KEPT_SIDE {
            image = image.resize(KEPT_SIDE, KEPT_SIDE, image::imageops::FilterType::Triangle);
            // The photo's own "this way up" note is lost when it is written again, so turn it here.
            image.apply_orientation(turned);
            let mut out = Cursor::new(Vec::new());
            let pixels = image.to_rgba8();
            let written = if pixels.pixels().any(|p| p[3] < 255) {
                ext = "png";
                let mut encoder = image::codecs::png::PngEncoder::new(&mut out);
                if let Some(p) = profile {
                    let _ = encoder.set_icc_profile(p);
                }
                pixels.write_with_encoder(encoder)
            } else {
                ext = "jpg";
                let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88);
                if let Some(p) = profile {
                    let _ = encoder.set_icc_profile(p);
                }
                image.to_rgb8().write_with_encoder(encoder)
            };
            written.map_err(|e| CoreError::Io(e.to_string()))?;
            kept = out.into_inner();
        }
        Ok(Self {
            bytes: kept,
            ext,
            filename: filename.to_owned(),
            width: image.width(),
            height: image.height(),
        })
    }

    fn sha256(&self) -> String {
        let hash = Sha256::digest(&self.bytes);
        hash.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Written under a temporary name, flushed and renamed: a file with the final name is complete.
    fn write(&self, path: &Path) -> Result<(), CoreError> {
        if std::fs::metadata(path).is_ok_and(|m| m.len() == self.bytes.len() as u64) {
            return Ok(());
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(&self.bytes)?;
        file.sync_all()?;
        drop(file);
        Ok(std::fs::rename(&tmp, path)?)
    }
}

fn asset_path(universe: &Path, sha: &str, ext: &str) -> PathBuf {
    universe
        .join("assets")
        .join(&sha[..2])
        .join(format!("{sha}.{ext}"))
}

fn picture_of(conn: &Connection, owner: &str) -> Result<Option<(String, String)>, CoreError> {
    let found: Option<(String, String)> = conn
        .query_row(
            "SELECT a.sha256, a.ext FROM picture p JOIN asset a USING (sha256) WHERE p.owner = ?1",
            [owner],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    // These become a file path, and the universe may come from someone else: nothing but our own names.
    let ours = |(sha, ext): &(String, String)| {
        sha.len() == 64
            && sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            && matches!(ext.as_str(), "png" | "jpg" | "webp" | "gif")
    };
    if found.as_ref().is_some_and(|f| !ours(f)) {
        return Err(CoreError::Db("a picture's record is damaged".into()));
    }
    Ok(found)
}

impl Universe {
    fn folder(&self) -> PathBuf {
        PathBuf::from(self.info().path)
    }

    /// Every chosen picture: owner → SHA-256.
    pub fn pictures(&self) -> Result<HashMap<String, String>, CoreError> {
        let mut stmt = self.conn.prepare("SELECT owner, sha256 FROM picture")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// `owner` is `universe`, `type:<id>` or `entry:<id>`.
    pub fn set_picture(&self, owner: &str, picture: &Picture) -> Result<(), CoreError> {
        let exists = match owner.split_once(':') {
            None => owner == "universe",
            Some(("type", id)) => self.has("SELECT 1 FROM entity_type WHERE id = ?1", id)?,
            Some(("entry", id)) => self.has("SELECT 1 FROM entity WHERE id = ?1", id)?,
            Some(_) => false,
        };
        if !exists {
            return Err(CoreError::NotFound(owner.to_owned()));
        }
        let sha = picture.sha256();
        picture.write(&asset_path(&self.folder(), &sha, picture.ext))?;
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO asset(sha256, ext, filename, bytes, width, height)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT(sha256) DO NOTHING",
            (
                &sha,
                picture.ext,
                &picture.filename,
                picture.bytes.len() as i64,
                picture.width,
                picture.height,
            ),
        )?;
        tx.execute(
            "INSERT INTO picture(owner, sha256) VALUES (?1, ?2)
             ON CONFLICT(owner) DO UPDATE SET sha256 = excluded.sha256",
            (owner, &sha),
        )?;
        Ok(tx.commit()?)
    }

    fn has(&self, sql: &str, id: &str) -> Result<bool, CoreError> {
        Ok(self
            .conn
            .query_row(sql, [id], |_| Ok(()))
            .optional()?
            .is_some())
    }

    /// Goes back to the drawn map. The file stays in `assets/`.
    pub fn clear_picture(&self, owner: &str) -> Result<(), CoreError> {
        self.conn
            .execute("DELETE FROM picture WHERE owner = ?1", [owner])?;
        Ok(())
    }

    pub fn picture_file(&self, owner: &str) -> Result<PathBuf, CoreError> {
        let (sha, ext) =
            picture_of(&self.conn, owner)?.ok_or_else(|| CoreError::NotFound(owner.to_owned()))?;
        Ok(asset_path(&self.folder(), &sha, &ext))
    }

    /// The picture of a universe that isn't open: only reads, and a folder it can't read has none.
    fn peek_picture(dir: &Path) -> Option<(String, String)> {
        let db = dir.join("universe.sqlite");
        let conn = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
        picture_of(&conn, "universe").ok()?
    }

    pub fn unused_files(&self) -> Result<UnusedFiles, CoreError> {
        let used: Vec<String> = self.pictures()?.into_values().collect();
        let mut unused = UnusedFiles {
            count: 0,
            bytes: 0.0,
        };
        let mut folders = vec![self.folder().join("assets")];
        while let Some(dir) = folders.pop() {
            for file in std::fs::read_dir(dir)? {
                let file = file?;
                if file.file_type()?.is_dir() {
                    folders.push(file.path());
                    continue;
                }
                let path = file.path();
                let kept = path
                    .file_stem()
                    .is_some_and(|s| used.iter().any(|u| s == u.as_str()));
                // A .tmp is what a crash left of a picture being stored.
                if !kept || path.extension().is_some_and(|e| e == "tmp") {
                    unused.count += 1;
                    unused.bytes += file.metadata()?.len() as f64;
                }
            }
        }
        Ok(unused)
    }
}

/// The start page's picture belongs to the app, not to a universe: `start-<sha256>.<ext>` next to the
/// recent list.
const START: &str = "start-";

/// The start page also shows universes that aren't open, as `dir:<folder>`.
impl Session {
    pub fn pictures(&self) -> Result<HashMap<String, String>, CoreError> {
        let mut all = HashMap::new();
        if let Some(file) = self.start_file()
            && let Some(name) = file.file_stem().and_then(|s| s.to_str())
        {
            all.insert("start".to_owned(), name[START.len()..].to_owned());
        }
        if self.current().is_some() {
            all.extend(self.with_current(Universe::pictures)?);
        } else {
            for row in self.list(true) {
                if let Some((sha, _)) = Universe::peek_picture(Path::new(&row.path)) {
                    all.insert(format!("dir:{}", row.path), sha);
                }
            }
        }
        Ok(all)
    }

    pub fn set_picture(&mut self, owner: &str, picture: &Picture) -> Result<(), CoreError> {
        if owner == "start" {
            let old = self.start_files();
            let name = format!("{START}{}.{}", picture.sha256(), picture.ext);
            let new = self.config_dir().join(name);
            picture.write(&new)?;
            for file in old.into_iter().filter(|f| *f != new) {
                std::fs::remove_file(file)?;
            }
            Ok(())
        } else if let Some(dir) = owner.strip_prefix("dir:") {
            self.with_universe(Path::new(dir), |u| u.set_picture("universe", picture))
        } else {
            self.with_current(|u| u.set_picture(owner, picture))
        }
    }

    pub fn clear_picture(&mut self, owner: &str) -> Result<(), CoreError> {
        if owner == "start" {
            for file in self.start_files() {
                std::fs::remove_file(file)?;
            }
            Ok(())
        } else if let Some(dir) = owner.strip_prefix("dir:") {
            self.with_universe(Path::new(dir), |u| u.clear_picture("universe"))
        } else {
            self.with_current(|u| u.clear_picture(owner))
        }
    }

    pub fn picture_file(&self, owner: &str) -> Result<PathBuf, CoreError> {
        let missing = || CoreError::NotFound(owner.to_owned());
        if owner == "start" {
            self.start_file().ok_or_else(missing)
        } else if let Some(dir) = owner.strip_prefix("dir:").map(Path::new) {
            let (sha, ext) = Universe::peek_picture(dir).ok_or_else(missing)?;
            Ok(asset_path(dir, &sha, &ext))
        } else {
            self.with_current(|u| u.picture_file(owner))
        }
    }

    /// The newest one: a crash while replacing it can leave the old file too.
    fn start_file(&self) -> Option<PathBuf> {
        let done = |f: &PathBuf| f.extension().is_none_or(|e| e != "tmp");
        let changed = |f: &PathBuf| f.metadata().and_then(|m| m.modified()).ok();
        self.start_files()
            .into_iter()
            .filter(done)
            .max_by_key(changed)
    }

    /// Every start page file, unfinished ones too, so that replacing the picture clears them all.
    fn start_files(&self) -> Vec<PathBuf> {
        let Ok(files) = std::fs::read_dir(self.config_dir()) else {
            return vec![];
        };
        files
            .filter_map(|f| f.ok().map(|f| f.path()))
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(START))
            })
            .collect()
    }
}
