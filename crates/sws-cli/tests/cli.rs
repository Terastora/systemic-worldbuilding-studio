use std::path::Path;

use assert_cmd::Command;
use serde_json::Value;

/// Runs `sws` in `dir`; what it printed as JSON (null if nothing), its errors and its exit code.
fn sws(dir: &Path, args: &[&str]) -> (Value, String, i32) {
    let out = Command::cargo_bin("sws")
        .unwrap()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let json = match stdout.is_empty() {
        true => Value::Null,
        false => serde_json::from_str(&stdout).expect("stdout is JSON"),
    };
    let stderr = String::from_utf8(out.stderr).unwrap();
    (json, stderr, out.status.code().unwrap())
}

fn ok(dir: &Path, args: &[&str]) -> Value {
    let (json, stderr, code) = sws(dir, args);
    assert_eq!(code, 0, "{args:?}: {stderr}");
    json
}

/// A folder with the universe "Vael" in it.
fn vael() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    ok(tmp.path(), &["init", "Vael", "--name", "Vael"]);
    tmp
}

fn db(dir: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(dir.join("universe.sqlite")).unwrap()
}

/// As the first build wrote it.
fn old_world(dir: &Path) {
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    db(dir)
        .execute_batch(&format!(
            "{} INSERT INTO universe_meta(key, value) VALUES ('id', 'old'), ('name', 'Old World'),
               ('schema_version', '1'), ('created_at', '2026-12-21T00:00:00Z');",
            include_str!("../../sws-core/migrations/0001_init.sql")
        ))
        .unwrap();
}

#[test]
fn init_then_info() {
    let tmp = tempfile::tempdir().unwrap();
    let made = ok(
        tmp.path(),
        &["init", "my universe", "--name", "Test Universe"],
    );
    assert_eq!(made["name"], "Test Universe");
    assert_eq!(ok(tmp.path(), &["info", "my universe"]), made);
}

#[test]
fn info_on_empty_dir_fails() {
    let tmp = tempfile::tempdir().unwrap();
    let (json, stderr, code) = sws(tmp.path(), &["info", "."]);
    assert_eq!((json, code), (Value::Null, 1));
    assert!(stderr.contains("not a universe"), "stderr: {stderr}");
}

#[test]
fn info_never_upgrades() {
    let tmp = tempfile::tempdir().unwrap();
    old_world(tmp.path());
    assert_eq!(ok(tmp.path(), &["info", "."])["schema_version"], 1);
    assert_eq!(ok(tmp.path(), &["info", "."])["schema_version"], 1);
}

#[test]
fn validate_reports_and_fails_only_on_damage() {
    let tmp = vael();
    let found = ok(tmp.path(), &["validate", "Vael"]);
    assert_eq!(found["damage"], serde_json::json!([]));
    db(&tmp.path().join("Vael"))
        .execute_batch(
            "PRAGMA foreign_keys = OFF; INSERT INTO entity(id, type_id) VALUES ('lost', 'none');",
        )
        .unwrap();
    let damage = |found: &Value| found["damage"].as_array().unwrap().len();
    let (found, _, code) = sws(tmp.path(), &["validate", "Vael"]);
    assert_eq!((damage(&found), code), (2, 1), "{found}");
    let (trial, _, code) = sws(tmp.path(), &["migrate", "Vael", "--dry-run"]);
    assert_eq!((damage(&trial["after"]), code), (2, 1), "{trial}");
}

#[test]
fn backup_then_restore() {
    let tmp = vael();
    let id = ok(tmp.path(), &["info", "Vael"])["id"].clone();
    // Beside the universe, from a path that names no parent folder.
    let made = ok(tmp.path(), &["backup", "Vael"]);
    let file = Path::new(made["path"].as_str().unwrap()).to_owned();
    assert!(file.starts_with(tmp.path().join("Vael").join("backups")));
    let relative = file.strip_prefix(tmp.path()).unwrap().to_str().unwrap();
    let back = ok(tmp.path(), &["restore", relative]);
    assert_eq!(back["id"], id);
    assert!(tmp.path().join("Vael (restored)/universe.sqlite").is_file());
    // Elsewhere, both ways.
    let made = ok(tmp.path(), &["backup", "--to", "safe", "Vael"]);
    let file = made["path"].as_str().unwrap();
    assert!(Path::new(file).starts_with(tmp.path().join("safe")));
    let (_, stderr, code) = sws(tmp.path(), &["restore", file]);
    assert_eq!(code, 1, "it can't know where to put this one");
    assert!(stderr.contains("choose the folder"), "{stderr}");
    ok(tmp.path(), &["restore", file, "--to", "new"]);
    assert!(tmp.path().join("new/Vael/universe.sqlite").is_file());
}

#[test]
fn export_leaves_the_history_out_unless_asked() {
    let tmp = vael();
    let read = |args: &[&str]| -> Value {
        let made = ok(tmp.path(), args);
        let file = Path::new(made["path"].as_str().unwrap()).join("universe.json");
        serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
    };
    let plain = read(&["export", "Vael"]);
    assert_eq!(plain["universe"]["name"], "Vael");
    assert!(plain.get("revisions").is_none());
    let full = read(&["export", "Vael", "--history", "--to", "out"]);
    assert!(!full["revisions"].as_array().unwrap().is_empty());
    assert!(tmp.path().join("out").is_dir());
}

#[test]
fn migrate_tries_on_a_copy_then_upgrades_with_a_backup() {
    let tmp = tempfile::tempdir().unwrap();
    old_world(tmp.path());
    let (_, stderr, code) = sws(tmp.path(), &["validate", "."]);
    assert!(code == 1 && stderr.contains("sws migrate"), "{stderr}");
    let trial = ok(tmp.path(), &["migrate", ".", "--dry-run"]);
    assert_eq!(trial["from"], 1);
    assert_eq!(trial["after"]["damage"], serde_json::json!([]));
    assert_eq!(ok(tmp.path(), &["info", "."])["schema_version"], 1);
    assert!(!tmp.path().join("backups").exists());
    let done = ok(tmp.path(), &["migrate", "."]);
    assert_eq!(done["schema_version"], trial["to"]);
    assert_eq!(
        std::fs::read_dir(tmp.path().join("backups"))
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn what_is_not_understood_does_nothing() {
    let tmp = vael();
    for args in [
        &[][..],
        &["backup"],
        &["burn", "Vael"],
        &["init", "New"],
        &["backup", "Vael", "--to"],
        &["backup", "Vael", "--to", "a", "--to", "b"],
        &["export", "Vael", "--to", "--history"],
        &["backup", "Vael", "Other"],
        &["backup", "Vael", "--history"],
        &["migrate", "Vael", "--dryrun"],
        &["validate", "Vael", "--to", "x"],
    ] {
        let (json, stderr, code) = sws(tmp.path(), args);
        assert_eq!((json, code), (Value::Null, 2), "{args:?}");
        assert!(stderr.starts_with("usage:"), "{args:?}: {stderr}");
    }
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
    assert!(!tmp.path().join("Vael/backups").exists());
}

#[test]
fn a_dry_run_leaves_nothing_in_the_temporary_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let (good, bad) = (tmp.path().join("good"), tmp.path().join("bad"));
    old_world(&good);
    old_world(&bad);
    db(&bad).execute_batch("CREATE TABLE entity(id)").unwrap(); // the upgrade makes this table
    let temp = tmp.path().join("temp");
    std::fs::create_dir(&temp).unwrap();
    for (dir, expected) in [(&good, 0), (&bad, 1)] {
        let out = Command::cargo_bin("sws")
            .unwrap()
            .envs(["TEMP", "TMP", "TMPDIR"].map(|k| (k, &temp)))
            .arg("migrate")
            .arg(dir)
            .arg("--dry-run")
            .output()
            .unwrap();
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.code(), Some(expected), "{stderr}");
        assert!(stderr.lines().count() <= 1, "{stderr}");
        assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 0);
    }
}

#[test]
fn help_works_after_a_command_and_a_closed_pipe_is_no_failure() {
    let tmp = vael();
    let mut help = Command::cargo_bin("sws").unwrap();
    let out = help.args(["backup", "--help"]).assert().success();
    assert!(out.get_output().stdout.starts_with(b"usage:"));
    let mut child = std::process::Command::new(assert_cmd::cargo::cargo_bin("sws"))
        .args(["info", "Vael"])
        .current_dir(tmp.path())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    assert_eq!(child.wait().unwrap().code(), Some(0));
}

#[test]
fn migrate_is_refused_while_the_universe_is_open_elsewhere() {
    let tmp = vael();
    let conn = db(&tmp.path().join("Vael"));
    conn.execute(
        "UPDATE universe_meta SET value = '13' WHERE key = 'schema_version'",
        [],
    )
    .unwrap();
    let (_, stderr, code) = sws(tmp.path(), &["migrate", "Vael"]);
    assert_eq!(code, 1);
    assert!(
        stderr.contains("open in another window or program"),
        "{stderr}"
    );
    assert!(!tmp.path().join("Vael/backups").exists());
}
