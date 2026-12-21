//! Systemic Worldbuilding Studio core: storage, model and services. No UI or network dependencies.

mod error;
mod events;
mod migrate;
mod resolve;
mod universe;

pub use error::{CoreError, CoreErrorDto};
pub use events::{CoreEvent, EventSink, NoopSink};
pub use migrate::SCHEMA_VERSION;
pub use universe::{Universe, UniverseInfo};
