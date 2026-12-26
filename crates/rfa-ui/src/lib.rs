// `deny` rather than `forbid`: Slint's generated code emits `#[allow(unsafe_code)]`
// on its internal vtable statics, which `forbid` would reject.
#![deny(unsafe_code)]
//! `rfa-ui`: Slint UI and state for RustyFiles Pro.
//!
//! The prototype in `prototype/` is the visual source of truth. The Rust side
//! owns all data, logic and view-model construction; the `.slint` files are a
//! pure presentation layer driven by the `AppVm` struct.

slint::include_modules!();

/// Palette tokens copied from `prototype/src/index.css`.
pub mod theme {
    /// Theme selector values mirrored in the UI.
    pub const DARK: bool = true;
}

/// Screen-space constants shared by the host shell and screenshot tooling.
pub mod viewport {
    pub const DESKTOP_W: u32 = 1280;
    pub const DESKTOP_H: u32 = 800;
    pub const MOBILE_W: u32 = 412;
    pub const MOBILE_H: u32 = 915;
}

pub mod app;
pub mod logic;
pub mod model;
pub mod ops;
pub mod seed;
pub mod storage;
pub mod store;
pub mod vm;

#[cfg(target_os = "android")]
pub mod android;

/// Android entry point required by Slint's `backend-android-activity-06`
/// backend (manifest-only `android.app.NativeActivity` loads `librfa_ui.so`
/// and calls `android_main`).
#[cfg(target_os = "android")]
#[allow(unsafe_code, improper_ctypes_definitions)]
#[unsafe(no_mangle)]
pub extern "C" fn android_main(app: slint::android::AndroidApp) {
    // Capture the JavaVM/Activity and attach the Java Bridge before Slint
    // consumes the AndroidApp handle.
    crate::android::init(&app);
    let has_all_files = crate::android::all_files_access();
    slint::android::init(app).expect("slint::android::init failed");
    if !has_all_files {
        // First-run onboarding: open the system "All files access" screen.
        // When the user returns, the first UI action re-checks the grant and
        // switches the browser to real device storage.
        crate::android::open_all_files_settings();
    }
    app::run_app().expect("Slint event loop failed");
}
