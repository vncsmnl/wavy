//! Wavy's rules. Pure functions: no database, clock, window or global state.

pub mod error;
pub mod hydration;
pub mod i18n;
pub mod models;
pub mod schedule;
pub mod statistics;
pub mod tone;

pub use error::ErrorCode;
pub use models::*;

pub mod breaks;
pub use breaks::*;
