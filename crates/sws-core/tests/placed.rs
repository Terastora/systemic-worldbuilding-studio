//! Pictures that stand in the text of an article (docs/superpowers/specs/2026-12-23-pictures-in-text-design.md).

use std::path::PathBuf;

use sws_core::{
    AttachmentEdit, EntryPatch, Framing, SearchQuery, Universe, Upload, copy_entries, export,
    import, validate,
};

struct World {
    tmp: tempfile::TempDir,
    u: Universe,
    salt: String,
}

fn png(shade: u8) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(8, 6, image::Rgb([shade, 90, 40]))
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let u = Universe::create_in(tmp.path(), "Vael").unwrap();
    let place = u.create_type("Places", None).unwrap().id;
    let salt = u.create_entry(&place, "canon", "Saltmarch").unwrap().id;
    World { tmp, u, salt }
}

impl World {
    fn dir(&self) -> PathBuf {
        self.u.info().path.into()
    }
    fn attach(&self, name: &str, shade: u8) -> String {
        let upload = Upload::read(name, &png(shade)).unwrap();
        let list = self.u.attach(&self.salt, &upload).unwrap();
        assert!(list.iter().any(|a| a.sha256 == upload.sha256()));
        upload.sha256().into()
    }
    fn detach_all(&self) {
        let known: Vec<String> = (self.u.entry("canon", &self.salt).unwrap().unwrap())
            .attachments
            .into_iter()
            .map(|a| a.sha256)
            .collect();
        self.u.set_attachments(&self.salt, &known, &[]).unwrap();
    }
    fn write(&self, body: &str) {
        let patch = EntryPatch {
            body_md: Some(body.into()),
            ..Default::default()
        };
        self.u.update_entry("canon", &self.salt, &patch).unwrap();
    }
    fn unused(&self) -> Vec<String> {
        let files = self.u.unused_files().unwrap().files;
        files.into_iter().map(|f| f.name).collect()
    }
}

#[test]
fn a_picture_in_a_text_is_in_use_until_the_history_forgets_it() {
    let w = world();
    let sha = w.attach("quay.png", 1);
    w.write(&format!("One\n\n![](swu://asset/{sha} \"right 40%\")"));
    w.detach_all();
    assert!(w.unused().is_empty());
    let why = w.u.delete_unused_files(&[format!("{sha}.png")]);
    assert!(why.unwrap_err().to_string().contains("in use"));
    // Undo and History can still bring this text back.
    w.write("One");
    assert!(w.unused().is_empty());
    // A crash can't make its record go either.
    w.u.delete_unused_files(&[]).unwrap();
    assert!(w.u.picture_path(&sha).is_ok());
    // Nothing can bring back a deleted entry.
    w.u.archive_entry(&w.salt).unwrap();
    w.u.delete_entry(&w.salt).unwrap();
    assert_eq!(w.unused(), ["quay.png"]);
}

#[test]
fn an_export_without_history_has_the_pictures_its_texts_show() {
    let w = world();
    let shown = w.attach("quay.png", 1);
    w.attach("gone.png", 2);
    w.write(&format!("a \"quote\" ![](swu://asset/{shown})"));
    w.detach_all();
    let out = export(&w.dir(), None, false).unwrap();
    assert_eq!((out.pictures, out.missing), (1, 0));
    let back = import(out.path.as_ref(), w.tmp.path()).unwrap();
    let back = PathBuf::from(back.path);
    assert_eq!(validate(&back).unwrap(), validate(&w.dir()).unwrap());
    let u = Universe::open(&back).unwrap();
    assert!(u.picture_path(&shown).unwrap().is_file());
}

#[test]
fn a_picture_that_is_not_stored_is_named() {
    let w = world();
    let sha = w.attach("quay.png", 1);
    w.write(&format!("![](swu://asset/{sha})"));
    assert!(validate(&w.dir()).unwrap().entry_problems.is_empty());
    let other = "0".repeat(64);
    w.write(&format!(
        "![](swu://asset/{sha})\n\n![](swu://asset/{other})"
    ));
    let found = validate(&w.dir()).unwrap();
    assert!(found.damage.is_empty());
    let [p] = &found.entry_problems[..] else {
        panic!("{:?}", found.entry_problems)
    };
    assert_eq!(
        (&p.id, &*p.name, &*p.timeline),
        (&w.salt, "Saltmarch", "canon")
    );
    assert_eq!(
        p.problem,
        "A picture in the text isn't stored in this universe"
    );
}

#[test]
fn the_text_files_name_the_picture_in_a_readable_line() {
    let w = world();
    let sha = w.attach("quay.png", 1);
    let list = [AttachmentEdit {
        sha256: sha.clone(),
        caption: "The *old* quay".into(),
        in_box: false,
        framing: Framing::default(),
    }];
    w.u.set_attachments(&w.salt, std::slice::from_ref(&sha), &list)
        .unwrap();
    let other = "0".repeat(64);
    w.write(&format!(
        "One\n\n![At [low] tide](swu://asset/{sha} \"left 30%\")\n\n![](swu://asset/{sha})\n\n![](swu://asset/{other})\n\n\
         `![x](swu://asset/{sha})` ![w](https://e.x/y.png)"
    ).replace("[low]", "\\[low\\]"));
    copy_entries(&w.dir()).unwrap();
    let text = std::fs::read_to_string(w.dir().join("Entries/Saltmarch.md")).unwrap();
    let wanted = format!(
        "One\n\n*Picture: At \\[low\\] tide*\n\n*Picture: The \\*old\\* quay*\n\n*Picture*\n\n\
         `![x](swu://asset/{sha})` ![w](https://e.x/y.png)\n"
    );
    assert!(text.contains(&wanted), "{text}");
}

#[test]
fn a_search_finds_the_caption_and_never_shows_the_address() {
    let w = world();
    let sha = w.attach("quay.png", 1);
    w.write(&format!(
        "![The quay](swu://asset/{sha} \"right 40%\")\n\nSalt lies here."
    ));
    let find = |text: &str| {
        let query = SearchQuery {
            text: text.into(),
            ..Default::default()
        };
        w.u.search("canon", &query).unwrap().hits
    };
    assert_eq!(
        find("quay")[0].excerpt,
        "The \u{FDD0}quay\u{FDD1} Salt lies here."
    );
    // A search that begins its line in the middle of the address, or finds a word of its title.
    let long = "All that the harbour master ever wrote down about it ".repeat(2);
    for gap in (0..30).map(|n| "a ".repeat(n)) {
        w.write(&format!(
            "{long}\n\n![](swu://asset/{sha} \"right 40%\")\n\n{gap}Salt lies here."
        ));
        for word in ["Salt", "right"] {
            let line = &find(word)[0].excerpt;
            assert!(!line.contains(['"', ')', '%']), "{line}");
        }
    }
    assert!(find("asset").is_empty() && find(&sha[..8]).is_empty());
}
