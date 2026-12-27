//! Poison-tolerant mutex helper.
//!
//! Caches and the worker pool hold only bounded, locally validated state. If a
//! thread panics while one of these locks is held, the mutex is marked poisoned
//! by std even though the guarded value is still usable. Recovering the inner
//! value keeps a single past panic from turning every later cache/worker call
//! into another panic. Code that recovers a lock also guards arithmetic against
//! inconsistent counters so a poisoned state cannot underflow.

use std::sync::{Mutex, MutexGuard};

/// Locks `mutex`, recovering the inner value if it was poisoned by a panic.
pub(crate) fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
