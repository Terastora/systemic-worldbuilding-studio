//! A command that forgets the date the world is looked at (#26) would show the present in the past. So each one that
//! reads in a timeline takes `at`, or stands here with the reason why not.

const WITHOUT: [(&str, &str); 19] = [
    ("search", "shows all of time and says so, until #26 goes on"),
    (
        "neighbourhood",
        "shows all of time and says so, until #26 goes on",
    ),
    ("find_entries", "finds what to link to, while writing"),
    ("list_link_targets", "finds what to link to, while writing"),
    ("look_at_date", "reads words, while writing"),
    (
        "check_calculation",
        "tries a calculation on its type's page",
    ),
    ("relationships_of_kind", "examples on a kind's page"),
    ("entry_history", "what was written, not what was so"),
    ("past_entry", "what was written, not what was so"),
    ("restore_revision", WRITES),
    ("create_entry", WRITES),
    ("update_entry", WRITES),
    ("add_relationship", WRITES),
    ("update_relationship", WRITES),
    ("remove_relationship", WRITES),
    ("inherit_relationship", WRITES),
    // Not in a timeline.
    ("list_timelines", "the list of timelines"),
    ("view_date", "names the date itself"),
    ("view_date_of", "names the date itself"),
];
const WRITES: &str = "writes";

#[test]
fn every_reading_command_takes_the_date_that_is_looked_at() {
    let source = include_str!("../src/main.rs").replace('\r', "");
    let mut seen = vec![];
    for command in source.split("#[tauri::command").skip(1) {
        let (_, command) = command.split_once("fn ").unwrap();
        let command = command.split_once("\n}\n").unwrap().0;
        let name = command.split(['(', '<']).next().unwrap();
        let has = |text: &str| command.contains(text);
        let excused = WITHOUT.iter().any(|(n, _)| *n == name);
        if excused {
            assert!(!has("Option<ViewAt>"), "{name} needs no reason any more");
            seen.push(name);
        } else if has("timeline") || has("DatePlace") {
            assert!(
                has("at: Option<ViewAt>") && has(".as_of(at.as_ref(), "),
                "{name} would show the present in the past"
            );
            seen.push(name);
        }
    }
    for (name, _) in WITHOUT {
        assert!(seen.contains(&name), "there is no command {name} any more");
    }
    assert_eq!(seen.len(), WITHOUT.len() + 10, "{seen:?}");
}
