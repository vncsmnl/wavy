//! The reminder loop.

use std::sync::Arc;
use std::time::Duration;

use crate::{Engine, Result};

#[allow(unused_variables)]
impl Engine {
    /// One pass of the loop. Returns how long to wait, at most 30 s. Tests call it directly.
    pub fn tick(&self) -> Result<Duration> {
        todo!()
    }
}

/// Owns the loop thread. Operations wake it. Dropping it stops the thread.
pub struct Scheduler {
    _todo: (),
}

impl Scheduler {
    pub fn start(_engine: Arc<Engine>) -> Self {
        todo!()
    }
}
