pub type Result<T> = std::result::Result<T, StorageError>;

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("could not create the data folder: {0}")]
    Io(#[from] std::io::Error),
    #[error(
        "the database is from a newer version of the app (schema {found}, this app knows {known})"
    )]
    TooNew { found: i64, known: i64 },
    #[error("the storage thread is gone")]
    Closed,
    #[error("{0}")]
    Invalid(&'static str),
}
