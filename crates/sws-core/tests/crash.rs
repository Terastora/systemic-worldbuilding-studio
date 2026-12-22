//! Autosave survives a crash (#9): a child process saves edits in a loop and is killed mid-run; every
//! save it reported as finished must be there afterwards, and the database must be intact.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

use rusqlite::Connection;
use sws_core::{EntryPatch, Universe};

const CHILD: &str = "SWS_CRASH_CHILD_DIR";

/// Runs only as the child of `killing_the_process_mid_edit_loses_no_finished_save`.
#[test]
fn child_writer() {
    let Ok(dir) = std::env::var(CHILD) else {
        return;
    };
    let u = Universe::open(std::path::Path::new(&dir)).unwrap();
    let ty = u.create_type("Characters", None).unwrap();
    let e = u.create_entry(&ty.id, "canon", "Ilse").unwrap();
    println!("ENTRY {}", e.id);
    let mut n = 0u64;
    loop {
        n += 1;
        u.update_entry(
            "canon",
            &e.id,
            &EntryPatch {
                body_md: Some(format!("draft {n}")),
                ..Default::default()
            },
        )
        .unwrap();
        // Printed only after the save returned: the parent counts this one as finished.
        println!("ACK {n}");
    }
}

#[test]
fn killing_the_process_mid_edit_loses_no_finished_save() {
    let tmp = tempfile::tempdir().unwrap();
    drop(Universe::create(tmp.path(), "Crash").unwrap());
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_writer", "--nocapture", "--test-threads=1"])
        .env(CHILD, tmp.path())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut entry = String::new();
    let mut acked = 0u64;
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let line = line.unwrap();
        // The test runner may print "test child_writer ... " on the same line first.
        if let Some((_, id)) = line.split_once("ENTRY ") {
            entry = id.to_string();
        } else if let Some((_, n)) = line.split_once("ACK ") {
            acked = n.parse().unwrap();
            if acked >= 300 {
                child.kill().unwrap();
                break;
            }
        }
    }
    child.wait().unwrap();
    assert!(acked >= 300, "the child stopped early");

    let check: String = Connection::open(tmp.path().join("universe.sqlite"))
        .unwrap()
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap();
    assert_eq!(check, "ok");
    let u = Universe::open(tmp.path()).unwrap();
    let body = u.entry("canon", &entry).unwrap().unwrap().body_md;
    let saved: u64 = body.strip_prefix("draft ").unwrap().parse().unwrap();
    assert!(
        saved >= acked,
        "save {acked} was reported finished but only {saved} is stored"
    );
}
