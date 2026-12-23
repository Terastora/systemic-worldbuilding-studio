//! Issue #24: pictures for universes, types, entries and the start page.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::codecs::png::PngEncoder;
use image::{
    DynamicImage, ImageDecoder, ImageEncoder, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage,
};
use sws_core::{CoreError, Framing, NoopSink, Picture, Session, Universe, Upload};

fn encode(image: DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, format).unwrap();
    out.into_inner()
}

fn png(shade: u8, width: u32, height: u32) -> Vec<u8> {
    let image = RgbImage::from_pixel(width, height, Rgb([shade, 90, 40]));
    encode(image.into(), ImageFormat::Png)
}

fn picture(shade: u8) -> Picture {
    Picture::read("saltmarch.png", &png(shade, 8, 6)).unwrap()
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let mut found = vec![];
    for f in std::fs::read_dir(dir).unwrap() {
        let p = f.unwrap().path();
        if p.is_dir() {
            found.extend(files(&p));
        } else {
            found.push(p);
        }
    }
    found
}

fn universe() -> (tempfile::TempDir, Universe, String, String) {
    let tmp = tempfile::tempdir().unwrap();
    let u = Universe::create(tmp.path(), "Test Universe").unwrap();
    let place = u.create_type("Places", None).unwrap().id;
    let salt = u.create_entry(&place, "canon", "Saltmarch").unwrap().id;
    (tmp, u, format!("type:{place}"), format!("entry:{salt}"))
}

#[test]
fn a_picture_is_kept_as_it_was_and_the_same_file_is_stored_once() {
    let (tmp, u, place, salt) = universe();
    for owner in ["universe", &place, &salt] {
        u.set_picture(owner, &picture(1)).unwrap();
    }
    assert_eq!(u.pictures().unwrap().len(), 3);
    let stored = files(&tmp.path().join("assets"));
    assert_eq!(stored.len(), 1, "{stored:?}");
    let file = u.picture_file(&salt).unwrap();
    assert_eq!(file, stored[0]);
    assert_eq!(std::fs::read(&file).unwrap(), png(1, 8, 6));
    let sha = u.pictures().unwrap()[&salt].clone().unwrap();
    assert_eq!(file.file_stem().unwrap(), sha.as_str());
    assert_eq!(file.parent().unwrap().file_name().unwrap(), &sha[..2]);
}

#[test]
fn replaced_and_removed_pictures_leave_files_that_are_reported_not_deleted() {
    let (tmp, u, _, salt) = universe();
    assert_eq!(u.unused_files().unwrap().count, 0);
    u.set_picture(&salt, &picture(1)).unwrap();
    u.set_picture(&salt, &picture(2)).unwrap();
    assert_eq!(u.unused_files().unwrap().count, 1);
    u.clear_picture(&salt).unwrap();
    assert!(matches!(u.picture_file(&salt), Err(CoreError::NotFound(_))));
    let unused = u.unused_files().unwrap();
    let stored = files(&tmp.path().join("assets"));
    let size: u64 = stored.iter().map(|f| f.metadata().unwrap().len()).sum();
    assert_eq!(
        (unused.count, unused.bytes, stored.len()),
        (2, size as f64, 2)
    );
    // Choosing an unused picture again brings it back into use.
    u.set_picture("universe", &picture(1)).unwrap();
    assert_eq!(u.unused_files().unwrap().count, 1);
}

#[test]
fn deleting_a_type_or_entry_takes_its_picture_choice_with_it() {
    let (_tmp, u, place, salt) = universe();
    u.set_picture(&place, &picture(1)).unwrap();
    u.set_picture(&salt, &picture(1)).unwrap();
    let id = salt.strip_prefix("entry:").unwrap();
    u.archive_entry(id).unwrap();
    assert!(u.delete_entry(id).unwrap().deleted);
    u.delete_type(place.strip_prefix("type:").unwrap()).unwrap();
    assert!(u.pictures().unwrap().is_empty());
}

#[test]
fn an_unknown_owner_is_refused_and_stores_nothing() {
    let (tmp, u, ..) = universe();
    for owner in ["entry:nope", "type:nope", "nope", "start", "dir:x"] {
        let refused = u.set_picture(owner, &picture(1));
        assert!(matches!(refused, Err(CoreError::NotFound(_))), "{owner}");
    }
    assert!(files(&tmp.path().join("assets")).is_empty());
}

#[test]
fn files_that_are_not_pictures_or_are_damaged_are_refused() {
    let whole = png(1, 300, 300);
    let half = &whole[..whole.len() / 2];
    let svg = b"<svg xmlns='http://www.w3.org/2000/svg'/>";
    for bytes in [&b""[..], b"hello", svg, half] {
        assert!(matches!(
            Picture::read("x", bytes),
            Err(CoreError::Refused(_))
        ));
    }
}

#[test]
fn a_picture_that_claims_too_many_pixels_is_refused_before_it_is_decoded() {
    // A real 1x1 PNG whose header is rewritten to claim 60000 x 60000 (with a correct checksum).
    let mut bomb = png(1, 1, 1);
    bomb[16..20].copy_from_slice(&60_000u32.to_be_bytes());
    bomb[20..24].copy_from_slice(&60_000u32.to_be_bytes());
    let mut crc = u32::MAX;
    for b in &bomb[12..29] {
        crc ^= u32::from(*b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
    }
    bomb[29..33].copy_from_slice(&(!crc).to_be_bytes());
    let Err(CoreError::Refused(why)) = Picture::read("bomb.png", &bomb) else {
        panic!("not refused");
    };
    assert!(why.contains("too many pixels"), "{why}");
}

#[test]
fn large_pictures_are_stored_smaller_and_keep_transparency() {
    let (_tmp, u, place, salt) = universe();
    let photo = encode(RgbImage::new(4000, 1000).into(), ImageFormat::Jpeg);
    let glass = RgbaImage::from_pixel(1000, 4000, Rgba([9, 9, 9, 0]));
    let glass = encode(glass.into(), ImageFormat::Png);
    for (owner, bytes, size, ext) in [
        (&place, photo, (3840, 960), "jpg"),
        (&salt, glass, (960, 3840), "png"),
    ] {
        u.set_picture(owner, &Picture::read("big", &bytes).unwrap())
            .unwrap();
        let file = u.picture_file(owner).unwrap();
        assert_eq!(file.extension().unwrap(), ext);
        let kept = image::open(&file).unwrap();
        assert_eq!((kept.width(), kept.height()), size);
        assert_eq!(kept.color().has_alpha(), ext == "png");
    }
}

/// Phones store a photo lying down, with a note that says how to turn it.
#[test]
fn a_photo_with_a_note_to_turn_it_has_the_size_it_is_shown_in() {
    let (_tmp, u, _, salt) = universe();
    let id = &salt["entry:".len()..];
    let quarter = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
    for (width, shown) in [(40, (10, 40)), (4000, (960, 3840))] {
        let mut photo = Cursor::new(Vec::new());
        let mut encoder = image::codecs::jpeg::JpegEncoder::new(&mut photo);
        encoder.set_exif_metadata(quarter.to_vec()).unwrap();
        RgbImage::new(width, width / 4)
            .write_with_encoder(encoder)
            .unwrap();
        let photo = photo.into_inner();
        let list = u.attach(id, &Upload::read("photo.jpg", &photo).unwrap());
        let last = list.unwrap().pop().unwrap();
        assert_eq!((last.width, last.height), shown);
        if width == 40 {
            let kept = std::fs::read(u.picture_path(&last.sha256).unwrap()).unwrap();
            assert_eq!(kept, photo, "the author's own bytes");
        }
    }
}

#[test]
fn a_shrunk_picture_keeps_its_colours_and_an_opaque_one_never_becomes_a_png() {
    let mut profile = vec![0u8; 128];
    profile[16..20].copy_from_slice(b"RGB ");
    let mut photo = Cursor::new(Vec::new());
    let mut encoder = PngEncoder::new(&mut photo);
    encoder.set_icc_profile(profile.clone()).unwrap();
    RgbaImage::from_pixel(4000, 400, Rgba([9, 90, 9, 255]))
        .write_with_encoder(encoder)
        .unwrap();
    let (_tmp, u, ..) = universe();
    let photo = Picture::read("photo.png", photo.get_ref()).unwrap();
    u.set_picture("universe", &photo).unwrap();
    let file = u.picture_file("universe").unwrap();
    assert_eq!(file.extension().unwrap(), "jpg");
    let reader = image::ImageReader::open(&file).unwrap();
    let mut kept = reader.into_decoder().unwrap();
    assert_eq!(kept.icc_profile().unwrap(), Some(profile));
    let kept = DynamicImage::from_decoder(kept).unwrap().to_rgb8();
    let near = |a: u8, b: u8| a.abs_diff(b) < 4;
    assert!(
        kept.pixels()
            .all(|p| near(p[0], 9) && near(p[1], 90) && near(p[2], 9))
    );
}

#[test]
fn a_picture_of_3840_pixels_is_kept_byte_for_byte_and_one_more_is_shrunk() {
    let (_tmp, u, place, _) = universe();
    for (width, height, same) in [
        (3840, 20, true),
        (20, 3840, true),
        (3841, 20, false),
        (20, 3841, false),
    ] {
        let given = png(7, width, height);
        u.set_picture(&place, &Picture::read("a.png", &given).unwrap())
            .unwrap();
        let kept = std::fs::read(u.picture_file(&place).unwrap()).unwrap();
        assert_eq!(kept == given, same, "{width} x {height}");
        let kept = image::load_from_memory(&kept).unwrap();
        assert_eq!(kept.width().max(kept.height()), 3840);
    }
}

#[test]
fn a_tampered_record_never_becomes_a_path_outside_the_universe() {
    let (tmp, u, ..) = universe();
    u.set_picture("universe", &picture(1)).unwrap();
    let conn = rusqlite::Connection::open(tmp.path().join("universe.sqlite")).unwrap();
    let share = format!(r"\\host\share\{}", "a".repeat(51));
    let accents = "é".repeat(64);
    let upper = "A".repeat(64);
    let fine = "a".repeat(64);
    for (sha, ext) in [
        (&share, "png"),
        (&accents, "png"),
        (&upper, "png"),
        (&fine, "/../../../secret.png"),
    ] {
        conn.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
        conn.execute("UPDATE asset SET sha256 = ?1, ext = ?2", [sha, ext])
            .unwrap();
        conn.execute("UPDATE picture SET sha256 = ?1", [sha])
            .unwrap();
        assert!(matches!(u.picture_file("universe"), Err(CoreError::Db(_))));
    }
}

#[test]
fn what_a_crash_left_behind_is_reported_or_replaced() {
    let (tmp, u, ..) = universe();
    u.set_picture("universe", &picture(1)).unwrap();
    let half = u.picture_file("universe").unwrap().with_extension("tmp");
    std::fs::write(half, b"half").unwrap();
    assert_eq!(u.unused_files().unwrap().count, 1);

    let config = tmp.path().join("config");
    let mut s = Session::new(config.join("recent.json"));
    s.set_picture("start", &picture(1)).unwrap();
    std::fs::write(config.join("start-half.tmp"), b"half").unwrap();
    assert_eq!(
        std::fs::read(s.picture_file("start").unwrap()).unwrap(),
        png(1, 8, 6)
    );
    s.set_picture("start", &picture(2)).unwrap();
    assert_eq!(files(&config).len(), 1);
}

#[test]
fn a_copied_universe_keeps_its_pictures() {
    let tmp = tempfile::tempdir().unwrap();
    let u = Universe::create_in(tmp.path(), "Vael").unwrap();
    u.set_picture("universe", &picture(3)).unwrap();
    let copy = u.duplicate().unwrap();
    let file = copy.picture_file("universe").unwrap();
    assert!(file.starts_with(copy.info().path));
    assert_eq!(std::fs::read(file).unwrap(), png(3, 8, 6));
}

#[test]
fn the_start_page_and_the_universes_on_it_can_have_pictures() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = Session::new(tmp.path().join("config").join("recent.json"));
    // Nothing exists yet, not even the app's own folder.
    assert!(s.pictures().unwrap().is_empty());
    s.set_picture("start", &picture(1)).unwrap();
    s.set_picture("start", &picture(2)).unwrap();
    assert_eq!(files(&tmp.path().join("config")).len(), 1, "replaced");
    assert_eq!(
        std::fs::read(s.picture_file("start").unwrap()).unwrap(),
        png(2, 8, 6)
    );

    let vael = s.create(tmp.path(), "Vael", None, &NoopSink).unwrap().path;
    s.set_picture("universe", &picture(3)).unwrap();
    let inside = s.pictures().unwrap();
    s.close(&NoopSink);
    let card = format!("dir:{vael}");
    assert_eq!(s.pictures().unwrap()[&card], inside["universe"]);
    s.set_picture(&card, &picture(4)).unwrap();
    assert_eq!(
        std::fs::read(s.picture_file(&card).unwrap()).unwrap(),
        png(4, 8, 6)
    );
    assert_ne!(s.pictures().unwrap()[&card], inside["universe"]);
    s.clear_picture(&card).unwrap();
    s.clear_picture("start").unwrap();
    assert!(s.pictures().unwrap().is_empty());
    assert!(matches!(
        s.set_picture("universe", &picture(1)),
        Err(CoreError::NoUniverseOpen)
    ));
}

#[test]
fn a_background_is_a_picture_of_its_own() {
    let (_tmp, u, place, salt) = universe();
    let (of_place, of_salt) = (format!("background:{place}"), format!("background:{salt}"));
    u.set_picture(&salt, &picture(1)).unwrap();
    u.set_picture(&of_salt, &picture(2)).unwrap();
    u.set_picture(&of_place, &picture(3)).unwrap();
    u.set_picture("background:universe", &picture(4)).unwrap();
    assert_eq!(u.pictures().unwrap().len(), 4);
    for (owner, shade) in [(&salt, 1), (&of_salt, 2), (&of_place, 3)] {
        let file = u.picture_file(owner).unwrap();
        assert_eq!(std::fs::read(file).unwrap(), png(shade, 8, 6));
    }
    // One used only as a background is used.
    assert_eq!(u.unused_files().unwrap().count, 0);
    u.clear_picture(&of_salt).unwrap();
    let unused = u.unused_files().unwrap().files;
    assert_eq!(unused.len(), 1);
    assert_eq!(unused[0].last_used_in.as_deref(), Some("Saltmarch"));
    assert!(u.picture_file(&salt).is_ok());

    // The page picture as background, without a second copy.
    let sha = &u.pictures().unwrap()[&salt].clone().unwrap();
    u.use_as_picture(&of_salt, Some(sha)).unwrap();
    u.use_as_picture(&of_place, Some(sha)).unwrap();
    assert_eq!(u.pictures().unwrap()[&of_place].as_ref(), Some(sha));
    assert_eq!(u.unused_files().unwrap().count, 2);

    for owner in [
        "background",
        "background:",
        "background:start",
        "background:entry:nope",
        "background:type:nope",
        &format!("background:{of_salt}"),
    ] {
        let refused = u.set_picture(owner, &picture(5));
        assert!(matches!(refused, Err(CoreError::NotFound(_))), "{owner}");
        let refused = u.use_as_picture(owner, Some(sha));
        assert!(matches!(refused, Err(CoreError::NotFound(_))), "{owner}");
    }
}

#[test]
fn a_background_can_be_the_drawn_map_and_hides_no_unused_file() {
    let (_tmp, u, place, salt) = universe();
    let of_salt = format!("background:{salt}");
    u.set_picture(&of_salt, &picture(1)).unwrap();
    u.use_as_picture(&of_salt, None).unwrap();
    assert_eq!(u.pictures().unwrap()[&of_salt], None);
    assert!(u.picture_file(&of_salt).is_err());
    let unused = u.unused_files().unwrap().files;
    assert_eq!(unused.len(), 1);
    assert_eq!(unused[0].last_used_in.as_deref(), Some("Saltmarch"));
    u.delete_unused_files(&[unused[0].file.clone()]).unwrap();
    assert_eq!(u.unused_files().unwrap().count, 0);
    u.set_picture(&of_salt, &picture(2)).unwrap();
    u.use_as_picture(&of_salt, None).unwrap();
    u.clear_picture(&of_salt).unwrap();
    assert!(u.pictures().unwrap().is_empty());
    for owner in [&place, &salt, "universe"] {
        let refused = u.use_as_picture(owner, None);
        assert!(matches!(refused, Err(CoreError::Refused(_))), "{owner}");
    }
}

#[test]
fn a_position_and_size_is_checked_kept_and_read_even_if_damaged() {
    let (_tmp, u, place, salt) = universe();
    u.set_picture(&salt, &picture(1)).unwrap();
    u.set_picture(&place, &picture(2)).unwrap();
    assert!(u.framings().unwrap().is_empty());
    let sha = u.pictures().unwrap()[&salt].clone().unwrap();
    let at = |header| Framing {
        header: Some(header),
        ..Framing::default()
    };
    // Smaller than its frame, flush right.
    u.set_framing(&salt, &sha, &at([1.0, 0.0, 0.2])).unwrap();
    assert_eq!(
        u.framings().unwrap(),
        [(salt.clone(), at([1.0, 0.0, 0.2]))].into()
    );
    for bad in [
        [-0.1, 0.0, 1.0],
        [0.0, 1.1, 1.0],
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 4.1],
        [f64::NAN, 0.0, 1.0],
    ] {
        assert!(u.set_framing(&salt, &sha, &at(bad)).is_err(), "{bad:?}");
    }
    // Not the picture the author saw; and the drawn map has no position.
    assert!(u.set_framing(&place, &sha, &at([0.5; 3])).is_err());
    assert!(u.set_framing("entry:nope", &sha, &at([0.5; 3])).is_err());
    assert_eq!(u.framings().unwrap().len(), 1);
    let dir = PathBuf::from(u.info().path);
    let conn = rusqlite::Connection::open(dir.join("universe.sqlite")).unwrap();
    for damaged in [
        "[]",
        r#"{"header": [9, 0, 1]}"#,
        r#"{"hat": [0, 0, 1]}"#,
        r#"{"all": 3}"#,
    ] {
        conn.execute("UPDATE picture SET framing = ?1", [damaged])
            .unwrap();
        assert_eq!(
            u.framings().unwrap()[&salt],
            Framing::default(),
            "{damaged}"
        );
    }
}

#[test]
fn the_start_page_and_universes_that_are_not_open_keep_positions_too() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = Session::new(tmp.path().join("config").join("recent.json"));
    let made = s.create(tmp.path(), "Vael", None, &NoopSink).unwrap();
    s.close(&NoopSink);
    let dir = format!("dir:{}", made.path);
    let framing = Framing {
        all: Some([0.25, 0.75, 1.5]),
        ..Framing::default()
    };
    for owner in ["start", &dir] {
        s.set_picture(owner, &picture(1)).unwrap();
        let sha = s.pictures().unwrap()[owner].clone().unwrap();
        s.set_framing(owner, &sha, &framing).unwrap();
        assert_eq!(s.framings().unwrap()[owner], framing);
        assert!(s.set_framing(owner, "other", &framing).is_err());
        s.set_picture(owner, &picture(2)).unwrap();
        assert!(!s.framings().unwrap().contains_key(owner), "{owner}");
    }
}

#[test]
fn deleting_a_type_or_entry_takes_its_background_with_it() {
    let (_tmp, u, place, salt) = universe();
    for owner in [&place, &salt] {
        u.set_picture(&format!("background:{owner}"), &picture(1))
            .unwrap();
    }
    let id = salt.strip_prefix("entry:").unwrap();
    u.archive_entry(id).unwrap();
    assert!(u.delete_entry(id).unwrap().deleted);
    assert_eq!(u.pictures().unwrap().len(), 1);
    u.delete_type(place.strip_prefix("type:").unwrap()).unwrap();
    assert!(u.pictures().unwrap().is_empty());
    let unused = u.unused_files().unwrap().files;
    assert_eq!(unused[0].last_used_in.as_deref(), Some("Places"));
}

#[test]
fn another_picture_starts_without_the_position_of_the_last() {
    let (tmp, u, _, salt) = universe();
    let conn = rusqlite::Connection::open(tmp.path().join("universe.sqlite")).unwrap();
    let framing = || -> String {
        conn.query_row("SELECT framing FROM picture", [], |r| r.get(0))
            .unwrap()
    };
    u.set_picture(&salt, &picture(1)).unwrap();
    conn.execute("UPDATE picture SET framing = '{\"all\":[0,0,2]}'", [])
        .unwrap();
    u.set_picture(&salt, &picture(1)).unwrap();
    assert_eq!(framing(), "{\"all\":[0,0,2]}", "the same picture");
    u.set_picture(&salt, &picture(2)).unwrap();
    assert_eq!(framing(), "{}");
}

/// Prints how long storing large pictures takes and how large they become: run it with
/// `cargo test --release -p sws-core --test pictures -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, not a check"]
fn how_long_large_pictures_take() {
    let (_tmp, u, place, _) = universe();
    for (what, width, height) in [
        ("24 megapixels", 6000, 4000),
        ("wide", 16_000, 2000),
        ("the largest", 16_000, 8000),
    ] {
        // Soft shapes, fine lines and a little grain, as in a photo.
        let photo = RgbImage::from_fn(width, height, |x, y| {
            let (fx, fy) = (x as f32 / 90.0, y as f32 / 70.0);
            let soft = 110.0 + 70.0 * (fx * 0.31 + fy.sin()).sin() * (fy * 0.17).cos();
            let line = if (x + 2 * y) % 97 < 2 { 60.0 } else { 0.0 };
            let grain = (x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263)) >> 13;
            let v = soft + line + (grain.wrapping_mul(1_274_126_177) >> 29) as f32;
            image::Rgb([v as u8, (v * 0.8) as u8, (v * 0.6 + 40.0) as u8])
        });
        let photo = encode(photo.into(), ImageFormat::Jpeg);
        let began = std::time::Instant::now();
        let read = Picture::read("photo.jpg", &photo).unwrap();
        let took = began.elapsed();
        u.set_picture(&place, &read).unwrap();
        let kept = u.picture_file(&place).unwrap().metadata().unwrap().len();
        let given = photo.len() / 1024;
        println!(
            "{what}: {width} x {height}, {given} KB, stored in {took:.2?} as {} KB",
            kept / 1024
        );
    }
}
