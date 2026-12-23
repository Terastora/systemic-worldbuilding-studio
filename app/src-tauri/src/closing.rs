//! Whether and when the window closes. The page is asked first; it can take its time or call it off, but a page
//! that hangs never keeps the window open for good.

use std::time::{Duration, Instant};

/// For the page's first answer.
pub const SHORT: Duration = Duration::from_secs(5);
/// Once it said that it takes longer, and for the backup and what else is still running.
pub const LONG: Duration = Duration::from_secs(600);

#[derive(Debug, PartialEq)]
pub enum Request {
    /// Everything is done: let the window close.
    Through,
    /// Ask the page, and watch over this turn.
    Ask(u64),
    /// Asked already, and watched over.
    Again,
}

#[derive(Debug, PartialEq)]
pub enum Watch {
    Wait(Duration),
    /// Time is up.
    Close,
    /// Called off.
    Gone,
}

pub struct Closing {
    /// Counts requests, so that the watch over one that was called off never ends a later one.
    turn: u64,
    /// While a request is open: when the window closes in any case.
    until: Option<Instant>,
    held: bool,
    answered: bool,
    through: bool,
}

impl Closing {
    pub const fn new() -> Self {
        Self {
            turn: 0,
            until: None,
            held: false,
            answered: false,
            through: false,
        }
    }

    /// The window is asked to close.
    pub fn request(&mut self, now: Instant) -> Request {
        if self.through {
            return Request::Through;
        }
        if self.until.is_some() {
            return Request::Again;
        }
        self.turn += 1;
        self.until = Some(now + SHORT);
        Request::Ask(self.turn)
    }

    /// The page needs longer: `LONG` from now. True the first time in a request.
    pub fn hold(&mut self, now: Instant) -> bool {
        if self.until.is_none() || self.answered {
            return false;
        }
        self.until = Some(now + LONG);
        !std::mem::replace(&mut self.held, true)
    }

    /// The page is done; what is left is the core's.
    pub fn answer(&mut self, now: Instant) {
        self.answered = true;
        self.until = self.until.map(|_| now + LONG);
    }

    /// The window stays. False if it is too late for that, or nothing was asked.
    pub fn cancel(&mut self) -> bool {
        if self.until.is_none() || self.answered || self.through {
            return false;
        }
        self.until = None;
        self.held = false;
        true
    }

    /// Nothing holds the window any more.
    pub fn finish(&mut self) {
        self.through = true;
    }

    /// The page has answered: the app is ending.
    pub fn ending(&self) -> bool {
        self.answered
    }

    /// What the watch over `turn` does now.
    pub fn watch(&mut self, turn: u64, now: Instant) -> Watch {
        match self.until {
            Some(until) if turn == self.turn && !self.through => {
                if now < until {
                    return Watch::Wait(until - now);
                }
                self.through = true;
                Watch::Close
            }
            _ => Watch::Gone,
        }
    }
}
