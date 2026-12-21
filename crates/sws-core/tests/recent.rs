//! Issue #7: the recent-universes list (paths and times only; never universe data).

use sws_core::{RecentList, Universe};

#[test]
fn recent_list_round_trips_and_orders_newest_first() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("config").join("recent.json");
    let mut list = RecentList::load(&file).unwrap();
    assert!(list.entries().is_empty(), "a missing file is an empty list");
    list.touch("F:/Worlds/Vael", "2026-12-22T10:00:00Z");
    list.touch("F:/Worlds/Ash", "2026-12-22T11:00:00Z");
    list.touch("F:/Worlds/Vael", "2026-12-22T12:00:00Z");
    list.save(&file).unwrap();
    let list = RecentList::load(&file).unwrap();
    let paths: Vec<&str> = list.entries().iter().map(|e| e.path.as_str()).collect();
    assert_eq!(paths, ["F:/Worlds/Vael", "F:/Worlds/Ash"]);
    assert_eq!(list.entries()[0].last_opened, "2026-12-22T12:00:00Z");
}

#[test]
fn forget_removes_only_the_list_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let u = Universe::create_in(tmp.path(), "Vael").unwrap();
    let path = u.info().path;
    let mut list = RecentList::default();
    list.touch(&path, "2026-12-22T10:00:00Z");
    list.forget(&path);
    assert!(list.entries().is_empty());
    assert!(std::path::Path::new(&path).join("universe.sqlite").exists());
}

#[test]
fn summaries_flag_archived_and_unavailable_universes() {
    let tmp = tempfile::tempdir().unwrap();
    let live = Universe::create_in(tmp.path(), "Live").unwrap().info();
    let mut old = Universe::create_in(tmp.path(), "Old").unwrap();
    old.set_archived(true).unwrap();
    let old = old.info();
    let mut list = RecentList::default();
    list.touch(&live.path, "2026-12-22T10:00:00Z");
    list.touch(&old.path, "2026-12-22T11:00:00Z");
    list.touch(
        &tmp.path().join("Gone").display().to_string(),
        "2026-12-22T12:00:00Z",
    );

    let visible = list.summaries(false);
    let names: Vec<Option<&str>> = visible
        .iter()
        .map(|s| s.info.as_ref().map(|i| i.name.as_str()))
        .collect();
    assert_eq!(
        names,
        [None, Some("Live")],
        "archived hidden; unavailable still listed"
    );
    assert!(visible[0].problem.is_some());
    assert_eq!(list.summaries(true).len(), 3);
}

#[test]
fn a_damaged_list_file_is_reported_not_silently_replaced() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("recent.json");
    std::fs::write(&file, "{ not json").unwrap();
    assert!(RecentList::load(&file).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ not json");
}
