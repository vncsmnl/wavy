//! Time since the last keyboard or mouse input.

#[cfg(any(not(target_os = "linux"), test))]
use std::time::Duration;

/// Returns the system input idle time, or `None` when it is unavailable.
#[cfg(windows)]
pub fn idle() -> Option<Duration> {
    system_idle_time::get_idle_time()
        .ok()
        .map(correct_windows_idle)
}

#[cfg(any(windows, test))]
fn correct_windows_idle(time: Duration) -> Duration {
    // An input tick ahead of the current tick wraps to roughly 49 days.
    if time > Duration::from_secs(40 * 24 * 60 * 60) {
        Duration::ZERO
    } else {
        time
    }
}

#[cfg(target_os = "macos")]
pub fn idle() -> Option<Duration> {
    use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGEventType};

    idle_seconds(CGEventSource::seconds_since_last_event_type(
        CGEventSourceStateID::CombinedSessionState,
        CGEventType(u32::MAX),
    ))
}

#[cfg(any(target_os = "macos", test))]
fn idle_seconds(seconds: f64) -> Option<Duration> {
    Duration::try_from_secs_f64(seconds).ok()
}

#[cfg(target_os = "linux")]
pub use linux::idle;

#[cfg(any(target_os = "linux", test))]
mod linux {
    use std::time::{Duration, Instant};

    const RETRY_AFTER: Duration = Duration::from_secs(5 * 60);

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Route {
        Mutter,
        ScreenSaver,
    }

    fn idle_milliseconds(milliseconds: u64) -> Duration {
        Duration::from_millis(milliseconds)
    }

    fn routes(desktop: &str, failed: [Option<Instant>; 2], now: Instant) -> [Option<Route>; 2] {
        let available = |route: Route| {
            failed[route as usize].is_none_or(|last| now.duration_since(last) >= RETRY_AFTER)
        };
        [
            available(Route::Mutter).then_some(Route::Mutter),
            (desktop.to_ascii_uppercase().contains("KDE") && available(Route::ScreenSaver))
                .then_some(Route::ScreenSaver),
        ]
    }

    #[cfg(target_os = "linux")]
    pub fn idle() -> Option<Duration> {
        use super::super::bus;
        use std::cell::Cell;

        thread_local! {
            static FAILED: Cell<[Option<Instant>; 2]> = const { Cell::new([None; 2]) };
        }

        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        FAILED.with(|cache| {
            let mut failed = cache.get();
            let [first, fallback] = routes(&desktop, failed, Instant::now());
            if first.is_none() && fallback.is_none() {
                return None;
            }

            let idle = bus::within(bus::CALL_LIMIT, async {
                for route in [first, fallback].into_iter().flatten() {
                    // Record the attempt before awaiting so cancellation also backs off.
                    failed[route as usize] = Some(Instant::now());
                    let time = if route == Route::Mutter && fallback.is_some() {
                        // Leave part of the total budget for the fallback.
                        tokio::time::timeout(bus::CALL_LIMIT / 2, read(route))
                            .await
                            .ok()
                            .flatten()
                    } else {
                        read(route).await
                    };
                    if time.is_some() {
                        failed[route as usize] = None;
                        return time;
                    }
                }
                None
            });
            cache.set(failed);
            idle.flatten()
        })
    }

    #[cfg(target_os = "linux")]
    async fn read(route: Route) -> Option<Duration> {
        use super::super::bus;

        let (service, path, method) = match route {
            Route::Mutter => (
                "org.gnome.Mutter.IdleMonitor",
                "/org/gnome/Mutter/IdleMonitor/Core",
                "GetIdletime",
            ),
            Route::ScreenSaver => (
                "org.freedesktop.ScreenSaver",
                "/org/freedesktop/ScreenSaver",
                "GetSessionIdleTime",
            ),
        };
        let reply = bus::call(service, path, service, method, &()).await.ok()?;
        let milliseconds = match route {
            Route::Mutter => reply.body().deserialize::<u64>().ok()?,
            Route::ScreenSaver => u64::from(reply.body().deserialize::<u32>().ok()?),
        };
        Some(idle_milliseconds(milliseconds))
    }

    #[cfg(test)]
    #[test]
    fn dbus_idle_milliseconds_preserve_subsecond_precision() {
        assert_eq!(idle_milliseconds(1_250), Duration::new(1, 250_000_000));
    }

    #[cfg(test)]
    #[test]
    fn routes_prefer_mutter_and_retry_each_failure_after_cooldown() {
        let now = Instant::now();
        assert_eq!(routes("GNOME", [None; 2], now), [Some(Route::Mutter), None]);
        assert_eq!(
            routes("Plasma:KDE", [None; 2], now),
            [Some(Route::Mutter), Some(Route::ScreenSaver)]
        );
        assert_eq!(
            routes("KDE", [Some(now), None], now),
            [None, Some(Route::ScreenSaver)]
        );
        assert_eq!(routes("KDE", [Some(now), Some(now)], now), [None, None]);
        assert_eq!(
            routes("KDE", [Some(now), Some(now)], now + RETRY_AFTER),
            [Some(Route::Mutter), Some(Route::ScreenSaver)]
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapped_windows_ticks_count_as_recent_input() {
        let threshold = Duration::from_secs(40 * 24 * 60 * 60);
        assert_eq!(correct_windows_idle(threshold), threshold);
        assert_eq!(
            correct_windows_idle(threshold + Duration::from_millis(1)),
            Duration::ZERO
        );
    }

    #[test]
    fn mac_idle_seconds_preserve_fractions_and_reject_invalid_values() {
        assert_eq!(idle_seconds(1.25), Some(Duration::from_millis(1_250)));
        assert_eq!(idle_seconds(0.0), Some(Duration::ZERO));
        for seconds in [-0.001, f64::NAN, f64::INFINITY, f64::MAX] {
            assert_eq!(idle_seconds(seconds), None);
        }
    }
}
