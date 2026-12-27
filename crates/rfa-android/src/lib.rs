//! JNI bridge and Android platform backend for RustyFiles for Android (WP-8).
//!
//! The crate has two layers:
//!
//! 1. A testable, JNI-free core: [`bridge::AndroidBridge`] implements the
//!    `rfa-api` Android traits (`VolumeProvider`, `SafBridge`, `MediaBridge`,
//!    `JobHost`, `Platform`) over the [`native::NativeBackend`] capability
//!    trait; [`shell::Shell`] implements permission/picker/keyboard/clipboard/
//!    share helpers over [`shell::ShellBackend`].
//! 2. The Android JNI layer ([`jni_backend`]): a cached `JavaVM`, one tracked
//!    global reference to the Java shim class `dev.rustyfiles.android.Bridge`
//!    (see [`global_ref`]), exception clearing and mapping ([`exception`]), and
//!    the `JNI_OnLoad` / `Java_dev_rustyfiles_android_Bridge_*` exports.
//!
//! The wire format between Rust and the Java shim lives in [`codec`] and is
//! unit-tested on the host. All `unsafe` blocks carry a `// SAFETY:` comment.

pub mod bridge;
pub mod callbacks;
pub mod codec;
pub mod events;
pub mod exception;
pub mod global_ref;
pub mod jni_backend;
pub mod native;
pub mod shell;

pub use bridge::{AndroidBridge, DEFAULT_SAF_PAGE_SIZE};
pub use callbacks::{dispatch_low_memory, register_low_memory};
pub use events::{EventBus, ShellEvent};
pub use global_ref::{GLOBAL_REFS, RefCounters};
pub use jni_backend::{
    JniBackend, all_files_access, cache_dir, external_storage_dir, files_dir, init_from_android,
    jvm_attached, link_jni_exports, open_all_files_settings,
};
pub use native::{KeystoreCredential, ListPage, ListRecord, NativeBackend};
pub use shell::{AccessState, Shell, ShellBackend};
