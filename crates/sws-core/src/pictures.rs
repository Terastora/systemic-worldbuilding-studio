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

pub(crate) const MAX_FILE: usize = 40 * 1024 * 1024;
/// The most pixels one side may have, and the most memory decoding may take.
const MAX_SIDE: u32 = 16_000;
const MAX_DECODED: u64 = 512 * 1024 * 1024;
/// Larger pictures are stored shrunk to this: enough for a page as wide as a 4K screen, and kind to the author's disk.
pub(crate) const KEPT_SIDE: u32 = 3840;

/// Across, down and size of a picture in a frame. The point this share (0 to 1) across and down the picture stands
/// at the same share of the frame: 0 is flush left or top, 1 right or bottom, whether the picture is larger or
/// smaller than the frame. The size is in times the one that just fills the frame.
pub type Framed = [f64; 3];
/// The smallest leaves a tall picture whole at the top of a wide page.
const SIZES: std::ops::RangeInclusive<f64> = 0.05..=4.0;

/// How the author placed a picture, by place; a missing one looks as the app draws it unasked.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export, optional_fields)]
pub struct Framing {
    /// Cards, rounds and boxes that have no position of their own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all: Option<Framed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<Framed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round: Option<Framed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#box: Option<Framed>,
    /// The top of a page. Its shape is another, so it never follows `all`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<Framed>,
}

impl Framing {
    fn possible(&self) -> bool {
        let places = [self.all, self.card, self.round, self.r#box, self.header];
        places.into_iter().flatten().all(|[x, y, size]| {
            (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) && SIZES.contains(&size)
        })
    }

    pub(crate) fn text(&self) -> Result<String, CoreError> {
        if !self.possible() {
            return Err(refused("This position or size isn't possible"));
        }
        serde_json::to_string(self).map_err(|e| CoreError::Io(e.to_string()))
    }

    /// A damaged one counts as none: the page still opens.
    pub(crate) fn read(text: &str) -> Self {
        let read = serde_json::from_str(text).ok();
        read.filter(Self::possible).unwrap_or_default()
    }
}

/// A checked picture, ready to store. Making one can take a second, so it needs no universe (and no lock).
pub struct Picture {
    pub(crate) sha256: String,
    pub(crate) bytes: Vec<u8>,
    pub(crate) ext: &'static str,
    pub(crate) filename: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

/// Which of the four kinds of picture the content is, whatever its name says.
pub(crate) fn picture_ext(bytes: &[u8]) -> Option<&'static str> {
    Some(match image::guess_format(bytes).ok()? {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpg",
        ImageFormat::WebP => "webp",
        ImageFormat::Gif => "gif",
        _ => return None,
    })
}

fn refused(why: impl Into<String>) -> CoreError {
    CoreError::Refused(why.into())
}

/// The picture made to fit a square of the first side, or the second if that file is larger than `most`: only
/// files up to `MAX_FILE` are read again. Gives the file, its extension, width and height.
fn shrunk(
    image: &DynamicImage,
    [side, smaller]: [u32; 2],
    most: usize,
    turned: Orientation,
    profile: Option<Vec<u8>>,
) -> Result<(Vec<u8>, &'static str, u32, u32), CoreError> {
    let mut small = image.resize(side, side, image::imageops::FilterType::Lanczos3);
    // The photo's own "this way up" note is lost when it is written again, so turn it here.
    small.apply_orientation(turned);
    let mut out = Vec::new();
    let pixels = small.to_rgba8();
    let clear = pixels.pixels().any(|p| p[3] < 255);
    let written = if clear {
        let mut encoder = image::codecs::png::PngEncoder::new(&mut out);
        if let Some(p) = &profile {
            let _ = encoder.set_icc_profile(p.clone());
        }
        pixels.write_with_encoder(encoder)
    } else {
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92);
        if let Some(p) = &profile {
            let _ = encoder.set_icc_profile(p.clone());
        }
        small.to_rgb8().write_with_encoder(encoder)
    };
    written.map_err(|e| CoreError::Io(e.to_string()))?;
    if out.len() > most && smaller < side {
        return shrunk(image, [smaller, smaller], most, turned, profile);
    }
    let ext = if clear { "png" } else { "jpg" };
    Ok((out, ext, small.width(), small.height()))
}

impl Picture {
    /// Decodes the whole picture within the limits, so a hostile file is never stored. (A JPEG that was cut
    /// short still opens, with its end missing, and is accepted.)
    pub fn read(filename: &str, bytes: &[u8]) -> Result<Self, CoreError> {
        if bytes.len() > MAX_FILE {
            return Err(refused("The picture is larger than 40 MB"));
        }
        let unreadable =
            |_| refused("This isn't a picture the app can read; use a PNG, JPEG, WebP or GIF file");
        let ext = picture_ext(bytes).ok_or_else(|| unreadable(()))?;
        let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
        let mut limits = Limits::default();
        limits.max_image_width = Some(MAX_SIDE);
        limits.max_image_height = Some(MAX_SIDE);
        limits.max_alloc = Some(MAX_DECODED);
        reader.limits(limits);
        let explain = |e: image::ImageError| match e {
            image::ImageError::Limits(_) => refused("The picture has too many pixels to open"),
            _ => unreadable(()),
        };
        let mut decoder = reader.into_decoder().map_err(explain)?;
        let turned = decoder.orientation().unwrap_or(Orientation::NoTransforms);
        // Written again with the picture, or a phone's photo loses its colours. Only an RGB profile: grey and
        // CMYK pictures come out of the decoder as RGB.
        let profile = decoder.icc_profile().ok().flatten();
        let profile = profile.filter(|p| p.get(16..20) == Some(b"RGB "));
        if decoder.total_bytes() > MAX_DECODED {
            return Err(refused("The picture has too many pixels to open"));
        }
        let image = DynamicImage::from_decoder(decoder).map_err(explain)?;
        // Kept as it is, a photo with this note is turned by whatever shows it.
        let on_its_side = ext == "jpg" && matches!(turned.to_exif(), 5..=8);
        let (mut kept, mut ext) = (bytes.to_vec(), ext);
        let (mut width, mut height) = (image.width(), image.height());
        if on_its_side {
            (width, height) = (height, width);
        }
        if width.max(height) > KEPT_SIDE {
            // Grain with transparency hardly packs. At 2560 even that fits.
            let sides = [KEPT_SIDE, 2560];
            (kept, ext, width, height) = shrunk(&image, sides, MAX_FILE, turned, profile)?;
        }
        Ok(Self::new(filename, kept, ext, width, height))
    }

    /// Hashes the content, which takes a moment for a large file.
    pub(crate) fn new(
        filename: &str,
        bytes: Vec<u8>,
        ext: &'static str,
        width: u32,
        height: u32,
    ) -> Self {
        let hash = Sha256::digest(&bytes);
        Self {
            sha256: hash.iter().map(|b| format!("{b:02x}")).collect(),
            bytes,
            ext,
            filename: filename.to_owned(),
            width,
            height,
        }
    }

    /// Written under a temporary name, flushed and renamed: a file with the final name is complete. One that
    /// is there but was changed or damaged is replaced.
    fn write(&self, path: &Path) -> Result<(), CoreError> {
        let size = self.bytes.len() as u64;
        if std::fs::metadata(path).is_ok_and(|m| m.len() == size)
            && std::fs::read(path).is_ok_and(|there| there == self.bytes)
        {
            return Ok(());
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        let written = (|| {
            let mut file = std::fs::File::create(&tmp)?;
            file.write_all(&self.bytes)?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(&tmp, path)
        })();
        if written.is_err() {
            let _ = std::fs::remove_file(&tmp); // a full disk gets its space back
        }
        Ok(written?)
    }
}

fn asset_path(universe: &Path, sha: &str, ext: &str) -> PathBuf {
    universe
        .join("assets")
        .join(&sha[..2])
        .join(format!("{sha}.{ext}"))
}

/// The owner of a background without the word before it: the page it belongs to.
pub(crate) fn page_of(owner: &str) -> &str {
    owner.strip_prefix("background:").unwrap_or(owner)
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

fn framings_of(conn: &Connection) -> Result<HashMap<String, Framing>, CoreError> {
    let mut stmt = conn.prepare("SELECT owner, framing FROM picture WHERE framing <> '{}'")?;
    let rows = stmt.query_map([], |r| {
        Ok((r.get(0)?, Framing::read(&r.get::<_, String>(1)?)))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

impl Universe {
    pub(crate) fn folder(&self) -> PathBuf {
        PathBuf::from(self.info().path)
    }

    /// Every chosen picture: owner → SHA-256, or `None` for a background that is the drawn map.
    pub fn pictures(&self) -> Result<HashMap<String, Option<String>>, CoreError> {
        let mut stmt = self.conn.prepare("SELECT owner, sha256 FROM picture")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// `owner` is `universe`, `type:<id>` or `entry:<id>`; with `background:` before it, the background of that page.
    pub fn set_picture(&self, owner: &str, picture: &Picture) -> Result<(), CoreError> {
        let tx = self.writing()?;
        self.require_owner(owner)?;
        let sha = self.store(picture)?;
        self.choose_picture(owner, Some(&sha))?;
        Ok(tx.commit()?)
    }

    pub(crate) fn require_owner(&self, owner: &str) -> Result<(), CoreError> {
        let exists = match page_of(owner).split_once(':') {
            None => page_of(owner) == "universe",
            Some(("type", id)) => self.has("SELECT 1 FROM entity_type WHERE id = ?1", id)?,
            Some(("entry", id)) => self.has("SELECT 1 FROM entity WHERE id = ?1", id)?,
            Some(_) => false,
        };
        match exists {
            true => Ok(()),
            false => Err(CoreError::NotFound(owner.to_owned())),
        }
    }

    /// Stores the file and its record, inside the caller's `writing`; returns its SHA-256. The record of a file
    /// that is there already keeps its name.
    pub(crate) fn store(&self, picture: &Picture) -> Result<String, CoreError> {
        let sha = picture.sha256.clone();
        picture.write(&asset_path(&self.folder(), &sha, picture.ext))?;
        self.conn.execute(
            "INSERT INTO asset(sha256, ext, filename, bytes, width, height)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(sha256) DO UPDATE SET ext = excluded.ext, bytes = excluded.bytes,
               width = excluded.width, height = excluded.height",
            (
                &sha,
                picture.ext,
                &picture.filename,
                picture.bytes.len() as i64,
                picture.width,
                picture.height,
            ),
        )?;
        Ok(sha)
    }

    /// Another picture starts without the position the last one had.
    pub(crate) fn choose_picture(&self, owner: &str, sha: Option<&str>) -> Result<(), CoreError> {
        self.conn.execute(
            "INSERT INTO picture(owner, sha256) VALUES (?1, ?2)
             ON CONFLICT(owner) DO UPDATE SET sha256 = excluded.sha256,
               framing = CASE WHEN sha256 IS excluded.sha256 THEN framing ELSE '{}' END",
            (owner, sha),
        )?;
        Ok(())
    }

    fn has(&self, sql: &str, id: &str) -> Result<bool, CoreError> {
        Ok(self
            .conn
            .query_row(sql, [id], |_| Ok(()))
            .optional()?
            .is_some())
    }

    /// Takes the choice back, also that of the drawn map. The file stays in `assets/`.
    pub fn clear_picture(&self, owner: &str) -> Result<(), CoreError> {
        self.conn
            .execute("DELETE FROM picture WHERE owner = ?1", [owner])?;
        Ok(())
    }

    /// Every picture the author placed: owner → how.
    pub fn framings(&self) -> Result<HashMap<String, Framing>, CoreError> {
        framings_of(&self.conn)
    }

    /// Places the owner's picture; `sha` is the one the author saw, so that another chosen meanwhile stays as it is.
    pub fn set_framing(&self, owner: &str, sha: &str, framing: &Framing) -> Result<(), CoreError> {
        let changed = self.conn.execute(
            "UPDATE picture SET framing = ?3 WHERE owner = ?1 AND sha256 = ?2",
            (owner, sha, framing.text()?),
        )?;
        match changed {
            0 => Err(refused("Another picture was chosen meanwhile")),
            _ => Ok(()),
        }
    }

    pub fn picture_file(&self, owner: &str) -> Result<PathBuf, CoreError> {
        let (sha, ext) =
            picture_of(&self.conn, owner)?.ok_or_else(|| CoreError::NotFound(owner.to_owned()))?;
        Ok(asset_path(&self.folder(), &sha, &ext))
    }

    fn read_only(dir: &Path) -> Option<Connection> {
        let db = dir.join("universe.sqlite");
        Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()
    }

    /// The picture of a universe that isn't open: only reads, and a folder it can't read has none.
    fn peek_picture(dir: &Path) -> Option<(String, String)> {
        picture_of(&Self::read_only(dir)?, "universe").ok()?
    }

    /// How that picture is placed. One that isn't upgraded yet has no such column.
    fn peek_framing(dir: &Path) -> Option<Framing> {
        framings_of(&Self::read_only(dir)?).ok()?.remove("universe")
    }
}

/// The start page's picture belongs to the app, not to a universe: `start-<sha256>.<ext>` next to the
/// recent list.
const START: &str = "start-";
/// How it is placed: its SHA-256 and the framing. For another picture it counts as none.
const START_PLACED: &str = "startpicture.txt";

/// The start page also shows universes that aren't open, as `dir:<folder>`.
impl Session {
    pub fn pictures(&self) -> Result<HashMap<String, Option<String>>, CoreError> {
        let mut all = HashMap::new();
        if let Some(sha) = self.start_sha() {
            all.insert("start".to_owned(), Some(sha));
        }
        if self.current().is_some() {
            all.extend(self.with_current(Universe::pictures)?);
        } else {
            for row in self.list(true) {
                if let Some((sha, _)) = Universe::peek_picture(Path::new(&row.path)) {
                    all.insert(format!("dir:{}", row.path), Some(sha));
                }
            }
        }
        Ok(all)
    }

    /// As `pictures`: how those the author placed stand.
    pub fn framings(&self) -> Result<HashMap<String, Framing>, CoreError> {
        let mut all = HashMap::new();
        if let Some(sha) = self.start_sha()
            && let Ok(text) = std::fs::read_to_string(self.config_dir().join(START_PLACED))
            && let Some((of, framing)) = text.split_once('\n')
            && of == sha
        {
            all.insert("start".to_owned(), Framing::read(framing));
        }
        if self.current().is_some() {
            all.extend(self.with_current(Universe::framings)?);
        } else {
            for row in self.list(true) {
                if let Some(framing) = Universe::peek_framing(Path::new(&row.path)) {
                    all.insert(format!("dir:{}", row.path), framing);
                }
            }
        }
        Ok(all)
    }

    pub fn set_framing(
        &mut self,
        owner: &str,
        sha: &str,
        framing: &Framing,
    ) -> Result<(), CoreError> {
        if owner == "start" {
            if self.start_sha().as_deref() != Some(sha) {
                return Err(refused("Another picture was chosen meanwhile"));
            }
            let text = format!("{sha}\n{}", framing.text()?);
            Ok(std::fs::write(self.config_dir().join(START_PLACED), text)?)
        } else if let Some(dir) = owner.strip_prefix("dir:") {
            self.with_universe(Path::new(dir), |u| u.set_framing("universe", sha, framing))
        } else {
            self.with_current(|u| u.set_framing(owner, sha, framing))
        }
    }

    fn start_sha(&self) -> Option<String> {
        let file = self.start_file()?;
        Some(file.file_stem()?.to_str()?[START.len()..].to_owned())
    }

    pub fn set_picture(&mut self, owner: &str, picture: &Picture) -> Result<(), CoreError> {
        if owner == "start" {
            let old = self.start_files();
            let name = format!("{START}{}.{}", picture.sha256, picture.ext);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shrunk_picture_too_large_to_be_read_again_is_shrunk_further() {
        let mut n = 1u32;
        let grain = image::RgbaImage::from_fn(100, 100, |_, _| {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            image::Rgba(n.to_be_bytes())
        });
        for (most, side) in [(30_000, 80), (20_000, 50)] {
            let none = Orientation::NoTransforms;
            let (kept, ext, width, height) =
                shrunk(&grain.clone().into(), [80, 50], most, none, None).unwrap();
            assert_eq!((ext, width, height), ("png", side, side));
            assert!(kept.len() <= most);
        }
    }
}
