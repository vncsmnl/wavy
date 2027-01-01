use crate::{Caller, Engine, Result, lock, storage, work::SPACING_MS};
use wavy_core::{ErrorCode, Locale, Ms, schedule};

const DAY: Ms = 86_400_000;

pub fn version_number(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.');
    let mut result = [0; 3];
    for part in &mut result {
        let s = parts.next()?;
        *part = s.parse().ok()?;
        if part.to_string() != s {
            return None;
        }
    }
    parts.next().is_none().then_some(result)
}

fn is_newer_than(version: &str, installed: &str) -> Option<bool> {
    Some(version_number(version)? > version_number(installed)?)
}

pub(crate) fn is_newer(version: &str) -> bool {
    is_newer_than(version, env!("CARGO_PKG_VERSION")).unwrap_or(false)
}

fn release(body: &[u8], installed: &str) -> Option<Option<String>> {
    #[derive(serde::Deserialize)]
    struct Release {
        tag_name: String,
        draft: bool,
        prerelease: bool,
    }
    let r: Release = serde_json::from_slice(body).ok()?;
    if r.draft || r.prerelease {
        return None;
    }
    let v = r.tag_name.strip_prefix('v')?;
    Some(is_newer_than(v, installed)?.then(|| v.to_owned()))
}

impl Engine {
    pub fn check_updates(
        &self,
        manual: bool,
        get: impl FnOnce(&dyn Fn() -> bool) -> Option<Vec<u8>>,
    ) -> Result<Option<String>> {
        let Some(started) = self.begin_check(manual)? else {
            return Err(ErrorCode::Unsupported);
        };
        let body = get(&|| self.checking_allowed(manual)).ok_or(ErrorCode::Unsupported)?;
        let version = release(&body, env!("CARGO_PKG_VERSION")).ok_or(ErrorCode::Unsupported)?;
        self.finish_check(started, manual, version.as_deref())?;
        Ok(version)
    }

    pub(crate) fn checking_allowed(&self, manual: bool) -> bool {
        self.state()
            .and_then(|state| storage::preferences(state.conn()?))
            .is_ok_and(|(prefs, flags)| flags.onboarded && (manual || prefs.check_updates))
    }

    /// Reserve the day before doing I/O so even a failure or restart waits until tomorrow.
    pub(crate) fn begin_check(&self, manual: bool) -> Result<Option<Ms>> {
        self.run(Caller::Read, |w| {
            if !w.flags()?.onboarded || (!manual && !w.preferences()?.check_updates) {
                return Ok(None);
            }
            let started = storage::begin_update_check(w.conn, w.now_ms, manual, w.now_ms - DAY)?;
            Ok(started.then_some(w.now_ms))
        })
        .map(|r| r.0)
    }

    pub(crate) fn finish_check(
        &self,
        started: Ms,
        manual: bool,
        version: Option<&str>,
    ) -> Result<()> {
        self.run(Caller::Read, |w| {
            if w.flags()?.onboarded && (manual || w.preferences()?.check_updates) {
                storage::save_available_update(w.conn, started, version)?;
            }
            Ok(())
        })?;
        Ok(())
    }

    /// Reserve before handing off to the OS. Only the update worker can claim a notice.
    pub fn claim_update(&self) -> Result<Option<(Locale, String, Option<String>)>> {
        self.run(Caller::Read, |w| {
            let state = storage::updates(w.conn)?;
            if state.checked_ms.is_some() && state.checked_ms == *lock(&self.refused_check) {
                return Ok(None);
            }
            let Some(version) = state.available else {
                return Ok(None);
            };
            let prefs = w.preferences()?;
            if !is_newer(&version)
                || !prefs.check_updates
                || !schedule::is_awake(&w.now, &prefs)
                || state.notified.as_deref().and_then(version_number) >= version_number(&version)
            {
                return Ok(None);
            }
            let s = w.snapshot()?;
            let now = w.now_ms;
            if !s.onboarded
                || s.paused.is_some()
                || s.open_notice_id.is_some()
                || s.open_break.is_some()
                || s.water_due_now
                || s.next_ms.is_some_and(|at| at < now + SPACING_MS)
                || s.next_break.is_some_and(|b| b.at_ms < now + SPACING_MS)
                || w.breaks.water_wait.is_some()
                || !w.notification_budget(&prefs)?
            {
                return Ok(None);
            }
            storage::mark_update_notified(w.conn, &version)?;
            w.breaks.releases = [Some(now), w.breaks.releases[0]];
            Ok(Some((s.locale, version, state.notified)))
        })
        .map(|r| r.0)
    }

    /// The system refused the notice. It is offered again after the next check, not every minute.
    pub fn retry_update(&self, version: &str, previous: Option<&str>) -> Result<()> {
        self.run(Caller::Read, |w| {
            *lock(&self.refused_check) = storage::updates(w.conn)?.checked_ms;
            if storage::revert_update_notified(w.conn, version, previous)? {
                w.breaks.releases = [w.breaks.releases[1], None];
            }
            Ok(())
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_tags_only() {
        let parse = |tag: &str, draft: bool, pre: bool| {
            release(
                serde_json::json!({"tag_name":tag,"draft":draft,"prerelease":pre})
                    .to_string()
                    .as_bytes(),
                "0.9.0",
            )
        };
        assert_eq!(parse("v0.10.0", false, false), Some(Some("0.10.0".into())));
        assert_eq!(parse("v0.9.0", false, false), Some(None));
        assert_eq!(parse("v1.0.0", true, false), None);
        assert_eq!(parse("v1.0.0", false, true), None);
        for tag in [
            "v1.0.0-beta",
            "v01.0.0",
            "v1.0.0/../../",
            "v+1.0.0",
            "v1.0",
            "v1.0.0.1",
        ] {
            assert_eq!(parse(tag, false, false), None);
        }
    }
}
