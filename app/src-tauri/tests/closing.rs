//! Closing the window: every order in which the page's answers and the watch can come.

#[path = "../src/closing.rs"]
mod closing;

use closing::{Closing, LONG, Request, SHORT, Watch};
use std::time::{Duration, Instant};

const MOMENT: Duration = Duration::from_millis(1);

/// A window that was just asked to close, for the first time.
fn asked() -> (Closing, Instant) {
    let (mut c, now) = (Closing::new(), Instant::now());
    assert_eq!(c.request(now), Request::Ask(1));
    (c, now)
}

#[test]
fn a_page_that_never_answers_is_closed_after_the_short_time() {
    let (mut c, now) = asked();
    assert_eq!(c.watch(1, now), Watch::Wait(SHORT));
    assert_eq!(c.watch(1, now + SHORT), Watch::Close);
    // The window's own close now goes through, and the page can't call it off any more.
    assert_eq!(c.request(now + SHORT), Request::Through);
    assert!(!c.cancel());
    assert_eq!(c.request(now + SHORT), Request::Through);
}

#[test]
fn a_page_that_answers_has_the_long_time_for_the_backup() {
    let (mut c, now) = asked();
    assert!(!c.ending());
    c.answer(now + MOMENT);
    assert!(c.ending());
    assert_eq!(c.watch(1, now + SHORT), Watch::Wait(LONG + MOMENT - SHORT));
    assert!(!c.cancel(), "the backup has begun");
    c.finish();
    assert_eq!(c.request(now + SHORT), Request::Through);
    assert_eq!(c.watch(1, now + LONG * 2), Watch::Gone);
}

#[test]
fn a_backup_that_hangs_ends_after_the_long_time() {
    let (mut c, now) = asked();
    c.answer(now);
    assert_eq!(c.watch(1, now + LONG), Watch::Close);
}

#[test]
fn holding_gives_the_long_time_from_the_last_word_of_the_page() {
    let (mut c, now) = asked();
    assert!(c.hold(now), "the first time");
    assert_eq!(c.watch(1, now + SHORT), Watch::Wait(LONG - SHORT));
    // The page still lives, however long the author takes over the question.
    assert!(!c.hold(now + LONG - MOMENT));
    assert_eq!(c.watch(1, now + LONG), Watch::Wait(LONG - MOMENT));
    // Then it hangs.
    assert_eq!(c.watch(1, now + LONG * 2), Watch::Close);
}

#[test]
fn asking_again_neither_starts_anew_nor_shortens_or_lengthens_the_time() {
    let (mut c, now) = asked();
    assert_eq!(c.request(now + MOMENT), Request::Again);
    assert_eq!(c.watch(1, now), Watch::Wait(SHORT));
    c.hold(now);
    assert_eq!(c.request(now + SHORT), Request::Again);
    assert_eq!(c.watch(1, now + SHORT), Watch::Wait(LONG - SHORT));
    assert_eq!(c.watch(1, now + LONG), Watch::Close);
}

#[test]
fn a_close_that_was_called_off_starts_afresh_the_next_time() {
    let (mut c, now) = asked();
    c.hold(now);
    assert!(c.cancel());
    assert_eq!(c.watch(1, now + LONG), Watch::Gone);
    let later = now + SHORT;
    assert_eq!(c.request(later), Request::Ask(2));
    // The first watch may still sleep; it must not end the second request.
    assert_eq!(c.watch(1, later + LONG), Watch::Gone);
    assert_eq!(c.watch(2, later), Watch::Wait(SHORT));
    assert!(c.hold(later), "the first time in this request");
}

#[test]
fn calling_off_just_as_time_is_up_goes_one_way_or_the_other() {
    let (mut c, now) = asked();
    assert!(c.cancel());
    assert_eq!(c.watch(1, now + SHORT), Watch::Gone);

    let (mut c, now) = asked();
    assert_eq!(c.watch(1, now + SHORT), Watch::Close);
    assert!(!c.cancel());
    assert_eq!(c.request(now + SHORT), Request::Through);
}

#[test]
fn calling_off_twice_or_with_nothing_asked_does_nothing() {
    let (mut c, now) = asked();
    assert!(c.cancel());
    assert!(!c.cancel());
    assert_eq!(c.request(now), Request::Ask(2));

    let mut c = Closing::new();
    assert!(!c.cancel());
    assert!(
        !c.hold(now),
        "a late word doesn't hold what nobody asked for"
    );
    assert_eq!(c.request(now), Request::Ask(1));
    assert_eq!(c.watch(1, now), Watch::Wait(SHORT));
}
