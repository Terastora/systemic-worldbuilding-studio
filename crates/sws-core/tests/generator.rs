//! Issue #17: the benchmark's universe is the same every time and as large as asked for.

#[path = "common/generator.rs"]
mod generator;

use generator::{Size, generate};

#[test]
fn the_same_size_gives_the_same_universe_and_it_is_sound() {
    let exported = || {
        let tmp = tempfile::tempdir().unwrap();
        drop(generate(tmp.path(), Size::of(200)));
        assert_eq!(
            sws_core::validate(tmp.path()).unwrap().damage,
            Vec::<String>::new()
        );
        let export = sws_core::export(tmp.path(), None, false).unwrap();
        std::fs::read_to_string(std::path::Path::new(&export.path).join("universe.json")).unwrap()
    };
    let (one, two) = (exported(), exported());
    assert!(one == two, "two universes of the same size differ");
    let json: serde_json::Value = serde_json::from_str(&one).unwrap();
    let count = |list: &str, timeline: &str| {
        let rows = json[list].as_array().unwrap().iter();
        rows.filter(|r| r["timeline_id"] == timeline).count()
    };
    assert_eq!(json["entities"].as_array().unwrap().len(), 200);
    assert_eq!(
        (
            count("entity_versions", "canon"),
            count("entity_versions", "alt")
        ),
        (200, 20)
    );
    assert_eq!(
        (
            count("relationships", "canon"),
            count("relationships", "alt")
        ),
        (2000, 40)
    );
    assert_eq!(count("assertions", "canon"), 1000);
}
