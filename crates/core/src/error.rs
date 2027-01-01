use std::fmt;

use serde::Serialize;

/// The only error detail that leaves the backend. Never carries SQL, paths or personal values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    InvalidInput,
    NotFound,
    HealthBlocked,
    UnsafeGoal,
    PermissionDenied,
    Unsupported,
    Storage,
    InvalidBackup,
    ExportTooLarge,
    NewerSchema,
    Cancelled,
    Internal,
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ErrorCode {}
