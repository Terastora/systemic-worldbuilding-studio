use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::UniverseInfo;

/// Changes the core reports to whoever is listening (the UI, via the Tauri layer).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
#[ts(export)]
pub enum CoreEvent {
    UniverseOpened(UniverseInfo),
    UniverseClosed {
        id: String,
    },
    /// The copy of the entries as files began or ended a run; `EntryFiles` tells more.
    EntryFilesChanged,
}

pub trait EventSink: Send + Sync {
    fn emit(&self, event: CoreEvent);
}

pub struct NoopSink;
impl EventSink for NoopSink {
    fn emit(&self, _: CoreEvent) {}
}
