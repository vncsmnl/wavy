//! Finds out whether the desktop shows tray icons at all. GNOME needs an extension for it.

use zbus::OwnedVariant;

use super::bus::{CALL_LIMIT, call, within};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";

/// True when something draws tray icons. The watcher alone is not enough: it only keeps the list
/// of icons, and may run without anything that shows them.
pub fn is_present() -> bool {
    matches!(within(CALL_LIMIT, has_host()), Some(Ok(true)))
}

async fn has_host() -> zbus::Result<bool> {
    let reply = call(
        WATCHER,
        "/StatusNotifierWatcher",
        "org.freedesktop.DBus.Properties",
        "Get",
        &(WATCHER, "IsStatusNotifierHostRegistered"),
    )
    .await?;
    let value: OwnedVariant = reply.body().deserialize()?;
    value.try_into()
}
