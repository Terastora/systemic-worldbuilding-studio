//! Issue #22: saved views of the chart of ties. A view is what to follow, not a place, and it is data.

use std::path::{Path, PathBuf};

use rusqlite::Connection;
use sws_core::{
    CoreError, GraphPreset, GraphQuery, RelationshipType, Universe, export, import, validate,
};

fn universe() -> (tempfile::TempDir, Universe) {
    let tmp = tempfile::tempdir().unwrap();
    let u = Universe::create_in(tmp.path(), "First").unwrap();
    (tmp, u)
}
fn dir(u: &Universe) -> PathBuf {
    u.info().path.into()
}
fn db(u: &Universe) -> Connection {
    Connection::open(dir(u).join("universe.sqlite")).unwrap()
}
fn view(name: &str, kinds: Option<&[&str]>) -> GraphPreset {
    GraphPreset {
        id: String::new(),
        name: name.into(),
        depth: 3,
        kinds: kinds.map(|k| k.iter().map(|k| k.to_string()).collect()),
        archived: true,
        unsure: false,
        broken: false,
    }
}
fn kind(u: &Universe, name: &str) -> String {
    let kind = RelationshipType {
        name: name.into(),
        forward_label: "parent of".into(),
        inverse_label: "child of".into(),
        directed: true,
        ..Default::default()
    };
    u.save_relationship_type(&kind).unwrap().id
}

#[test]
fn a_view_is_saved_renamed_replaced_deleted_and_brought_back() {
    let (_tmp, u) = universe();
    assert_eq!(u.graph_presets().unwrap(), []);
    let blood = u.save_graph_preset(&view("  Bloodlines ", None)).unwrap();
    assert_eq!(blood.name, "Bloodlines");
    let held = u
        .save_graph_preset(&view("a first one", Some(&["x"])))
        .unwrap();
    assert_eq!(u.graph_presets().unwrap(), [held.clone(), blood.clone()]);

    let mut other = blood.clone();
    (other.name, other.depth, other.kinds) = ("bloodLINES".into(), 1, Some(vec![]));
    assert_eq!(u.save_graph_preset(&other).unwrap(), other);
    u.delete_graph_preset(&held.id).unwrap();
    assert_eq!(u.graph_presets().unwrap(), [other.clone()]);
    assert!(matches!(
        u.delete_graph_preset(&held.id),
        Err(CoreError::NotFound(_))
    ));
    // Writing to one that is gone must not bring it back; Undo makes it anew.
    assert!(matches!(
        u.save_graph_preset(&held),
        Err(CoreError::NotFound(_))
    ));
    assert_eq!(u.graph_presets().unwrap(), [other.clone()]);
    let anew = GraphPreset {
        id: String::new(),
        ..held
    };
    let held = u.save_graph_preset(&anew).unwrap();
    assert_eq!(u.graph_presets().unwrap(), [held, other]);
    let ops: Vec<String> = db(&u)
        .prepare("SELECT op FROM revision WHERE record_kind = 'saved_query' ORDER BY seq")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(ops, ["insert", "insert", "update", "delete", "insert"]);
}

#[test]
fn a_view_without_a_name_with_a_name_in_use_or_an_odd_depth_is_refused() {
    let (_tmp, u) = universe();
    u.save_graph_preset(&view("Ärger", None)).unwrap();
    let long = "é".repeat(101);
    for (name, depth) in [
        ("  ", 2),
        ("ärger", 2),
        (&long, 2),
        ("Two\nlines", 2),
        ("New", 0),
        ("New", 5),
    ] {
        let refused = u.save_graph_preset(&GraphPreset {
            depth,
            ..view(name, None)
        });
        assert!(
            matches!(refused, Err(CoreError::Refused(_))),
            "{name} {depth}"
        );
    }
    assert_eq!(u.graph_presets().unwrap().len(), 1);
    u.save_graph_preset(&view(&"é".repeat(100), None)).unwrap();
}

/// What the app refuses to save, it must not take from a file or call whole.
#[test]
fn a_name_the_app_would_refuse_is_named_and_not_imported() {
    let long = "x".repeat(101);
    for (name, why) in [
        ("GOOD", "two saved views are called \"GOOD\""),
        ("\u{a0}", "needs a name"),
        (&long, "100 characters at most"),
        ("a\tb", "line breaks or other control characters"),
    ] {
        let (tmp, u) = universe();
        u.save_graph_preset(&view("Good", None)).unwrap();
        let other = u.save_graph_preset(&view("Other", None)).unwrap();
        db(&u)
            .execute(
                "UPDATE saved_query SET name = ?1 WHERE id = ?2",
                [name, &other.id],
            )
            .unwrap();
        let damage = validate(&dir(&u)).unwrap().damage;
        assert_eq!(damage.len(), 1, "{damage:?}");
        assert!(damage[0].contains(why), "{damage:?}");
        let made = export(&dir(&u), None, false).unwrap();
        let error = import(Path::new(&made.path), &tmp.path().join("new")).unwrap_err();
        assert!(error.to_string().contains(why), "{error}");
        // The author gets out of it by renaming.
        u.save_graph_preset(&other).unwrap();
        assert_eq!(validate(&dir(&u)).unwrap().damage, Vec::<String>::new());
    }
}

/// Later versions keep other kinds of views in the same table; this one can only delete them.
#[test]
fn a_view_of_an_unknown_kind_is_listed_as_broken() {
    let (_tmp, u) = universe();
    let other = u.save_graph_preset(&view("Other", None)).unwrap();
    db(&u)
        .execute("UPDATE saved_query SET kind = 'list'", [])
        .unwrap();
    assert!(u.graph_presets().unwrap()[0].broken);
    assert!(u.save_graph_preset(&other).is_err());
    assert_eq!(validate(&dir(&u)).unwrap().damage.len(), 1);
    u.delete_graph_preset(&other.id).unwrap();
    assert_eq!(u.graph_presets().unwrap(), []);
}

#[test]
fn a_kind_that_is_gone_stays_in_the_view_and_matches_nothing() {
    let (tmp, u) = universe();
    let person = u.create_type("Person", None).unwrap().id;
    let [a, b] = ["A", "B"].map(|n| u.create_entry(&person, "canon", n).unwrap().id);
    let (stays, goes) = (kind(&u, "Parentage"), kind(&u, "Oath"));
    u.add_relationship("canon", &a, &stays, false, &b).unwrap();
    let saved = u.save_graph_preset(&view("Oaths", Some(&[&goes]))).unwrap();
    u.delete_relationship_type(&goes).unwrap();
    assert_eq!(u.graph_presets().unwrap(), std::slice::from_ref(&saved));
    let nodes = |u: &Universe| {
        let p = u.graph_presets().unwrap().remove(0);
        let query = GraphQuery {
            centre: a.clone(),
            depth: p.depth,
            kinds: p.kinds,
            archived: p.archived,
            unsure: p.unsure,
        };
        u.neighbourhood("canon", &query).unwrap().nodes.len()
    };
    assert_eq!(nodes(&u), 1);
    // The same after closing it, and in an export that is read back.
    let made = export(&dir(&u), None, false).unwrap();
    let path = dir(&u);
    drop(u);
    assert_eq!(validate(&path).unwrap().damage, Vec::<String>::new());
    assert_eq!(nodes(&Universe::open(&path).unwrap()), 1);
    let again = import(Path::new(&made.path), &tmp.path().join("new")).unwrap();
    let again = Universe::open(Path::new(&again.path)).unwrap();
    assert_eq!(nodes(&again), 1);
    assert_eq!(again.graph_presets().unwrap(), [saved]);
}

#[test]
fn a_template_and_a_duplicate_carry_the_views() {
    let (tmp, u) = universe();
    let k = kind(&u, "Parentage");
    let saved = u
        .save_graph_preset(&view("Bloodlines", Some(&[&k])))
        .unwrap();
    let second = Universe::create_in_from(tmp.path(), "Second", &dir(&u)).unwrap();
    assert_eq!(
        second.graph_presets().unwrap(),
        std::slice::from_ref(&saved)
    );
    assert_eq!(second.relationship_types().unwrap()[0].id, k);
    assert_eq!(u.duplicate().unwrap().graph_presets().unwrap(), [saved]);
}

/// Not saying which kinds must never read as all of them.
#[test]
fn a_view_that_cannot_be_read_is_named_and_the_others_stay() {
    let (tmp, u) = universe();
    let good = u.save_graph_preset(&view("Good", None)).unwrap();
    u.save_graph_preset(&view("Bad", None)).unwrap();
    let whole = r#"{"depth":3,"kinds":null,"archived":true,"unsure":false}"#;
    for body in [
        r#"{"depth":3,"archived":true,"unsure":false}"#,
        r#"{"depth":9,"kinds":null,"archived":true,"unsure":false}"#,
        r#"{"depth":3,"kinds":null,"archived":true,"unsure":false,"dates":1}"#,
        "[]",
    ] {
        db(&u)
            .execute(
                "UPDATE saved_query SET body = ?1 WHERE name = 'Bad'",
                [body],
            )
            .unwrap();
        let listed = u.graph_presets().unwrap();
        assert_eq!(listed[1], good, "{body}");
        assert_eq!((&*listed[0].name, listed[0].broken), ("Bad", true));
        assert_eq!(listed[0].kinds, Some(vec![]), "never all of them");
        let damage = validate(&dir(&u)).unwrap().damage;
        assert_eq!(damage, ["the saved view \"Bad\" can't be read"], "{body}");
        let made = export(&dir(&u), None, false).unwrap();
        let error = import(Path::new(&made.path), &tmp.path().join("new")).unwrap_err();
        assert!(error.to_string().contains("saved view \"Bad\""), "{error}");
    }
    db(&u)
        .execute(
            "UPDATE saved_query SET body = ?1 WHERE name = 'Bad'",
            [whole],
        )
        .unwrap();
    assert!(!u.graph_presets().unwrap()[0].broken);
    db(&u)
        .execute("UPDATE saved_query SET body = '[]' WHERE name = 'Bad'", [])
        .unwrap();
    let bad = u.graph_presets().unwrap().remove(0);
    u.delete_graph_preset(&bad.id).unwrap();
    assert_eq!(validate(&dir(&u)).unwrap().damage, Vec::<String>::new());
}
