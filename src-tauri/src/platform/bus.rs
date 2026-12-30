//! Calls to desktop services over D-Bus.

use std::time::Duration;

use serde::Serialize;
use zbus::DynamicType;

/// Enough for a busy service, and short enough to keep Quit from looking stuck.
pub const CALL_LIMIT: Duration = Duration::from_secs(3);

/// Runs a call or a wait on this thread and drops it after `limit`. A service that hangs or
/// restarts may never answer. Not for the main thread.
pub fn within<T>(limit: Duration, work: impl Future<Output = T>) -> Option<T> {
    let clock = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .ok()?;
    clock.block_on(async { tokio::time::timeout(limit, work).await.ok() })
}

/// Calls a method on the session bus, on a connection of its own.
pub async fn call(
    service: &str,
    path: &str,
    interface: &str,
    method: &str,
    body: &(impl Serialize + DynamicType),
) -> zbus::Result<zbus::Message> {
    zbus::Connection::session()
        .await?
        .call_method(Some(service), path, Some(interface), method, body)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_service_that_never_answers_is_given_up() {
        let limit = Duration::from_millis(20);
        assert_eq!(within(limit, std::future::pending::<()>()), None);
        assert_eq!(within(limit, async { 1 }), Some(1));
    }
}
