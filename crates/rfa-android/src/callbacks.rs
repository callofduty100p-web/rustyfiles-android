//! Process-wide low-memory callback registry.
//!
//! `Platform::on_low_memory` must retain **every** registered callback
//! (multiple caches register independently). The Java shim calls
//! `nativeOnLowMemory()` from `Activity.onTrimMemory`/`onLowMemory`, which
//! invokes [`dispatch_low_memory`] and runs every callback. Callbacks are
//! stored behind `Arc` so dispatching clones the list and never holds the
//! registry lock while user code runs (a callback may register another).

use std::sync::{Arc, Mutex, OnceLock};

type LowMemoryCallback = Arc<dyn Fn() + Send + Sync>;

static CALLBACKS: OnceLock<Mutex<Vec<LowMemoryCallback>>> = OnceLock::new();

fn registry() -> &'static Mutex<Vec<LowMemoryCallback>> {
    CALLBACKS.get_or_init(|| Mutex::new(Vec::new()))
}

/// Registers a low-memory callback. Returns the number of registered callbacks.
pub fn register_low_memory(callback: Box<dyn Fn() + Send + Sync>) -> usize {
    let mut guard = match registry().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.push(Arc::from(callback));
    guard.len()
}

/// Invokes every registered low-memory callback; returns how many ran.
pub fn dispatch_low_memory() -> usize {
    let callbacks: Vec<LowMemoryCallback> = {
        let guard = match registry().lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.clone()
    };
    let ran = callbacks.len();
    for callback in callbacks {
        // One failing cache must not stop the others from releasing memory.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| callback()));
    }
    ran
}

/// Number of currently registered callbacks (for self-test/audit).
pub fn low_memory_callback_count() -> usize {
    match registry().lock() {
        Ok(guard) => guard.len(),
        Err(poisoned) => poisoned.into_inner().len(),
    }
}

/// Clears all registered callbacks (test helper; never called on device).
pub fn clear_low_memory() {
    match registry().lock() {
        Ok(mut guard) => guard.clear(),
        Err(poisoned) => poisoned.into_inner().clear(),
    }
}

/// Stand-alone registry for host tests (the process-wide one above is only
/// used by `JniBackend`).
#[derive(Default)]
pub struct CallbackRegistry {
    callbacks: Mutex<Vec<LowMemoryCallback>>,
}

impl CallbackRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, callback: Box<dyn Fn() + Send + Sync>) -> usize {
        let mut guard = self.callbacks.lock().unwrap();
        guard.push(Arc::from(callback));
        guard.len()
    }

    pub fn count(&self) -> usize {
        self.callbacks.lock().unwrap().len()
    }

    pub fn dispatch(&self) -> usize {
        let callbacks: Vec<LowMemoryCallback> = self.callbacks.lock().unwrap().clone();
        let ran = callbacks.len();
        for callback in callbacks {
            callback();
        }
        ran
    }
}
