//! The reminder loop.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::{Caller, Engine, Result, lock};

const RETRY: Duration = Duration::from_secs(30);

impl Engine {
    /// One pass of the loop. Returns how long to wait, at most 30 s. Tests call it directly.
    pub fn tick(&self) -> Result<Duration> {
        // Reserved and committed before showing: a crash in between loses one reminder and never
        // repeats one.
        let idle = self.presence.idle();
        let ((due, wait), _) = self.run_sampled(Caller::Tick, Some(idle), |work| {
            let due = match work.take_due()? {
                Some(water) => Some(water),
                None => work.take_break()?,
            };
            Ok((due, work.wait()?))
        })?;
        let Some(reminder) = due else {
            return Ok(wait);
        };
        let status = self.show(&reminder)?;
        let (wait, _) = self.run(Caller::Tick, |work| {
            match reminder.action {
                crate::ReminderAction::Done => work.record_break_shown(&reminder.notice_id, status),
                crate::ReminderAction::Log(_) => {
                    work.record_shown(&reminder.notice_id, status)?;
                }
            }
            work.wait()
        })?;
        Ok(wait)
    }
}

/// Owns the loop thread. Operations wake it. Dropping it stops the thread.
pub struct Scheduler {
    stop: Arc<AtomicBool>,
    waker: Sender<()>,
    thread: Option<JoinHandle<()>>,
}

impl Scheduler {
    pub fn start(engine: Arc<Engine>) -> Self {
        let (waker, woken) = channel();
        *lock(&engine.waker) = Some(waker.clone());
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let thread = std::thread::spawn(move || {
            while !stopped.load(Ordering::Acquire) {
                let wait = match catch_unwind(AssertUnwindSafe(|| engine.tick())) {
                    Ok(Ok(wait)) => wait,
                    Ok(Err(code)) => {
                        tracing::error!(?code, "tick failed");
                        RETRY
                    }
                    Err(_) => {
                        tracing::error!("tick panicked");
                        RETRY
                    }
                };
                match woken.recv_timeout(wait) {
                    // Several commands in a row need only one pass.
                    Ok(()) => while woken.try_recv().is_ok() {},
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        });
        Self {
            stop,
            waker,
            thread: Some(thread),
        }
    }
}

impl Drop for Scheduler {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        // Fails only when the thread has already ended.
        let _ = self.waker.send(());
        if let Some(thread) = self.thread.take() {
            // A callback running on the loop thread may be what quits the app.
            if thread.thread().id() != std::thread::current().id() {
                let _ = thread.join();
            }
        }
    }
}
