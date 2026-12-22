//! Issue #12: backups that are checked, and restores that never touch what exists.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use rusqlite::types::Value;
use rusqlite::{Connection, OpenFlags};
use sws_core::{
    CoreError, NoopSink, Picture, Session, Universe, Upload, auto_backup, backup, backups, restore,
};

fn png(shade: u8) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(8, 6, image::Rgb([shade, 90, 40]))
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

fn picture(shade: u8) -> Picture {
    Picture::read("saltmarch.png", &png(shade)).unwrap()
}

/// A universe with a type, an entry, its picture and two attached files, in `<tmp>/Vael`.
fn universe() -> (tempfile::TempDir, Universe, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let u = Universe::create_in(tmp.path(), "Vael").unwrap();
    let place = u.create_type("Places", None).unwrap().id;
    let salt = u.create_entry(&place, "canon", "Saltmarch").unwrap().id;
    u.set_picture(&format!("entry:{salt}"), &picture(1))
        .unwrap();
    let plan = Upload::read("plan.png", &png(2)).unwrap();
    u.attach(&salt, &plan).unwrap();
    let ledger = Upload::read("ledger.pdf", b"%PDF-1.7 the ledger").unwrap();
    u.attach(&salt, &ledger).unwrap();
    let dir = PathBuf::from(u.info().path);
    (tmp, u, dir)
}

/// Every row of every table, and every asset: what a lossless export would hold.
fn contents(dir: &Path) -> BTreeMap<String, Vec<String>> {
    let db = dir.join("universe.sqlite");
    let conn = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_schema WHERE type = 'table'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut all = BTreeMap::new();
    for table in tables {
        let mut q = conn.prepare(&format!("SELECT * FROM \"{table}\"")).unwrap();
        let width = q.column_count();
        let mut rows: Vec<String> = q
            .query_map([], |r| {
                let row: Vec<Value> = (0..width).map(|i| r.get(i).unwrap()).collect();
                Ok(format!("{row:?}"))
            })
            .unwrap()
            .map(Result::unwrap)
            .collect();
        rows.sort();
        all.insert(table, rows);
    }
    for sub in std::fs::read_dir(dir.join("assets")).unwrap() {
        for file in std::fs::read_dir(sub.unwrap().path()).unwrap() {
            let file = file.unwrap();
            let bytes = std::fs::read(file.path()).unwrap();
            all.insert(
                format!("{:?}", file.file_name()),
                vec![format!("{bytes:?}")],
            );
        }
    }
    all
}

/// The archive again, with each file passed through `change` (`None` leaves it out).
fn rewrite(from: &Path, change: impl Fn(&str, Vec<u8>) -> Option<(String, Vec<u8>)>) -> PathBuf {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(from).unwrap()).unwrap();
    let to = from.with_file_name("tampered.swsarchive");
    let mut out = zip::ZipWriter::new(std::fs::File::create(&to).unwrap());
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).unwrap();
        let (name, mut bytes) = (entry.name().unwrap().to_string(), vec![]);
        entry.read_to_end(&mut bytes).unwrap();
        if let Some((name, bytes)) = change(&name, bytes) {
            out.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            out.write_all(&bytes).unwrap();
        }
    }
    out.finish().unwrap();
    to
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn an_open_universe_comes_back_the_same_in_a_new_folder() {
    let (tmp, u, dir) = universe();
    let made = backup(&dir, None).unwrap();
    assert!(!made.automatic && made.created_at.is_some());
    let before = contents(&dir);
    let back = restore(Path::new(&made.path), None).unwrap();
    assert_eq!(Path::new(&back.path), tmp.path().join("Vael (restored)"));
    assert_eq!(contents(Path::new(&back.path)), before);
    assert_eq!(back.id, u.info().id);
    assert_eq!(contents(&dir), before, "the original is untouched");

    let again = restore(Path::new(&made.path), None).unwrap();
    assert!(again.path.ends_with("Vael (restored 2)"));
    let elsewhere = tmp.path().join("new").join("folder");
    let third = restore(Path::new(&made.path), Some(&elsewhere)).unwrap();
    assert_eq!(Path::new(&third.path), elsewhere.join("Vael"));
    assert_eq!(names(&elsewhere), ["Vael"], "no temporary folder stays");
    assert_eq!(names(&dir.join("backups")).len(), 1, "nor file");
}

#[test]
fn a_backup_can_go_to_another_folder_and_needs_a_place_to_come_back_to() {
    let (tmp, _u, dir) = universe();
    let usb = tmp.path().join("usb");
    let made = backup(&dir, Some(&usb)).unwrap();
    assert!(Path::new(&made.path).starts_with(&usb));
    assert!(backups(&dir).is_empty());
    let archive = Path::new(&made.path);
    assert!(matches!(restore(archive, None), Err(CoreError::Refused(_))));
    assert!(matches!(
        restore(archive, Some(&dir)),
        Err(CoreError::InsideUniverse(_))
    ));
}

#[test]
fn a_damaged_or_tampered_backup_is_refused_and_leaves_nothing() {
    let (tmp, _u, dir) = universe();
    let good = PathBuf::from(backup(&dir, None).unwrap().path);
    let out = tmp.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let refused = |archive: &Path, why: &str| {
        let error = restore(archive, Some(&out)).unwrap_err();
        assert!(matches!(error, CoreError::Refused(_)), "{error:?}");
        assert!(error.to_string().contains(why), "{error}");
        assert!(names(&out).is_empty(), "{:?}", names(&out));
    };

    let whole = std::fs::read(&good).unwrap();
    let cut = dir.join("cut.swsarchive");
    std::fs::write(&cut, &whole[..whole.len() / 2]).unwrap();
    refused(&cut, "isn't a complete");

    // A changed picture, and a changed database, each in an otherwise perfect ZIP.
    for part in ["assets/", "universe.sqlite"] {
        let archive = rewrite(&good, |name, mut bytes| {
            if name.starts_with(part) {
                *bytes.last_mut().unwrap() ^= 1;
            }
            Some((name.into(), bytes))
        });
        refused(&archive, "doesn't match its checksum");
    }
    let longer = rewrite(&good, |name, mut bytes| {
        if name.starts_with("assets/") {
            bytes.extend([0; 5000]);
        }
        Some((name.into(), bytes))
    });
    refused(&longer, "doesn't match its checksum");
    let missing = rewrite(&good, |name, bytes| {
        (!name.starts_with("assets/")).then(|| (name.into(), bytes))
    });
    refused(&missing, "doesn't hold the files it lists");
    let no_list = rewrite(&good, |name, bytes| {
        (name != "manifest.json").then(|| (name.into(), bytes))
    });
    refused(&no_list, "list of contents is missing");

    // Listed and correct, but one file would land outside the new folder.
    let first = std::cell::OnceCell::new();
    for bad in [
        "../evil.png",
        "assets/../../evil.png",
        "C:/evil.png",
        "assets\\\\evil.png",
    ] {
        let archive = rewrite(&good, |name, bytes| {
            if name.starts_with("assets/") {
                first.get_or_init(|| name.to_string());
            }
            if name == "manifest.json" {
                let text = String::from_utf8(bytes).unwrap();
                let at = text.find(first.get().unwrap()).unwrap();
                let end = at + text[at..].find('"').unwrap();
                let text = format!("{}{bad}{}", &text[..at], &text[end..]);
                return Some((name.into(), text.into_bytes()));
            }
            let bad = bad.replace("\\\\", "\\");
            Some((
                if first.get().is_some_and(|f| f == name) {
                    bad
                } else {
                    name.into()
                },
                bytes,
            ))
        });
        refused(&archive, "unexpected file");
    }
    assert!(!tmp.path().join("evil.png").exists());
}

#[test]
fn a_backup_from_a_newer_app_says_so() {
    let (tmp, _u, dir) = universe();
    let good = PathBuf::from(backup(&dir, None).unwrap().path);
    let newer = |key: &str| {
        rewrite(&good, |name, bytes| {
            if name != "manifest.json" {
                return Some((name.into(), bytes));
            }
            let mut m: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            m[key] = 99.into();
            Some((name.into(), m.to_string().into_bytes()))
        })
    };
    let error = restore(&newer("format_version"), Some(tmp.path())).unwrap_err();
    assert!(error.to_string().contains("newer version"), "{error}");
    assert!(matches!(
        restore(&newer("schema_version"), Some(tmp.path())),
        Err(CoreError::UnsupportedSchema { found: 99, .. })
    ));
}

#[test]
fn an_older_universe_is_backed_up_as_it_is_and_upgraded_when_restored() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("Old");
    std::fs::create_dir(&dir).unwrap();
    let conn = Connection::open(dir.join("universe.sqlite")).unwrap();
    conn.execute_batch(include_str!("../migrations/0001_init.sql"))
        .unwrap();
    conn.execute_batch(
        "INSERT INTO universe_meta VALUES ('id', 'old-1'), ('name', 'Old'), ('schema_version', '1'),
           ('created_at', '2026-12-01T00:00:00Z')",
    )
    .unwrap();
    drop(conn);
    let made = backup(&dir, None).unwrap();
    assert_eq!(Universe::peek(&dir).unwrap().schema_version, 1);
    let back = restore(Path::new(&made.path), None).unwrap();
    assert_eq!(back.schema_version, sws_core::SCHEMA_VERSION);
    assert_eq!(back.id, "old-1");
    Universe::open_current(Path::new(&back.path)).unwrap();
}

#[test]
fn an_archived_universe_comes_back_visible() {
    let (_tmp, mut u, dir) = universe();
    u.set_archived(true).unwrap();
    let made = backup(&dir, None).unwrap();
    assert!(!restore(Path::new(&made.path), None).unwrap().archived);
}

#[test]
fn automatic_backups_wait_for_a_change_and_only_replace_each_other() {
    let (_tmp, u, dir) = universe();
    let place = u.categories("canon").unwrap()[0].type_id.clone();
    assert!(auto_backup(&dir, 0, false).unwrap().is_none(), "0 is off");
    let first = auto_backup(&dir, 2, false).unwrap().unwrap();
    assert!(first.automatic);
    assert!(auto_backup(&dir, 2, false).unwrap().is_none(), "no change");

    let by_hand = backup(&dir, None).unwrap();
    let kept = dir.join("backups").join("before the war.swsarchive");
    std::fs::copy(&first.path, &kept).unwrap();
    let mut made = vec![];
    for i in 0..3 {
        u.create_entry(&place, "canon", &format!("Place {i}"))
            .unwrap();
        assert!(auto_backup(&dir, 2, true).unwrap().is_none(), "one a day");
        made.push(auto_backup(&dir, 2, false).unwrap().unwrap());
    }
    let all = backups(&dir);
    assert_eq!(all.iter().filter(|b| b.automatic).count(), 2);
    assert!(all.contains(&made[1]) && all.contains(&made[2]));
    assert!(all.contains(&by_hand) && kept.exists());
}

#[test]
fn the_daily_backup_comes_after_a_day() {
    let (_tmp, u, dir) = universe();
    let first = auto_backup(&dir, 3, true).unwrap().unwrap();
    let place = u.categories("canon").unwrap()[0].type_id.clone();
    u.create_entry(&place, "canon", "Ashfen").unwrap();
    let yesterday = std::time::SystemTime::now() - std::time::Duration::from_secs(25 * 3600);
    std::fs::File::options()
        .write(true)
        .open(&first.path)
        .unwrap()
        .set_modified(yesterday)
        .unwrap();
    assert!(auto_backup(&dir, 3, true).unwrap().is_some());
}

#[test]
fn the_number_kept_is_remembered() {
    let tmp = tempfile::tempdir().unwrap();
    let recent = tmp.path().join("config").join("recent.json");
    let s = Session::new(recent.clone());
    assert_eq!(s.backups_kept(), 3);
    s.set_backups_kept(7).unwrap();
    assert_eq!(Session::new(recent).backups_kept(), 7);
}

#[test]
fn a_restored_universe_opens_and_can_be_added_to_the_list() {
    let (tmp, _u, dir) = universe();
    let made = backup(&dir, None).unwrap();
    let back = restore(Path::new(&made.path), None).unwrap();
    let mut s = Session::new(tmp.path().join("config").join("recent.json"));
    s.remember(&back.path);
    assert_eq!(s.list(false)[0].info.as_ref().unwrap(), &back);
    s.open(Path::new(&back.path), &NoopSink).unwrap();
}

#[test]
fn a_backup_from_a_wrong_clock_never_pushes_out_real_ones() {
    let (_tmp, u, dir) = universe();
    let place = u.categories("canon").unwrap()[0].type_id.clone();
    let first = auto_backup(&dir, 2, false).unwrap().unwrap();
    let future = dir.join("backups/auto-20990101T000000Z.swsarchive");
    std::fs::rename(&first.path, &future).unwrap();
    let mut made = vec![];
    for name in ["Ashfen", "Brine"] {
        u.create_entry(&place, "canon", name).unwrap();
        made.push(auto_backup(&dir, 2, false).unwrap().unwrap());
        assert!(auto_backup(&dir, 2, false).unwrap().is_none(), "no change");
    }
    assert!(!future.exists());
    assert!(made.iter().all(|b| Path::new(&b.path).exists()));
}

#[test]
fn a_renamed_backup_is_the_authors_even_if_it_still_starts_with_auto() {
    let (_tmp, _u, dir) = universe();
    let made = auto_backup(&dir, 2, false).unwrap().unwrap();
    for name in [
        "auto-1",
        "auto-2026-12-22",
        "auto-20261222T000000Z-",
        "auto-kept",
    ] {
        std::fs::copy(&made.path, dir.join(format!("backups/{name}.swsarchive"))).unwrap();
    }
    let automatic = backups(&dir).into_iter().filter(|b| b.automatic);
    assert_eq!(automatic.count(), 1);
}

#[test]
fn pictures_that_cannot_be_read_stop_the_backup() {
    let (_tmp, _u, dir) = universe();
    std::fs::remove_dir_all(dir.join("assets")).unwrap();
    std::fs::write(dir.join("assets"), b"not a folder").unwrap();
    assert!(matches!(backup(&dir, None), Err(CoreError::Io(_))));
    assert!(names(&dir.join("backups")).is_empty());
}

#[test]
fn opening_the_restored_copy_over_the_original_never_reports_it_closed() {
    struct Log(std::sync::Mutex<Vec<bool>>);
    impl sws_core::EventSink for Log {
        fn emit(&self, e: sws_core::CoreEvent) {
            let opened = matches!(e, sws_core::CoreEvent::UniverseOpened(_));
            self.0.lock().unwrap().push(opened);
        }
    }
    let (tmp, _u, dir) = universe();
    let back = restore(Path::new(&backup(&dir, None).unwrap().path), None).unwrap();
    let mut s = Session::new(tmp.path().join("config").join("recent.json"));
    let log = Log(Default::default());
    s.open(&dir, &log).unwrap();
    s.open(Path::new(&back.path), &log).unwrap();
    assert_eq!(*log.0.lock().unwrap(), [true, true]);
}
