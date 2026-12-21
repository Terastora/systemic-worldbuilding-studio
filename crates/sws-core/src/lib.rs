//! Systemic Worldbuilding Studio core: storage, model and services. No UI or network dependencies.

mod error;
mod events;
mod universe;

pub use error::{CoreError, CoreErrorDto};
pub use events::{CoreEvent, EventSink, NoopSink};
pub use universe::{SCHEMA_VERSION, Universe, UniverseInfo};
