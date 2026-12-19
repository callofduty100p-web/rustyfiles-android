//! Shell events pushed from Java to Rust (SAF picker result, grant revoked,
//! IME committed text). The UI/engine subscribes in Rust; the Java shim never
//! owns UI state.

use std::sync::{Arc, Mutex, OnceLock};

/// Events delivered from the Java shim.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShellEvent {
    /// The SAF tree picker returned `uri` and a persistable grant was taken.
    TreePicked(String),
    /// A persisted tree grant was released or is no longer held.
    TreeRevoked(String),
    /// Text committed by the soft keyboard / input method.
    TextCommitted(String),
}

type Listener = Arc<dyn Fn(ShellEvent) + Send + Sync>;

/// Listener list. Callbacks run on the thread that emits the event (the Java
/// UI thread for events coming from the shim), so listeners must hand work to
/// the engine channel rather than block.
#[derive(Default)]
pub struct EventBus {
    listeners: Mutex<Vec<Listener>>,
}

impl EventBus {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a listener. Returns the total number of listeners.
    pub fn subscribe(&self, listener: Box<dyn Fn(ShellEvent) + Send + Sync>) -> usize {
        let mut guard = match self.listeners.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.push(Arc::from(listener));
        guard.len()
    }

    /// Invokes every listener. A panicking listener does not prevent later
    /// listeners from running (the panic is caught and ignored).
    pub fn emit(&self, event: ShellEvent) {
        let listeners: Vec<Listener> = {
            let guard = match self.listeners.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.clone()
        };
        for listener in listeners {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                listener(event.clone());
            }));
            let _ = result;
        }
    }

    pub fn listener_count(&self) -> usize {
        match self.listeners.lock() {
            Ok(guard) => guard.len(),
            Err(poisoned) => poisoned.into_inner().len(),
        }
    }
}

static GLOBAL_EVENTS: OnceLock<Arc<EventBus>> = OnceLock::new();

/// Process-wide event bus used by the JNI callbacks (`nativeOnTreePicked`,
/// `nativeOnTextCommitted`, `Shell::check_tree_grant`).
pub fn global_events() -> &'static Arc<EventBus> {
    GLOBAL_EVENTS.get_or_init(|| Arc::new(EventBus::new()))
}
