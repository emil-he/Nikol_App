//! Application error type and its IPC representation.
//!
//! Every command returns `Result<T, AppError>`. Errors serialize to
//! `{ code, message, retryable, correlationId, details? }` (spec §15) and never
//! contain secrets: provider errors are mapped to user-safe messages before they
//! reach this type.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    AuthRequired,
    PermissionDenied,
    QuotaExhausted,
    NotEligible,
    Offline,
    InvalidInput,
    NotFound,
    Conflict,
    StaleRevision,
    SourceInsufficient,
    ProviderError,
    StorageError,
    Cancelled,
    Internal,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
    pub retryable: bool,
    pub correlation_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        let retryable = matches!(
            code,
            ErrorCode::Offline | ErrorCode::ProviderError | ErrorCode::StorageError
        );
        let correlation_id = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let err = Self { code, message: message.into(), retryable, correlation_id, details: None };
        if matches!(code, ErrorCode::StorageError | ErrorCode::Internal) {
            tracing::error!(correlation_id = %err.correlation_id, code = ?err.code, "{}", err.message);
        } else {
            tracing::debug!(correlation_id = %err.correlation_id, code = ?err.code, "{}", err.message);
        }
        err
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidInput, message)
    }
    pub fn not_found(what: &str) -> Self {
        Self::new(ErrorCode::NotFound, format!("{what} was not found."))
    }
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Conflict, message)
    }
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, message)
    }
    pub fn storage(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::StorageError, message)
    }
    pub fn retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }
    pub fn with_details(mut self, details: serde_json::Value) -> Self {
        self.details = Some(details);
        self
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}: {}", self.code, self.message)
    }
}

impl std::error::Error for AppError {}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        use rusqlite::ffi::ErrorCode as Sq;
        match &e {
            rusqlite::Error::QueryReturnedNoRows => AppError::not_found("The requested record"),
            rusqlite::Error::SqliteFailure(f, msg) if f.code == Sq::ConstraintViolation => {
                let m = msg.clone().unwrap_or_default();
                if m.contains("UNIQUE") {
                    AppError::conflict(format!("A matching record already exists ({m})."))
                } else if m.contains("FOREIGN KEY") {
                    AppError::invalid("A referenced record does not exist.")
                } else {
                    AppError::invalid(format!("The data failed validation ({m})."))
                }
            }
            rusqlite::Error::SqliteFailure(f, _) if f.code == Sq::DatabaseBusy || f.code == Sq::DatabaseLocked => {
                AppError::storage("The database is busy. Try again.").retryable(true)
            }
            _ => AppError::storage(format!("Database error: {e}")),
        }
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::internal(format!("Serialization error: {e}"))
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        AppError::storage(format!("File system error: {e}"))
    }
}
