use serde::Serialize;

/// The only error detail that leaves the backend. Never carries SQL, paths or personal values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("{self:?}")]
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
