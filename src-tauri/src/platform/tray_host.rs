//! Finds out whether the desktop shows tray icons at all. GNOME needs an extension for it.

/// True when something on the session bus draws tray icons.
pub async fn is_present() -> bool {
    owner_exists().await.unwrap_or(false)
}

async fn owner_exists() -> zbus::Result<bool> {
    zbus::Connection::session()
        .await?
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "NameHasOwner",
            &("org.kde.StatusNotifierWatcher",),
        )
        .await?
        .body()
        .deserialize()
}
