//! Systemic Worldbuilding Studio core: storage, model and services. No UI or network dependencies.

mod archive;
mod as_of;
mod attachments;
mod browse;
mod calculated;
mod calendar;
mod copier;
mod copies;
mod dates;
mod entries;
mod error;
mod events;
mod export;
mod expression;
mod folders;
mod history;
mod links;
mod migrate;
mod pictures;
mod recent;
mod relationships;
mod resolve;
mod search;
mod seconds;
mod session;
mod sides;
mod types;
mod universe;
mod validate;

pub use archive::{BackupInfo, auto_backup, backup, backups, restore};
pub use as_of::{Presence, Then, ViewAt, ViewDate, ViewStep};
pub use attachments::{
    Attached, Attachment, AttachmentEdit, PastAttachment, StoredCopy, UnusedFile, UnusedFiles,
    Upload, read_picture,
};
pub use browse::{Category, Entry, EntrySummary, LinkTarget, TimelineInfo};
pub use calculated::{Calculated, Calculation, Checked, Chosen, Example, Explained, Input, Offer};
pub use calendar::{
    Calendar, Counted, Date, Day, DayOf, Definition, Era, Leap, Month, Named, NamedEnd, Naming,
    Order, Place, Reading, Refusal, Rules, Unit, Writing,
};
pub use copier::{Copier, EntryFiles, QUICK, write_last};
pub use copies::{CopyReport, SkippedFile, copy_entries};
/// For tests/copies.rs, which stops a run at every step.
#[doc(hidden)]
pub use copies::{copy_entries_watched, copy_entries_within};
pub use dates::{DateLook, DatePlace};
pub use entries::{CanonStatus, DeleteOutcome, EntryPatch, Referrer, SavedEntry};
pub use error::{CoreError, CoreErrorDto};
pub use events::{CoreEvent, EventSink, NoopSink};
pub use export::{ExportInfo, export, import};
pub use expression::{Mistake, Phrase};
pub use folders::{
    EntryMove, FiledEntry, FiledMatches, Filing, Folder, FolderChange, FolderPlace, Folders,
};
pub use history::{HistoryInfo, PastEntry, Revision};
pub use migrate::SCHEMA_VERSION;
pub use pictures::{Framed, Framing, Picture};
pub use recent::{RecentEntry, RecentList, UniverseSummary, now_utc};
pub use relationships::chronology::{Moment, MomentEnd};
pub use relationships::graph::{Graph, GraphEdge, GraphNode, GraphQuery};
pub use relationships::presets::GraphPreset;
pub use relationships::{
    Position, Related, RelatedEntry, RelatedPair, RelationshipPatch, RelationshipType, Wording,
    Words, WordsByField,
};
/// For benches/scale.rs, until the relationship services (M2) ask these questions themselves.
#[doc(hidden)]
pub use resolve::{Fact, resolved};
pub use search::{FieldFilter, SearchHit, SearchQuery, SearchResults};
pub use session::Session;
pub use sides::{RelationshipsOf, SidesPart};
pub use types::{
    ChangeOp, EnumOption, FieldDef, FieldError, FieldKind, InheritedField, TypeInfo,
    check_year_days,
};
pub use universe::{Universe, UniverseInfo};
pub use validate::{EntryProblem, MigrationTrial, Validation, try_migration, validate};
