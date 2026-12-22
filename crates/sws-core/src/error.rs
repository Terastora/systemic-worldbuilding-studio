use serde::{Serialize, Serializer};
use ts_rs::TS;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("{0} already contains a universe")]
    AlreadyExists(String),
    #[error("{0} is a universe's own folder; choose the folder that holds your universes")]
    InsideUniverse(String),
    #[error("{0} already exists and is not empty; choose another name")]
    FolderNotEmpty(String),
    #[error("'{0}' can't be used as a folder name; use letters or numbers")]
    InvalidName(String),
    #[error("{0} is not a universe (no universe.sqlite)")]
    NotAUniverse(String),
    #[error(
        "this universe uses schema version {found}; this app supports up to {supported}. Update the app to open it"
    )]
    UnsupportedSchema { found: u32, supported: u32 },
    #[error(
        "this universe uses an older format (version {found}; current is {supported}). Open it to upgrade it (a backup is made first), then try again"
    )]
    NeedsUpgrade { found: u32, supported: u32 },
    #[error("{0}")]
    InvalidType(String),
    #[error("{0}")]
    Stale(String),
    #[error("{0}")]
    Refused(String),
    #[error("{0} was not found")]
    NotFound(String),
    #[error("no universe is open")]
    NoUniverseOpen,
    #[error("file error: {0}")]
    Io(String),
    #[error("database error: {0}")]
    Db(String),
}

/// What a `CoreError` looks like across the IPC boundary.
#[derive(Serialize, TS)]
#[ts(export)]
pub struct CoreErrorDto {
    pub kind: String,
    pub message: String,
}

impl CoreError {
    fn kind(&self) -> &'static str {
        match self {
            Self::AlreadyExists(_) => "AlreadyExists",
            Self::InsideUniverse(_) => "InsideUniverse",
            Self::FolderNotEmpty(_) => "FolderNotEmpty",
            Self::InvalidName(_) => "InvalidName",
            Self::NotAUniverse(_) => "NotAUniverse",
            Self::UnsupportedSchema { .. } => "UnsupportedSchema",
            Self::NeedsUpgrade { .. } => "NeedsUpgrade",
            Self::InvalidType(_) => "InvalidType",
            Self::Stale(_) => "Stale",
            Self::Refused(_) => "Refused",
            Self::NotFound(_) => "NotFound",
            Self::NoUniverseOpen => "NoUniverseOpen",
            Self::Io(_) => "Io",
            Self::Db(_) => "Db",
        }
    }
}

impl Serialize for CoreError {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        CoreErrorDto {
            kind: self.kind().into(),
            message: self.to_string(),
        }
        .serialize(s)
    }
}

impl From<std::io::Error> for CoreError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

impl From<rusqlite::Error> for CoreError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Db(match e {
            // Its own text ends with the whole statement, which can be a migration of hundreds of lines.
            rusqlite::Error::SqlInputError { msg, .. } => msg,
            e => e.to_string(),
        })
    }
}
