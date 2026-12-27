//! Global JNI reference accounting.
//!
//! The bridge keeps exactly **one** process-lifetime global reference: the
//! `dev.rustyfiles.android.Bridge` class cached by `nativeInit`. Every other
//! Java object is a local reference scoped to one JNI call (the JVM frees
//! them when the native method returns; no local ref escapes into Rust
//! state). `TrackedGlobalRef` wraps `jni::objects::GlobalRef` so creation and
//! release are counted, and `nativeGlobalRefs()` exposes the live count for
//! audit/self-test. The audit command in `docs/wp/WP-8.md` checks that
//! `new_global_ref` appears only in this module.

use std::sync::atomic::{AtomicUsize, Ordering};

use jni::JNIEnv;
use jni::objects::{GlobalRef, JObject};

/// Counters for JNI global references (lock-free).
#[derive(Debug, Default)]
pub struct RefCounters {
    created: AtomicUsize,
    deleted: AtomicUsize,
    live: AtomicUsize,
}

impl RefCounters {
    pub const fn new() -> Self {
        Self {
            created: AtomicUsize::new(0),
            deleted: AtomicUsize::new(0),
            live: AtomicUsize::new(0),
        }
    }

    pub fn on_created(&self) {
        self.created.fetch_add(1, Ordering::SeqCst);
        self.live.fetch_add(1, Ordering::SeqCst);
    }

    pub fn on_deleted(&self) {
        self.deleted.fetch_add(1, Ordering::SeqCst);
        self.live.fetch_sub(1, Ordering::SeqCst);
    }

    pub fn created(&self) -> usize {
        self.created.load(Ordering::SeqCst)
    }

    pub fn deleted(&self) -> usize {
        self.deleted.load(Ordering::SeqCst)
    }

    pub fn live(&self) -> usize {
        self.live.load(Ordering::SeqCst)
    }
}

/// Process-wide counters for JNI global references held by this crate.
pub static GLOBAL_REFS: RefCounters = RefCounters::new();

/// A `GlobalRef` whose lifetime is recorded in [`GLOBAL_REFS`].
///
/// `Drop` releases the underlying JNI global reference (via `GlobalRef`'s
/// `Drop`) and decrements the live counter. Cloning the inner `GlobalRef`
/// (Arc bump) does not create a new JNI reference and is not counted.
pub struct TrackedGlobalRef {
    inner: GlobalRef,
    counters: &'static RefCounters,
}

impl TrackedGlobalRef {
    /// Creates a new JNI global reference and counts it as live.
    pub fn new(env: &JNIEnv<'_>, obj: &JObject<'_>) -> jni::errors::Result<Self> {
        let inner = env.new_global_ref(obj)?;
        GLOBAL_REFS.on_created();
        Ok(Self {
            inner,
            counters: &GLOBAL_REFS,
        })
    }

    /// Adopts an already-created `GlobalRef`, counting it as live. Used by the
    /// native-activity bootstrap where the global ref is created through
    /// `JNIEnv::new_global_ref` inside a fallible closure.
    pub fn from_global_ref(inner: GlobalRef) -> Self {
        GLOBAL_REFS.on_created();
        Self {
            inner,
            counters: &GLOBAL_REFS,
        }
    }

    /// Borrows the underlying `GlobalRef` without creating a new JNI ref.
    pub fn inner(&self) -> &GlobalRef {
        &self.inner
    }
}

impl std::fmt::Debug for TrackedGlobalRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrackedGlobalRef")
            .field("live", &self.counters.live())
            .finish()
    }
}

impl Drop for TrackedGlobalRef {
    fn drop(&mut self) {
        self.counters.on_deleted();
    }
}

/// RAII lease for a counted resource; used by tests and by the class cache to
/// guarantee a delete is recorded on every error path.
#[derive(Debug)]
pub struct RefLease<'a> {
    counters: &'a RefCounters,
}

impl<'a> RefLease<'a> {
    pub fn acquire(counters: &'a RefCounters) -> Self {
        counters.on_created();
        Self { counters }
    }
}

impl Drop for RefLease<'_> {
    fn drop(&mut self) {
        self.counters.on_deleted();
    }
}
