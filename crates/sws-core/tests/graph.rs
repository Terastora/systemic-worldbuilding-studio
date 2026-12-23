//! Issue #22: the ties around an entry, step by step, as the chart of ties draws them.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;
use rusqlite::Connection;
use serde_json::json;
use sws_core::{
    CoreError, FieldDef, Graph, GraphQuery, RelationshipPatch, RelationshipType, Universe, Wording,
    Words, WordsByField,
};

struct World {
    u: Universe,
    person: String,
    parent: String,
    holds: String,
    /// Last, because Windows deletes no folder with an open database in it.
    tmp: tempfile::TempDir,
}

/// "alt" leaves canon in year 100.
fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let u = Universe::create(tmp.path(), "T").unwrap();
    let person = u.create_type("Person", None).unwrap().id;
    let kind = |name: &str, forward: &str, inverse: &str| {
        let kind = RelationshipType {
            name: name.into(),
            forward_label: forward.into(),
            inverse_label: inverse.into(),
            directed: true,
            ..Default::default()
        };
        u.save_relationship_type(&kind).unwrap().id
    };
    let (parent, holds) = (
        kind("Parentage", "parent of", "child of"),
        kind("Holding", "holds", "held by"),
    );
    let w = World {
        u,
        person,
        parent,
        holds,
        tmp,
    };
    w.sql("INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('alt', 'Alt', 'alternate', 'canon', 36500 * 86400)");
    w
}

impl World {
    fn sql(&self, sql: &str) {
        let db = Connection::open(self.tmp.path().join("universe.sqlite")).unwrap();
        db.execute_batch(sql).unwrap();
    }
    fn entries<const N: usize>(&self, names: [&str; N]) -> [String; N] {
        names.map(|n| self.u.create_entry(&self.person, "canon", n).unwrap().id)
    }
    fn tie(&self, timeline: &str, a: &str, kind: &str, b: &str) -> String {
        let made = self.u.add_relationship(timeline, a, kind, false, b);
        made.unwrap().id
    }
    fn patch(&self, timeline: &str, entry: &str, id: &str, patch: serde_json::Value) {
        let patch: RelationshipPatch = serde_json::from_value(patch).unwrap();
        self.u
            .update_relationship(timeline, entry, id, &patch)
            .unwrap();
    }
    fn graph(&self, timeline: &str, query: &GraphQuery) -> Graph {
        self.u.neighbourhood(timeline, query).unwrap()
    }
}

fn around(centre: &str, depth: u8) -> GraphQuery {
    GraphQuery {
        centre: centre.into(),
        depth,
        kinds: None,
        archived: false,
        unsure: true,
    }
}
/// "name step", in the order they come.
fn steps(g: &Graph) -> Vec<String> {
    let nodes = g.nodes.iter();
    nodes.map(|n| format!("{} {}", n.name, n.step)).collect()
}
fn edges(g: &Graph) -> BTreeSet<&str> {
    g.edges.iter().map(|e| e.id.as_str()).collect()
}

#[test]
fn each_entry_comes_once_at_its_fewest_steps_with_the_tie_that_found_it() {
    let w = world();
    let [edda, aldric, osric, keep, far] =
        w.entries(["Edda", "Aldric", "Osric", "Orrenmark", "Far"]);
    let a = w.tie("canon", &aldric, &w.parent, &edda);
    let b = w.tie("canon", &osric, &w.parent, &aldric);
    let c = w.tie("canon", &edda, &w.holds, &keep);
    let d = w.tie("canon", &osric, &w.holds, &keep);
    let e = w.tie("canon", &far, &w.parent, &osric);
    let me = w.tie("canon", &edda, &w.holds, &edda);

    let one = w.graph("canon", &around(&edda, 1));
    // In the order of the kind's name, then the entry's.
    assert_eq!(steps(&one), ["Edda 0", "Orrenmark 1", "Aldric 1"]);
    assert_eq!(edges(&one), [&a, &c, &me].map(|s| s.as_str()).into());
    let more: Vec<u32> = one.nodes.iter().map(|n| n.more).collect();
    assert_eq!((more, one.cut), (vec![0, 1, 1], false));

    let two = w.graph("canon", &around(&edda, 2));
    assert_eq!(
        steps(&two),
        ["Edda 0", "Orrenmark 1", "Aldric 1", "Osric 2"]
    );
    let via: Vec<_> = two.nodes.iter().map(|n| n.via.clone()).collect();
    assert_eq!(via, [None, Some(c), Some(a), Some(d.clone())]);
    // The other tie among those shown is drawn too, though it found nobody.
    assert!(edges(&two).contains(b.as_str()));
    assert!(!edges(&two).contains(e.as_str()));
    assert_eq!(two, w.graph("canon", &around(&edda, 2)), "the same twice");
    assert_eq!(
        steps(&w.graph("canon", &around(&edda, 3))).last().unwrap(),
        "Far 3"
    );
}

#[test]
fn a_tie_reads_from_both_sides_with_what_was_typed() {
    let mut w = world();
    let sex = json!([{"id": "f-sex", "key": "sex", "label": "Sex", "kind": "enum",
        "options": [{"key": "f", "label": "Female"}]}]);
    let sex: Vec<FieldDef> = serde_json::from_value(sex).unwrap();
    w.u.apply_type_change(&w.person.clone(), &sex, 1).unwrap();
    let kinds = w.u.relationship_types().unwrap();
    let words = Words {
        forward: "mother of".into(),
        inverse: "daughter of".into(),
    };
    w.u.save_relationship_type(&RelationshipType {
        wording: Wording {
            by_field: Some(WordsByField {
                field: "f-sex".into(),
                words: BTreeMap::from([("f".into(), words)]),
            }),
            ..Default::default()
        },
        ..kinds.into_iter().find(|k| k.id == w.parent).unwrap()
    })
    .unwrap();
    let [edda, osric, maud] = w.entries(["Edda", "Osric", "Maud"]);
    w.sql(&format!(
        "UPDATE entity_version SET attributes = '{{\"sex\": \"f\"}}',
           dates_meta = '{{\"from\": {{\"entered\": \"year 1055\"}}}}' WHERE entity_id = '{edda}'"
    ));
    let child = w.tie("canon", &edda, &w.parent, &osric);
    w.patch(
        "canon",
        &edda,
        &child,
        json!({"from": "year 1077", "to": "year 1101 day 3"}),
    );
    let claim = w.tie("canon", &maud, &w.parent, &edda);
    w.sql(&format!(
        "UPDATE relationship SET perspective_id = '{osric}' WHERE lineage_id = '{claim}'"
    ));

    let g = w.graph("canon", &around(&osric, 2));
    let found = g.edges.iter().find(|e| e.id == child).unwrap();
    assert_eq!(
        [
            &found.phrase,
            &found.inverse_phrase,
            &found.from,
            &found.to,
            &found.kind
        ],
        [
            "mother of",
            "child of",
            "year 1077",
            "year 1101 day 3",
            w.parent.as_str()
        ]
    );
    assert_eq!((&found.source, &found.target), (&edda, &osric));
    let claimed = g.edges.iter().find(|e| e.id == claim).unwrap();
    assert_eq!(claimed.claimed_by.as_deref(), Some("Osric"));
    assert!(claimed.unsure && !found.unsure);
    assert_eq!(claimed.inverse_phrase, "daughter of");
    let node = g.nodes.iter().find(|n| n.id == edda).unwrap();
    assert_eq!(
        [&node.type_name, &node.type_id, &node.from, &node.to],
        ["Person", w.person.as_str(), "year 1055", ""]
    );
}

#[test]
fn a_kind_left_out_is_not_followed() {
    let w = world();
    let [a, b, c, d] = w.entries(["A", "B", "C", "D"]);
    w.tie("canon", &a, &w.parent, &b);
    w.tie("canon", &b, &w.holds, &c);
    w.tie("canon", &c, &w.parent, &d);
    let only = |kinds: Vec<String>| GraphQuery {
        kinds: Some(kinds),
        ..around(&a, 4)
    };
    assert_eq!(
        steps(&w.graph("canon", &only(vec![w.parent.clone()]))),
        ["A 0", "B 1"]
    );
    // None ticked is none, never all; one that no longer exists matches nothing.
    for kinds in [vec![], vec!["gone".to_string()]] {
        let g = w.graph("canon", &only(kinds));
        assert_eq!((steps(&g).len(), g.edges.len(), g.nodes[0].more), (1, 0, 0));
    }
}

#[test]
fn archived_entries_and_unsure_ties_are_left_out_unless_asked_for() {
    let w = world();
    let [a, b, c, d] = w.entries(["A", "B", "C", "D"]);
    w.tie("canon", &a, &w.parent, &b);
    w.tie("canon", &b, &w.parent, &c);
    let doubt = w.tie("canon", &a, &w.holds, &d);
    // Everything here is still a draft, the tie as much as its entries: that alone says nothing of the tie.
    let plain = GraphQuery {
        unsure: false,
        ..around(&a, 3)
    };
    assert_eq!(steps(&w.graph("canon", &plain)).len(), 4);
    w.patch("canon", &a, &doubt, json!({"canon_status": "disputed"}));
    assert_eq!(steps(&w.graph("canon", &plain)), ["A 0", "B 1", "C 2"]);
    let g = w.graph("canon", &around(&a, 3));
    let edge = g.edges.iter().find(|e| e.id == doubt).unwrap();
    assert!(edge.unsure && edge.canon_status == "disputed");

    w.u.archive_entry(&b).unwrap();
    let g = w.graph("canon", &plain);
    assert_eq!((steps(&g), g.nodes[0].more), (vec!["A 0".to_string()], 0));
    let shown = GraphQuery {
        archived: true,
        ..plain.clone()
    };
    let g = w.graph("canon", &shown);
    assert_eq!(steps(&g), ["A 0", "B 1", "C 2"]);
    assert!(g.nodes[1].archived);
    // The centre always shows.
    let centre = GraphQuery {
        centre: b.clone(),
        ..plain
    };
    assert_eq!(steps(&w.graph("canon", &centre)), ["B 0", "A 1", "C 1"]);
}

#[test]
fn only_a_draft_is_excused_by_an_entry_that_is_as_unfinished() {
    let w = world();
    let [a, b] = w.entries(["A", "B"]);
    let id = w.tie("canon", &a, &w.parent, &b);
    let of = |tie: &str, from: &str, to: &str| {
        w.patch("canon", &a, &id, json!({ "canon_status": tie }));
        w.sql(&format!(
            "UPDATE entity_version SET canon_status = '{from}' WHERE entity_id = '{a}';
             UPDATE entity_version SET canon_status = '{to}' WHERE entity_id = '{b}';"
        ));
        let g = w.graph("canon", &around(&a, 1));
        (g.edges[0].unsure, g.edges[0].fact)
    };
    assert_eq!(of("draft", "draft", "canon"), (false, false));
    assert_eq!(of("draft", "canon", "canon"), (true, false));
    assert_eq!(of("disputed", "disputed", "canon"), (true, false));
    assert_eq!(of("disputed", "disputed", "disputed"), (true, false));
    assert_eq!(of("canon", "disputed", "draft"), (false, true));
}

#[test]
fn ties_of_the_centre_to_archived_entries_are_counted_while_left_out() {
    let w = world();
    let [a, b, c, d] = w.entries(["A", "B", "C", "D"]);
    w.tie("canon", &a, &w.parent, &b);
    w.tie("canon", &c, &w.holds, &a);
    w.tie("canon", &c, &w.holds, &d);
    for id in [&b, &c, &d] {
        w.u.archive_entry(id).unwrap();
    }
    let g = w.graph("canon", &around(&a, 2));
    assert_eq!((g.nodes.len(), g.nodes[0].more, g.hidden), (1, 0, 2));
    // Only those the tick would bring.
    let parents = GraphQuery {
        kinds: Some(vec![w.parent.clone()]),
        ..around(&a, 2)
    };
    assert_eq!(w.graph("canon", &parents).hidden, 1);
    let shown = GraphQuery {
        archived: true,
        ..around(&a, 2)
    };
    let g = w.graph("canon", &shown);
    assert_eq!((g.nodes.len(), g.hidden), (4, 0));
}

#[test]
fn depth_outside_1_to_4_and_a_centre_that_is_not_here_are_refused() {
    let w = world();
    let [a] = w.entries(["A"]);
    for depth in [0, 5] {
        let refused = w.u.neighbourhood("canon", &around(&a, depth));
        assert!(matches!(refused, Err(CoreError::Refused(_))));
    }
    let only_alt = w.u.create_entry(&w.person, "alt", "B").unwrap().id;
    for (timeline, id) in [("canon", only_alt.as_str()), ("canon", "nowhere")] {
        let gone = w.u.neighbourhood(timeline, &around(id, 1));
        assert!(matches!(gone, Err(CoreError::NotFound(_))));
    }
    assert_eq!(w.graph("canon", &around(&a, 1)).nodes[0].name, "A");
}

#[test]
fn a_hub_is_cut_the_same_way_every_time_and_says_so() {
    let w = world();
    let [hub, second] = w.entries(["Hub", "A second"]);
    w.tie("canon", &hub, &w.holds, &second);
    // 300 on the hub, 100 on the second, and 10 more on each of the hub's.
    w.sql(&format!(
        "WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < 3399)
         INSERT INTO entity(id, type_id) SELECT printf('x%04d', i), '{person}' FROM n;
         INSERT INTO entity_version(entity_id, timeline_id, name)
           SELECT id, 'canon', 'N ' || id FROM entity WHERE id LIKE 'x%';
         WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < 3399)
         INSERT INTO relationship(lineage_id, timeline_id, type_id, source_id, target_id, canon_status)
           SELECT 'r' || i, 'canon', '{parent}',
                  CASE WHEN i < 300 THEN '{hub}' WHEN i < 400 THEN '{second}' ELSE printf('x%04d', (i - 400) / 10) END,
                  printf('x%04d', i), 'canon' FROM n;",
        person = w.person,
        parent = w.parent,
    ));
    let one = w.graph("canon", &around(&hub, 1));
    assert_eq!((one.nodes.len(), one.nodes[0].more), (201, 101));
    assert!(one.cut);
    // By the kind's name, then the entry's.
    assert_eq!(steps(&one)[1..3], ["A second 1", "N x0000 1"]);
    let two = w.graph("canon", &around(&hub, 2));
    assert_eq!(two.nodes.len(), 500);
    assert!(two.cut);
    let of_second = two.edges.iter().filter(|e| e.source == second).count();
    assert_eq!((of_second, two.nodes[1].more), (40, 60));
    assert_eq!(two, w.graph("canon", &around(&hub, 2)));
}

#[test]
fn at_most_2000_ties_are_drawn_and_every_entry_keeps_the_one_that_found_it() {
    let w = world();
    let [hub] = w.entries(["Hub"]);
    w.sql(&format!(
        "WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < 99)
         INSERT INTO entity(id, type_id) SELECT printf('x%02d', i), '{person}' FROM n;
         INSERT INTO entity_version(entity_id, timeline_id, name)
           SELECT id, 'canon', id FROM entity WHERE id LIKE 'x%';
         INSERT INTO relationship(lineage_id, timeline_id, type_id, source_id, target_id, canon_status)
           SELECT 'h' || id, 'canon', '{parent}', '{hub}', id, 'canon' FROM entity WHERE id LIKE 'x%';
         INSERT INTO relationship(lineage_id, timeline_id, type_id, source_id, target_id, canon_status)
           SELECT a.id || b.id, 'canon', '{holds}', a.id, b.id, 'canon' FROM entity a, entity b
           WHERE a.id LIKE 'x%' AND b.id LIKE 'x%' AND a.id < b.id;",
        person = w.person,
        parent = w.parent,
        holds = w.holds,
    ));
    let g = w.graph("canon", &around(&hub, 1));
    assert_eq!((g.nodes.len(), g.edges.len()), (101, 2000));
    // Every entry is there: only lines were left out.
    assert_eq!((g.cut, g.cut_ties), (false, true));
    let drawn = edges(&g);
    let mut via = g.nodes.iter().filter_map(|n| n.via.as_deref());
    assert!(via.all(|v| drawn.contains(v)));
    // 4950 ties among them, of which 1900 found room; each one left out is missing at both its ends.
    let more: u32 = g.nodes.iter().map(|n| n.more).sum();
    assert_eq!(more, 2 * (4950 - 1900));
}

/// A tie of the model: ends, kind, and what each timeline says of it.
#[derive(Debug, Clone)]
struct Tie {
    ends: (usize, usize),
    kind: usize,
    disputed: bool,
    /// Only in the branch.
    in_alt: bool,
    /// Taken out of the branch.
    not_in_alt: bool,
    /// Starts after the branch left, so that the branch doesn't have it.
    late: bool,
}

fn ties() -> impl Strategy<Value = Vec<Tie>> {
    let tie = (0usize..8, 0usize..8, 0usize..2, 0usize..5, any::<bool>());
    let tie = tie.prop_map(|(a, b, kind, where_, disputed)| Tie {
        ends: (a, b),
        kind,
        disputed,
        in_alt: where_ == 1,
        not_in_alt: where_ == 2,
        late: where_ == 3,
    });
    prop::collection::vec(tie, 0..16)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]
    /// Against distances worked out in the plainest way: relaxed until nothing changes.
    #[test]
    fn the_steps_are_those_a_simple_walk_finds(
        ties in ties(), archived in prop::collection::vec(any::<bool>(), 8), alt in any::<bool>(),
        depth in 1u8..=4, only in prop::option::of(0usize..2), show_archived in any::<bool>(), unsure in any::<bool>(),
    ) {
        let w = world();
        let who = w.entries(["A", "B", "C", "D", "E", "F", "G", "H"]);
        let kinds = [w.parent.clone(), w.holds.clone()];
        let mut ids = vec![];
        for t in &ties {
            let home = if t.in_alt { "alt" } else { "canon" };
            let (a, b) = (&who[t.ends.0], &who[t.ends.1]);
            let id = w.tie(home, a, &kinds[t.kind], b);
            if t.disputed {
                w.patch(home, a, &id, json!({"canon_status": "disputed"}));
            }
            if t.late {
                w.patch(home, a, &id, json!({"from": "year 200"}));
            }
            if t.not_in_alt {
                w.u.remove_relationship("alt", &id).unwrap();
            }
            ids.push(id);
        }
        for (id, gone) in who.iter().zip(&archived) {
            if *gone {
                w.u.archive_entry(id).unwrap();
            }
        }
        let shown = |n: usize| n == 0 || show_archived || !archived[n];
        let counts = |t: &Tie| {
            (if alt { !t.not_in_alt && !t.late } else { !t.in_alt })
                && only.is_none_or(|k| k == t.kind)
                && (unsure || !t.disputed)
                && shown(t.ends.0) && shown(t.ends.1)
        };
        let mut far = [u8::MAX; 8];
        far[0] = 0;
        for _ in 0..8 {
            for t in ties.iter().filter(|t| counts(t)) {
                let (a, b) = t.ends;
                far[a] = far[a].min(far[b].saturating_add(1));
                far[b] = far[b].min(far[a].saturating_add(1));
            }
        }
        let query = GraphQuery {
            centre: who[0].clone(),
            depth,
            kinds: only.map(|k| vec![kinds[k].clone()]),
            archived: show_archived,
            unsure,
        };
        let g = w.graph(if alt { "alt" } else { "canon" }, &query);
        let found: BTreeMap<&str, u8> = g.nodes.iter().map(|n| (n.id.as_str(), n.step)).collect();
        let near = (0..8).filter(|n| far[*n] <= depth);
        prop_assert_eq!(&found, &near.map(|n| (who[n].as_str(), far[n])).collect());
        let among = ties.iter().zip(&ids).filter(|(t, _)| counts(t) && far[t.ends.0] <= depth && far[t.ends.1] <= depth);
        prop_assert_eq!(edges(&g), among.map(|(_, id)| id.as_str()).collect());
        prop_assert!(!g.cut && !g.cut_ties);
        for n in &g.nodes {
            let me = who.iter().position(|id| *id == n.id).unwrap();
            let mine = |t: &&Tie| t.ends.0 == me || t.ends.1 == me;
            let all = ties.iter().filter(|t| counts(t)).filter(mine).count();
            let drawn = g.edges.iter().filter(|e| e.source == n.id || e.target == n.id).count();
            prop_assert_eq!(n.more as usize, all - drawn);
            // The tie that found it leads to one a step nearer.
            let Some(via) = &n.via else {
                prop_assert_eq!(n.step, 0);
                continue;
            };
            let via = g.edges.iter().find(|e| e.id == *via).unwrap();
            let other = if via.source == n.id { &via.target } else { &via.source };
            prop_assert_eq!(found[other.as_str()] + 1, n.step);
        }
    }
}
