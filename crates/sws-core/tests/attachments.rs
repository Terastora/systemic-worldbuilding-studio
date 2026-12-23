//! Issue #24, the rest: pictures and files attached to entries.

use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde_json::{Value, json};
use sws_core::{
    AttachmentEdit, CoreError, Framing, NoopSink, Picture, Session, Universe, Upload, export,
    import, read_picture, validate,
};

const PDF: &[u8] = b"%PDF-1.7 the ledger of Saltmarch";

fn png(shade: u8) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(8, 6, image::Rgb([shade, 90, 40]))
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

struct World {
    tmp: tempfile::TempDir,
    u: Universe,
    salt: String,
    ash: String,
}

fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let u = Universe::create_in(tmp.path(), "Vael").unwrap();
    let place = u.create_type("Places", None).unwrap().id;
    let salt = u.create_entry(&place, "canon", "Saltmarch").unwrap().id;
    let ash = u.create_entry(&place, "canon", "Ashfen").unwrap().id;
    World { tmp, u, salt, ash }
}

impl World {
    fn dir(&self) -> PathBuf {
        self.u.info().path.into()
    }
    fn db(&self) -> Connection {
        Connection::open(self.dir().join("universe.sqlite")).unwrap()
    }
    /// Attaches and returns the file's SHA-256.
    fn attach(&self, id: &str, name: &str, bytes: &[u8]) -> String {
        let before = shas(&self.u, id);
        let upload = Upload::read(name, bytes).unwrap();
        let now = self.u.attach(id, &upload).unwrap();
        let new = now.iter().find(|a| !before.contains(&a.sha256));
        new.unwrap_or_else(|| now.last().unwrap()).sha256.clone()
    }
    fn set(&self, id: &str, list: &[(&str, &str)]) {
        let known = shas(&self.u, id);
        self.u.set_attachments(id, &known, &edits(list)).unwrap();
    }
    /// Everything so far happened a minute earlier.
    fn pass(&self) {
        self.db()
            .execute("UPDATE revision SET changed_at = strftime('%Y-%m-%dT%H:%M:%fZ', changed_at, '-1 minutes')", [])
            .unwrap();
    }
    fn unused(&self) -> Vec<String> {
        let unused = self.u.unused_files().unwrap();
        assert_eq!(unused.count as usize, unused.files.len());
        let bytes: f64 = unused.files.iter().map(|f| f.bytes).sum();
        assert_eq!(unused.bytes, bytes);
        unused.files.into_iter().map(|f| f.name).collect()
    }
    fn path(&self, sha: &str, ext: &str) -> PathBuf {
        let file = format!("{sha}.{ext}");
        self.dir().join("assets").join(&sha[..2]).join(file)
    }
}

fn edits(list: &[(&str, &str)]) -> Vec<AttachmentEdit> {
    let edit = |(sha256, caption): &(&str, &str)| AttachmentEdit {
        sha256: sha256.to_string(),
        caption: caption.to_string(),
        in_box: false,
        framing: Framing::default(),
    };
    list.iter().map(edit).collect()
}

fn list(u: &Universe, id: &str) -> Vec<(String, String)> {
    let e = u.entry("canon", id).unwrap().unwrap();
    let pairs = e.attachments.into_iter().map(|a| (a.name, a.caption));
    pairs.collect()
}

fn names(u: &Universe, id: &str) -> Vec<String> {
    list(u, id).into_iter().map(|(name, _)| name).collect()
}

fn shas(u: &Universe, id: &str) -> Vec<String> {
    let e = u.entry("canon", id).unwrap().unwrap();
    e.attachments.into_iter().map(|a| a.sha256).collect()
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let mut found = vec![];
    for f in std::fs::read_dir(dir).unwrap() {
        let p = f.unwrap().path();
        match p.is_dir() {
            true => found.extend(files(&p)),
            false => found.push(p),
        }
    }
    found.sort();
    found
}

/// The words of a refusal, which the author reads as they are.
fn refusal<T>(result: Result<T, CoreError>) -> String {
    let Err(error) = result else {
        panic!("not refused");
    };
    assert!(matches!(error, CoreError::Refused(_)), "{error:?}");
    let text = error.to_string();
    assert!(text.starts_with(|c: char| !c.is_lowercase()), "{text}");
    text
}

#[test]
fn the_same_file_is_stored_once_and_each_use_keeps_its_name() {
    let w = world();
    let sha = w.attach(&w.salt, "plan.png", &png(1));
    assert_eq!(w.attach(&w.ash, "arms.png", &png(1)), sha);
    let page = Picture::read("page.png", &png(1)).unwrap();
    w.u.set_picture("universe", &page).unwrap();
    assert_eq!(files(&w.dir().join("assets")), [w.path(&sha, "png")]);
    assert_eq!(names(&w.u, &w.salt), ["plan.png"]);
    assert_eq!(names(&w.u, &w.ash), ["arms.png"]);
    // The same file twice on one entry is one attachment, as it was.
    w.set(&w.salt, &[(&sha, "The plan")]);
    w.attach(&w.salt, "again.png", &png(1));
    assert_eq!(
        list(&w.u, &w.salt),
        [("plan.png".into(), "The plan".into())]
    );
}

#[test]
fn an_entry_lists_what_is_attached_in_every_timeline() {
    let w = world();
    w.db()
        .execute_batch("INSERT INTO timeline VALUES ('alt', 'Alt', 'alternate', 'canon', 0)")
        .unwrap();
    w.attach(&w.salt, "plan.png", &png(1));
    w.attach(&w.salt, "Ledger.pdf", PDF);
    let entry = w.u.entry("canon", &w.salt).unwrap().unwrap();
    let shown: Vec<_> = (entry.attachments.iter())
        .map(|a| (a.kind.as_str(), a.picture, a.bytes, a.width, a.height))
        .collect();
    assert_eq!(
        shown,
        [
            ("PNG", true, png(1).len() as f64, 8, 6),
            ("PDF", false, PDF.len() as f64, 0, 0)
        ]
    );
    let there = w.u.entry("alt", &w.salt).unwrap().unwrap();
    assert_eq!(there.attachments, entry.attachments);
    assert!(!there.own_version);
    // Not a picture: nothing in assets/ can be started by a double-click.
    let stored = files(&w.dir().join("assets"));
    let pdf = stored.iter().find(|f| f.extension().unwrap() == "bin");
    assert_eq!(std::fs::read(pdf.unwrap()).unwrap(), PDF);
}

#[test]
fn files_that_are_too_large_damaged_or_programs_are_refused_and_nothing_is_stored() {
    let w = world();
    let most = 40 * 1024 * 1024;
    let mut large = vec![b'x'; most];
    assert!(Upload::read("a.txt", &large).is_ok());
    large.push(b'x');
    assert!(refusal(Upload::read("a.txt", &large)).contains("40 MB"));
    let mut picture = png(1);
    picture.resize(most + 1, 0);
    assert!(refusal(Upload::read("a.png", &picture)).contains("40 MB"));
    assert!(refusal(Picture::read("a.png", &picture)).contains("40 MB"));
    let half = &png(1)[..60];
    assert!(refusal(Upload::read("a.png", half)).contains("isn't a picture"));
    for name in [
        "setup.exe",
        "SETUP.EXE.",
        "setup.exe . .",
        "a.pdf.lnk",
        "a.txt:b.exe",
        r"C:\x\run.Ps1",
        ".bat",
        "a.docx.\u{202e}exe\u{200f}",
    ] {
        assert!(refusal(Upload::read(name, PDF)).contains("program"));
        assert!(refusal(Upload::read(name, &png(1))).contains("program"));
    }
    for end in "pyzw rbw appref-ms wsb msu diagpkg ade mde accde flatpakref snap theme \
        iso img vhd vhdx cab rdp iqy udl"
        .split_whitespace()
    {
        assert!(refusal(Upload::read(&format!("a.{end}"), PDF)).contains("program"));
    }
    for name in [
        "exe",
        "exe.pdf",
        "a.exe.pdf",
        "map.svg",
        "page.html",
        "a.docm",
        "",
    ] {
        assert!(Upload::read(name, PDF).is_ok(), "{name}");
    }
    let gone = w.u.attach("nope", &Upload::read("a.pdf", PDF).unwrap());
    assert!(matches!(gone, Err(CoreError::NotFound(_))));
    assert!(files(&w.dir().join("assets")).is_empty());
}

#[test]
fn a_file_without_a_name_gets_one() {
    let w = world();
    w.attach(&w.salt, " ", PDF);
    assert_eq!(names(&w.u, &w.salt), ["File"]);
}

#[test]
fn captions_order_and_removal_are_written_as_one_list_and_only_where_they_differ() {
    let w = world();
    let a = w.attach(&w.salt, "a.png", &png(1));
    let b = w.attach(&w.salt, "b.pdf", PDF);
    let c = w.attach(&w.salt, "c.png", &png(3));
    let logged = || -> i64 {
        let sql = "SELECT count(*) FROM revision WHERE record_kind = 'attachment'";
        w.db().query_row(sql, [], |r| r.get(0)).unwrap()
    };
    let before = logged();
    w.set(&w.salt, &[(&a, ""), (&b, ""), (&c, "")]);
    assert_eq!(logged(), before, "nothing differs");
    w.set(&w.salt, &[(&a, ""), (&b, "The ledger"), (&c, "")]);
    assert_eq!(logged(), before + 1);
    w.set(&w.salt, &[(&c, ""), (&b, "The ledger"), (&c, "twice")]);
    let now = [("c.png", ""), ("b.pdf", "The ledger")];
    assert_eq!(list(&w.u, &w.salt), now.map(|(n, c)| (n.into(), c.into())));
    // A file that is stored can be listed again; one that isn't changes nothing.
    w.set(&w.salt, &[(&a, "")]);
    assert_eq!(names(&w.u, &w.salt), ["a.png"]);
    std::fs::remove_file(w.path(&c, "png")).unwrap();
    for bad in ["0".repeat(64), "../../x".into(), c] {
        let list = edits(&[(&b, ""), (&bad, "")]);
        refusal(w.u.set_attachments(&w.salt, &[], &list));
        assert_eq!(names(&w.u, &w.salt), ["a.png"]);
    }
    let missing = w.u.set_attachments("nope", &[], &[]);
    assert!(matches!(missing, Err(CoreError::NotFound(_))));
}

/// A page can be older than the entry: another window, or a file that was still being added.
#[test]
fn an_old_list_never_takes_away_what_it_did_not_know() {
    let w = world();
    let a = w.attach(&w.salt, "a.png", &png(1));
    let b = w.attach(&w.salt, "b.pdf", PDF);
    let known = shas(&w.u, &w.salt);
    let c = w.attach(&w.salt, "c.png", &png(3));
    let d = w.attach(&w.salt, "d.png", &png(4));
    w.set(&w.salt, &[(&a, ""), (&b, ""), (&d, "New"), (&c, "")]);
    let old = edits(&[(&b, "The ledger")]);
    let now = w.u.set_attachments(&w.salt, &known, &old).unwrap();
    let now: Vec<_> = now.iter().map(|a| (&*a.name, &*a.caption)).collect();
    assert_eq!(
        now,
        [("b.pdf", "The ledger"), ("d.png", "New"), ("c.png", "")]
    );
    w.u.set_attachments(&w.salt, &[], &[]).unwrap();
    assert_eq!(names(&w.u, &w.salt).len(), 3);
}

/// Sizes are only shown; a damaged one must not keep the author from the entry.
#[test]
fn an_impossible_size_does_not_close_the_entry() {
    let w = world();
    w.attach(&w.salt, "a.png", &png(1));
    w.db()
        .execute("UPDATE asset SET width = -1, height = 99999999999", [])
        .unwrap();
    let entry = w.u.entry("canon", &w.salt).unwrap().unwrap();
    let a = &entry.attachments[0];
    assert_eq!((a.width, a.height), (0, u32::MAX));
}

#[test]
fn gaps_and_equal_or_extreme_positions_do_no_harm() {
    let w = world();
    for n in 1..4 {
        w.attach(&w.salt, &format!("{n}.png"), &png(n));
    }
    w.db()
        .execute_batch(
            "UPDATE attachment SET position = -5 WHERE name = '3.png';
             UPDATE attachment SET position = 9223372036854775807 WHERE name <> '3.png'",
        )
        .unwrap();
    let before = names(&w.u, &w.salt);
    assert_eq!(before[0], "3.png");
    w.attach(&w.salt, "4.png", &png(4));
    assert_eq!(names(&w.u, &w.salt)[..3], before);
    assert_eq!(names(&w.u, &w.salt)[3], "4.png");
}

#[test]
fn undo_and_history_bring_the_list_back() {
    let w = world();
    let a = w.attach(&w.salt, "a.png", &png(1));
    let b = w.attach(&w.salt, "b.pdf", PDF);
    w.pass();
    w.set(&w.salt, &[(&b, "The ledger"), (&a, "")]);
    w.pass();
    w.set(&w.salt, &[(&b, "The ledger")]);
    w.pass();
    w.set(&w.salt, &[]);
    w.attach(&w.ash, "else.png", &png(9));
    let steps = w.u.entry_history("canon", &w.salt).unwrap();
    let said: Vec<String> = steps.iter().map(|s| s.changes.join(", ")).collect();
    let files = "Pictures and files";
    assert_eq!(said, [files, files, files, "Created"]);
    let past = w.u.past_entry("canon", &w.salt, steps[2].seq).unwrap();
    let shown: Vec<_> = (past.attachments.iter())
        .map(|a| (a.name.as_str(), a.caption.as_str(), a.gone))
        .collect();
    assert_eq!(
        shown,
        [("b.pdf", "The ledger", false), ("a.png", "", false)]
    );
    for archiving in [true, false] {
        let saved =
            w.u.restore_revision("canon", &w.salt, steps[2].seq, archiving)
                .unwrap();
        let back: Vec<_> = saved.entry.attachments.iter().map(|a| &a.name).collect();
        assert_eq!(back, ["b.pdf", "a.png"]);
        assert!(saved.files_gone.is_empty());
        assert!(!w.unused().contains(&"a.png".into()));
        w.set(&w.salt, &[]);
    }
}

#[test]
fn a_restore_leaves_out_files_deleted_since_and_says_so() {
    let w = world();
    let a = w.attach(&w.salt, "a.png", &png(1));
    let b = w.attach(&w.salt, "b.pdf", PDF);
    let c = w.attach(&w.salt, "c.png", &png(3));
    w.pass();
    let was = w.u.entry_history("canon", &w.salt).unwrap()[0].seq;
    w.set(&w.salt, &[]);
    w.u.delete_unused_files(&[format!("{a}.png")]).unwrap();
    // Taken away outside the app: its record is still there.
    std::fs::remove_file(w.path(&c, "png")).unwrap();
    let past = w.u.past_entry("canon", &w.salt, was).unwrap();
    let gone: Vec<bool> = past.attachments.iter().map(|a| a.gone).collect();
    assert_eq!(gone, [true, false, true]);
    let saved = w.u.restore_revision("canon", &w.salt, was, true).unwrap();
    assert_eq!(saved.files_gone, ["a.png", "c.png"]);
    assert_eq!(shas(&w.u, &w.salt), [b]);
}

/// A lost file is no reason to take the attachment away from an entry that still has it.
#[test]
fn a_restore_keeps_an_attachment_whose_file_is_missing_now_and_then() {
    let w = world();
    let a = w.attach(&w.salt, "a.png", &png(1));
    w.pass();
    let was = w.u.entry_history("canon", &w.salt).unwrap()[0].seq;
    w.set(&w.salt, &[(&a, "A caption")]);
    std::fs::remove_file(w.path(&a, "png")).unwrap();
    let saved = w.u.restore_revision("canon", &w.salt, was, true).unwrap();
    assert!(saved.files_gone.is_empty());
    assert_eq!(list(&w.u, &w.salt), [("a.png".into(), "".into())]);
}

#[test]
fn files_nothing_uses_are_listed_with_their_last_place() {
    let w = world();
    let a = w.attach(&w.salt, "plan.png", &png(1));
    w.attach(&w.ash, "arms.png", &png(1));
    let pdf = w.attach(&w.salt, "Ledger.pdf", PDF);
    w.pass();
    assert!(w.unused().is_empty());
    let was = w.u.entry_history("canon", &w.salt).unwrap()[0].seq;
    w.set(&w.salt, &[]);
    let when = w.u.entry_history("canon", &w.salt).unwrap()[0]
        .changed_at
        .clone();
    let unused = w.u.unused_files().unwrap().files;
    assert_eq!(unused.len(), 1, "the other entry still has the picture");
    let f = &unused[0];
    assert_eq!(f.file, format!("{pdf}.bin"));
    assert_eq!((f.name.as_str(), f.kind.as_str()), ("Ledger.pdf", "PDF"));
    assert_eq!(f.last_used_in.as_deref(), Some("Saltmarch"));
    assert_eq!(f.used_until.as_deref(), Some(when.as_str()));
    assert!(w.path(&pdf, "bin").is_file());
    w.u.restore_revision("canon", &w.salt, was, true).unwrap();
    assert!(w.unused().is_empty());

    // An entry deleted for good is still named, also for its page picture.
    let page = Picture::read("page.png", &png(5)).unwrap();
    w.u.set_picture(&format!("entry:{}", w.salt), &page)
        .unwrap();
    w.set(&w.ash, &[]);
    w.u.archive_entry(&w.salt).unwrap();
    assert!(w.unused().is_empty(), "archived");
    assert!(w.u.delete_entry(&w.salt).unwrap().deleted);
    let mut all = w.unused();
    all.sort();
    assert_eq!(all, ["Ledger.pdf", "page.png", "plan.png"]);
    let unused = w.u.unused_files().unwrap().files;
    assert!(unused.iter().all(|f| f.used_until.is_some()));
    assert!((unused.iter()).all(|f| f.last_used_in.as_deref() == Some("Saltmarch")));
    assert!(w.path(&a, "png").is_file());
}

#[test]
fn a_replaced_page_picture_and_what_the_history_forgot_are_listed_too() {
    let w = world();
    for shade in [1, 2] {
        let page = Picture::read(&format!("{shade}.png"), &png(shade)).unwrap();
        w.u.set_picture("universe", &page).unwrap();
    }
    let f = w.u.unused_files().unwrap().files.remove(0);
    assert_eq!((f.name.as_str(), f.kind.as_str()), ("1.png", "PNG"));
    assert_eq!(f.last_used_in.as_deref(), Some("Vael"));
    w.db()
        .execute("DELETE FROM revision WHERE op <> 'update'", [])
        .unwrap();
    let f = w.u.unused_files().unwrap().files.remove(0);
    assert_eq!(
        (f.name.as_str(), f.last_used_in, f.used_until),
        ("1.png", None, None)
    );
    // The author's own file isn't the app's: neither listed nor deleted.
    let own = w.dir().join("assets").join("notes.txt");
    std::fs::write(&own, "mine").unwrap();
    assert_eq!(w.unused(), ["1.png"]);
    refusal(w.u.delete_unused_files(&["notes.txt".into()]));
    assert!(own.is_file());
}

#[test]
fn only_unused_files_of_this_universe_can_be_deleted() {
    let w = world();
    let a = w.attach(&w.salt, "a.png", &png(1));
    let b = w.attach(&w.salt, "b.pdf", PDF);
    let page = Picture::read("page.png", &png(5)).unwrap();
    w.u.set_picture("universe", &page).unwrap();
    let page = w.u.pictures().unwrap()["universe"].clone().unwrap();
    w.set(&w.salt, &[(&a, "")]);
    let secret = w.dir().join("secret.bin");
    std::fs::write(&secret, "x").unwrap();
    let before = files(&w.dir().join("assets"));
    for bad in [
        format!("{a}.png"),
        format!("{page}.png"),
        "../../secret.bin".into(),
        secret.display().to_string(),
        format!("{}.png", "0".repeat(64)),
        String::new(),
    ] {
        // One that can't go stops them all.
        let why = refusal(w.u.delete_unused_files(&[format!("{b}.bin"), bad]));
        assert!(why.contains("Nothing was deleted"), "{why}");
        assert_eq!(files(&w.dir().join("assets")), before);
    }
    w.u.delete_unused_files(&[format!("{b}.bin")]).unwrap();
    assert!(secret.is_file());
    assert_eq!(files(&w.dir().join("assets")).len(), 2);
    assert!(w.unused().is_empty());
    let left: i64 = w
        .db()
        .query_row("SELECT count(*) FROM asset", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 2);
    assert!(validate(&w.dir()).unwrap().damage.is_empty());
}

/// A crash between deleting a file and writing it down leaves a record nobody sees.
#[test]
fn a_record_whose_file_is_gone_leaves_with_the_next_delete() {
    let w = world();
    let a = w.attach(&w.salt, "a.png", &png(1));
    let b = w.attach(&w.salt, "b.pdf", PDF);
    let used = w.attach(&w.salt, "c.png", &png(3));
    let unused = w.attach(&w.salt, "d.png", &png(4));
    w.set(&w.salt, &[(&used, "")]);
    std::fs::remove_file(w.path(&a, "png")).unwrap();
    std::fs::remove_file(w.path(&used, "png")).unwrap();
    w.u.delete_unused_files(&[format!("{b}.bin")]).unwrap();
    let db = w.db();
    let mut left = db.prepare("SELECT sha256 FROM asset").unwrap();
    let left = left.query_map([], |r| r.get(0)).unwrap();
    let mut left: Vec<String> = left.map(Result::unwrap).collect();
    let mut kept = [used, unused];
    left.sort();
    kept.sort();
    assert_eq!(left, kept);
}

/// A junction on Windows, where making other links needs special rights.
fn link(to: &Path, at: &Path) {
    #[cfg(windows)]
    assert!(
        std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([at, to])
            .output()
            .unwrap()
            .status
            .success()
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).unwrap();
}

#[test]
fn a_link_inside_assets_is_never_followed() {
    let w = world();
    let sha = w.attach(&w.salt, "a.png", &png(1));
    w.set(&w.salt, &[]);
    let folder = w.path(&sha, "png").parent().unwrap().to_path_buf();
    let elsewhere = w.tmp.path().join("elsewhere");
    std::fs::rename(&folder, &elsewhere).unwrap();
    link(&elsewhere, &folder);
    assert!(w.path(&sha, "png").is_file(), "the link works");
    assert!(w.unused().is_empty());
    refusal(w.u.delete_unused_files(&[format!("{sha}.png")]));
    assert_eq!(files(&elsewhere).len(), 1);
}

/// What was unused when the list was shown may be in use when the author presses Delete.
#[test]
fn a_file_attached_again_meanwhile_is_not_deleted() {
    let w = world();
    let a = w.attach(&w.salt, "a.png", &png(1));
    w.set(&w.salt, &[]);
    let shown = w.u.unused_files().unwrap().files.remove(0).file;
    // From another window of the app, on the same universe.
    let other = Universe::open(&w.dir()).unwrap();
    other
        .attach(&w.ash, &Upload::read("b.png", &png(1)).unwrap())
        .unwrap();
    assert!(refusal(w.u.delete_unused_files(&[shown])).contains("in use"));
    assert!(w.path(&a, "png").is_file());
}

/// Two windows at once: whoever comes first, an attached file is always there.
#[test]
fn attaching_and_deleting_at_the_same_time_never_loses_a_file() {
    let w = world();
    let upload = Upload::read("a.png", &png(1)).unwrap();
    let dir = w.dir();
    std::thread::scope(|s| {
        s.spawn(|| {
            let other = Universe::open(&dir).unwrap();
            for _ in 0..40 {
                let unused = other.unused_files().unwrap().files;
                let all: Vec<String> = unused.into_iter().map(|f| f.file).collect();
                let _ = other.delete_unused_files(&all);
            }
        });
        let u = Universe::open(&dir).unwrap();
        for _ in 0..40 {
            let sha = u.attach(&w.salt, &upload).unwrap()[0].sha256.clone();
            assert!(w.path(&sha, "png").is_file());
            u.set_attachments(&w.salt, &[sha], &[]).unwrap();
        }
    });
}

#[test]
fn only_pictures_are_handed_out_to_be_drawn() {
    let w = world();
    let picture = w.attach(&w.salt, "plan.png", &png(1));
    let shown = |sha: &str| w.u.picture_path(sha).and_then(|p| read_picture(&p));
    assert_eq!(shown(&picture).unwrap(), png(1));
    let svg = b"<svg xmlns='http://www.w3.org/2000/svg'><script/></svg>";
    let html = b"<html><script>alert(1)</script></html>";
    for (name, bytes) in [("a.svg", &svg[..]), ("a.html", html), ("a.png.pdf", PDF)] {
        let sha = w.attach(&w.salt, name, bytes);
        refusal(shown(&sha));
        // A record from someone else may lie about it.
        w.db()
            .execute("UPDATE asset SET ext = 'png' WHERE sha256 = ?1", [&sha])
            .unwrap();
        std::fs::write(w.path(&sha, "png"), bytes).unwrap();
        refusal(shown(&sha));
    }
    // Stored pictures are never larger than 3840 pixels, so this isn't the app's.
    let mut large = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(3841, 1)
        .write_to(&mut large, image::ImageFormat::Png)
        .unwrap();
    std::fs::write(w.path(&picture, "png"), large.get_ref()).unwrap();
    assert!(refusal(shown(&picture)).contains("damaged"));
    for bad in ["", "..", "../../universe.sqlite", &"0".repeat(64)] {
        refusal(shown(bad));
    }
    std::fs::remove_file(w.path(&picture, "png")).unwrap();
    assert!(refusal(shown(&picture)).contains("missing"));
}

#[test]
fn a_stored_picture_can_be_the_page_picture_without_a_second_copy() {
    let w = world();
    let picture = w.attach(&w.salt, "plan.png", &png(1));
    let pdf = w.attach(&w.salt, "a.pdf", PDF);
    let owner = format!("entry:{}", w.salt);
    w.u.use_as_picture(&owner, Some(&picture)).unwrap();
    assert_eq!(w.u.pictures().unwrap()[&owner].as_ref(), Some(&picture));
    assert_eq!(files(&w.dir().join("assets")).len(), 2);
    refusal(w.u.use_as_picture(&owner, Some(&pdf)));
    refusal(w.u.use_as_picture(&owner, Some(&"0".repeat(64))));
    let missing = w.u.use_as_picture("entry:nope", Some(&picture));
    assert!(matches!(missing, Err(CoreError::NotFound(_))));
    assert_eq!(w.u.pictures().unwrap().len(), 1);
    // Both uses count.
    w.set(&w.salt, &[(&pdf, "")]);
    assert!(w.unused().is_empty());
}

#[test]
fn a_copy_goes_to_the_folder_under_its_own_name_and_never_over_a_file() {
    let w = world();
    let to = w.tmp.path().join("Downloads");
    std::fs::create_dir(&to).unwrap();
    let copy = |sha: &str| w.u.copy_of(&w.salt, sha).and_then(|c| c.save(&to));
    let pdf = w.attach(&w.salt, "Ledger 3.2.pdf", PDF);
    for name in ["Ledger 3.2.pdf", "Ledger 3.2 (2).pdf", "Ledger 3.2 (3).pdf"] {
        let path = copy(&pdf).unwrap();
        assert_eq!(Path::new(&path), to.join(name));
        assert_eq!(std::fs::read(&path).unwrap(), PDF);
        std::fs::write(&path, "the author's own").unwrap();
    }
    std::fs::create_dir(to.join("folder")).unwrap();
    let folder = w.attach(&w.salt, "folder", b"no kind");
    assert!(copy(&folder).unwrap().ends_with("folder (2)"));

    // Names from someone else's universe.
    let long = format!("{}.pdf", "é".repeat(400));
    let hidden = format!("{}.exe.{}", "a".repeat(146), "b".repeat(300));
    for (name, saved) in [
        ("CON.pdf", Some("File CON.pdf")),
        ("com¹.pdf", Some("File com¹.pdf")),
        (r"..\..\evil.pdf", Some("evil.pdf")),
        ("../../up.pdf", Some("up.pdf")),
        ("a<b>|c?.pdf ", Some("abc.pdf")),
        ("...", Some("File")),
        ("\u{202e}\u{200e}", Some("File (2)")),
        (
            "fdp\u{202e}\u{61c}\u{200e}\u{200f}\u{202a}\u{2066}\u{2069}.pdf",
            Some("fdp.pdf"),
        ),
        (&long, Some(&*format!("{}.pdf", "é".repeat(75)))),
        ("x.exe", None),
        ("x.exe.", None),
        ("x.txt:y.exe", None),
        (&hidden, None),
    ] {
        w.db()
            .execute(
                "UPDATE attachment SET name = ?1 WHERE sha256 = ?2",
                [name, &pdf],
            )
            .unwrap();
        let before = files(w.tmp.path()).len();
        match saved {
            Some(saved) => assert_eq!(Path::new(&copy(&pdf).unwrap()), to.join(saved)),
            None => assert!(refusal(copy(&pdf)).contains("program")),
        }
        let more = usize::from(saved.is_some());
        assert_eq!(files(w.tmp.path()).len(), before + more, "{name}");
    }
}

/// Another program may take the name between looking and writing.
#[test]
fn copies_saved_at_the_same_moment_each_get_their_own_name() {
    let w = world();
    let to = tempfile::tempdir().unwrap();
    let sha = w.attach(&w.salt, "a.pdf", PDF);
    let copy = w.u.copy_of(&w.salt, &sha).unwrap();
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                for _ in 0..10 {
                    copy.save(to.path()).unwrap();
                }
            });
        }
    });
    assert_eq!(files(to.path()).len(), 80);
}

#[test]
fn a_copied_picture_ends_in_what_it_is() {
    let w = world();
    let to = w.tmp.path().join("Downloads");
    std::fs::create_dir(&to).unwrap();
    // Shrunk and opaque, so it is stored as a JPEG.
    let mut large = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(4000, 10)
        .write_to(&mut large, image::ImageFormat::Png)
        .unwrap();
    let mut sha = w.attach(&w.salt, "map.png", large.get_ref());
    let attached = w.u.entry("canon", &w.salt).unwrap().unwrap().attachments;
    assert_eq!(
        (attached[0].width, attached[0].kind.as_str()),
        (3840, "JPEG")
    );
    for (name, saved) in [
        ("map.png", "map.jpg"),
        ("map.JPEG", "map.JPEG"),
        ("map.v2", "map.v2.jpg"),
        ("map", "map (2).jpg"),
    ] {
        w.db()
            .execute("UPDATE attachment SET name = ?1", [name])
            .unwrap();
        let path = w.u.copy_of(&w.salt, &sha).unwrap().save(&to).unwrap();
        assert_eq!(Path::new(&path), to.join(saved));
    }
    sha.replace_range(..1, "x");
    refusal(w.u.copy_of(&w.salt, &sha).map(|_| ()));
}

#[test]
fn a_copy_that_fails_leaves_nothing_behind() {
    let w = world();
    let to = w.tmp.path().join("Downloads");
    let sha = w.attach(&w.salt, "a.pdf", PDF);
    let copy = || w.u.copy_of(&w.salt, &sha).unwrap().save(&to);
    assert!(refusal(copy()).contains("folder"));
    assert!(!to.exists());
    std::fs::create_dir(&to).unwrap();
    let file = w.path(&sha, "bin");
    std::fs::write(&file, b"changed").unwrap();
    assert!(refusal(copy()).contains("damaged"));
    std::fs::remove_file(&file).unwrap();
    assert!(refusal(copy()).contains("missing"));
    assert!(files(&to).is_empty());
    // Adding the file again repairs it, also when its size is right.
    for broken in [None, Some(vec![b'x'; PDF.len()])] {
        if let Some(bytes) = broken {
            std::fs::write(&file, bytes).unwrap();
        }
        w.attach(&w.salt, "again.pdf", PDF);
        assert_eq!(std::fs::read(&file).unwrap(), PDF);
    }
    assert_eq!(names(&w.u, &w.salt), ["a.pdf"]);
}

/// As when the disk is full: the file can't get its place.
#[test]
fn a_file_that_cannot_be_stored_is_not_attached_and_leaves_nothing() {
    let w = world();
    let sha = w.attach(&w.salt, "a.pdf", PDF);
    w.set(&w.salt, &[]);
    w.u.delete_unused_files(&[format!("{sha}.bin")]).unwrap();
    std::fs::create_dir_all(w.path(&sha, "bin").join("in the way")).unwrap();
    let failed = w.u.attach(&w.salt, &Upload::read("a.pdf", PDF).unwrap());
    assert!(matches!(failed, Err(CoreError::Io(_))));
    assert!(names(&w.u, &w.salt).is_empty());
    assert!(files(&w.dir().join("assets")).is_empty(), "no .tmp either");
    let sql = "SELECT count(*) FROM asset";
    let records: i64 = w.db().query_row(sql, [], |r| r.get(0)).unwrap();
    assert_eq!(records, 0);
}

#[test]
fn a_tampered_record_never_becomes_a_path_outside_the_universe() {
    let w = world();
    let sha = w.attach(&w.salt, "a.png", &png(1));
    for ext in ["png/../../../universe.sqlite", "exe", "PNG", ""] {
        w.db().execute("UPDATE asset SET ext = ?1", [ext]).unwrap();
        refusal(w.u.picture_path(&sha));
        refusal(w.u.copy_of(&w.salt, &sha));
        refusal(w.u.use_as_picture(&format!("entry:{}", w.salt), Some(&sha)));
    }
}

/// The JSON of an export of a universe with a picture and a PDF, changed by `change`, read in again.
fn imported(w: &World, change: impl Fn(&mut Value)) -> Result<Universe, CoreError> {
    let made = export(&w.dir(), Some(&w.tmp.path().join("out")), false).unwrap();
    let file = Path::new(&made.path).join("universe.json");
    let mut data: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    change(&mut data);
    std::fs::write(&file, data.to_string()).unwrap();
    let into = w.tmp.path().join("into");
    let there = || std::fs::read_dir(&into).map_or(0, |d| d.count());
    let before = there();
    let made = import(Path::new(&made.path), &into);
    if made.is_err() {
        assert_eq!(there(), before);
    }
    Universe::open(Path::new(&made?.path))
}

#[test]
fn an_export_from_someone_else_cannot_lead_outside_or_lie() {
    let w = world();
    let pdf = w.attach(&w.salt, "a.pdf", PDF);
    w.attach(&w.salt, "b.png", &png(1));
    let u = imported(&w, |_| ()).unwrap();
    assert_eq!(names(&u, &w.salt), ["a.pdf", "b.png"]);
    assert_eq!(u.unused_files().unwrap().count, 0);
    drop(u);

    let asset = |d: &mut Value, column: &str, value: Value| {
        let rows = d["assets"].as_array_mut().unwrap();
        let row = rows.iter_mut().find(|a| a["ext"] == "bin").unwrap();
        row[column] = value;
    };
    let attachment = |d: &mut Value, column: &str, value: Value| {
        let rows = d["attachments"].as_array_mut().unwrap();
        let row = rows.iter_mut().find(|a| a["name"] == "a.pdf").unwrap();
        row[column] = value;
    };
    type Change<'a> = Box<dyn Fn(&mut Value) + 'a>;
    let wrong: Vec<Change> = vec![
        Box::new(|d| asset(d, "ext", json!("exe"))),
        Box::new(|d| asset(d, "ext", json!("/../../x"))),
        Box::new(|d| asset(d, "bytes", json!(1))),
        Box::new(|d| asset(d, "bytes", json!(-1))),
        Box::new(|d| asset(d, "bytes", json!("many"))),
        Box::new(|d| asset(d, "bytes", json!(1.5))),
        Box::new(|d| asset(d, "width", json!("wide"))),
        Box::new(|d| asset(d, "height", json!(-1))),
        Box::new(|d| asset(d, "width", json!(3841))),
        Box::new(|d| attachment(d, "sha256", json!("../../x"))),
        Box::new(|d| attachment(d, "entity_id", json!("gone"))),
        Box::new(|d| attachment(d, "position", json!("first"))),
        Box::new(|d| attachment(d, "position", json!(0.5))),
        Box::new(|d| attachment(d, "name", json!(" "))),
        Box::new(|d| attachment(d, "name", json!(null))),
        Box::new(|d| {
            let rows = d["attachments"].as_array_mut().unwrap();
            rows.push(rows[0].clone());
        }),
        Box::new(|d| _ = d.as_object_mut().unwrap().remove("attachments")),
    ];
    for (n, change) in wrong.iter().enumerate() {
        match imported(&w, change) {
            Err(CoreError::Refused(_) | CoreError::Db(_)) => {}
            other => panic!("{n}: {other:?}"),
        }
    }

    // The name is the author's words, whatever it says; it is cleaned where a file gets it.
    let name = r"..\..\Start Menu\run.exe";
    let u = imported(&w, |d| attachment(d, "name", json!(name))).unwrap();
    assert_eq!(names(&u, &w.salt)[0], name);
    let to = w.tmp.path().join("Downloads");
    std::fs::create_dir(&to).unwrap();
    refusal(u.copy_of(&w.salt, &pdf).unwrap().save(&to));
    assert!(files(&to).is_empty());
}

#[test]
fn thousands_of_attachments_stay_quick() {
    let w = world();
    let u = imported(&w, |d| {
        for n in 0..5000 {
            let sha = format!("{n:064x}");
            d["assets"]
                .as_array_mut()
                .unwrap()
                .push(json!({"sha256": sha, "ext": "bin",
                "filename": "x", "bytes": 1, "width": 0, "height": 0}));
            d["attachments"]
                .as_array_mut()
                .unwrap()
                .push(json!({"entity_id": w.salt,
                "sha256": sha, "name": format!("{n}.pdf"), "caption": "", "position": n, "framing": {}, "in_box": false}));
        }
    })
    .unwrap();
    let start = std::time::Instant::now();
    let all = shas(&u, &w.salt);
    assert_eq!(all.len(), 5000);
    let seq = u.entry_history("canon", &w.salt).unwrap()[0].seq;
    let moved: Vec<_> = all.iter().rev().map(|s| (s.as_str(), "")).collect();
    u.set_attachments(&w.salt, &all, &edits(&moved)).unwrap();
    u.entry_history("canon", &w.salt).unwrap();
    u.restore_revision("canon", &w.salt, seq, true).unwrap();
    println!("{:?}", start.elapsed());
    assert!(
        start.elapsed().as_secs_f64() < 10.0,
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn a_shorter_history_keeps_what_is_attached_and_where_it_was_last() {
    let w = world();
    let a = w.attach(&w.salt, "a.png", &png(1));
    let b = w.attach(&w.salt, "b.pdf", PDF);
    w.set(&w.salt, &[(&b, ""), (&a, "")]);
    w.set(&w.salt, &[(&a, "")]);
    w.db()
        .execute(
            "UPDATE revision SET changed_at = '2020-01-01T00:00:00.000Z'",
            [],
        )
        .unwrap();
    w.u.create_type("Later", None).unwrap();
    w.u.set_history_days(Some(1)).unwrap();
    assert_eq!(names(&w.u, &w.salt), ["a.png"]);
    let steps = w.u.entry_history("canon", &w.salt).unwrap();
    let past = w.u.past_entry("canon", &w.salt, steps[0].seq).unwrap();
    assert_eq!(past.attachments.len(), 1);
    let f = w.u.unused_files().unwrap().files.remove(0);
    assert_eq!(
        (f.name.as_str(), f.last_used_in.as_deref()),
        ("b.pdf", Some("Saltmarch"))
    );
}

#[test]
fn a_duplicate_has_its_own_files_and_a_new_universe_from_it_none() {
    let w = world();
    let sha = w.attach(&w.salt, "a.pdf", PDF);
    let copy = w.u.duplicate().unwrap();
    w.set(&w.salt, &[]);
    w.u.delete_unused_files(&[format!("{sha}.bin")]).unwrap();
    assert_eq!(names(&copy, &w.salt), ["a.pdf"]);
    let to = tempfile::tempdir().unwrap();
    copy.copy_of(&w.salt, &sha)
        .unwrap()
        .save(to.path())
        .unwrap();
    let mut s = Session::new(to.path().join("config").join("recent.json"));
    let from = PathBuf::from(copy.info().path);
    s.create(to.path(), "Next", Some(&from), &NoopSink).unwrap();
    assert!(files(&to.path().join("Next").join("assets")).is_empty());
}
