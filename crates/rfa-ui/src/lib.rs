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
pub mod real_mode;
pub mod search;
pub mod seed;
pub mod store;
pub mod vm;

/// Android entry point required by Slint's `backend-android-activity-06`
/// backend (manifest-only `android.app.NativeActivity` loads `librfa_ui.so`
/// and calls `android_main`).
#[cfg(target_os = "android")]
#[allow(unsafe_code, improper_ctypes_definitions)]
#[unsafe(no_mangle)]
pub extern "C" fn android_main(app: slint::android::AndroidApp) {
    // Keep the linked rfa-android JNI exports alive in librfa_ui.so.
    rfa_android::link_jni_exports();
    let vm = app.vm_as_ptr();
    let activity = app.activity_as_ptr();
    // SAFETY: `vm` and `activity` are valid JNI pointers supplied by
    // android-activity's AndroidApp for the lifetime of this function (the
    // Activity reference outlives android_main's bootstrap call).
    if let Err(error) = unsafe { rfa_android::init_from_android(vm, activity) } {
        eprintln!("rfa-ui: Android JNI bootstrap failed: {error}");
    }
    slint::android::init(app).expect("slint::android::init failed");
    app::run_app().expect("Slint event loop failed");
}

#[cfg(test)]
mod ui_guard_tests {
    #[test]
    fn ui_has_no_unexpanded_slint_placeholders() {
        for (name, src) in [
            ("browser.slint", include_str!("../ui/browser.slint")),
            ("preview.slint", include_str!("../ui/preview.slint")),
            ("sidebar.slint", include_str!("../ui/sidebar.slint")),
            ("home.slint", include_str!("../ui/home.slint")),
            ("collections.slint", include_str!("../ui/collections.slint")),
            ("settings.slint", include_str!("../ui/settings.slint")),
            ("ferry.slint", include_str!("../ui/ferry.slint")),
        ] {
            for marker in ["\"{pane.", "\"{node.", "\"{root.", "\"{self."] {
                assert!(
                    !src.contains(marker),
                    "{name} contains unexpanded Slint placeholder {marker}"
                );
            }
        }
    }

    #[test]
    fn icons_include_operations_icons_referenced_by_vm() {
        let icons = include_str!("../ui/icons.slint");
        for name in ["layers", "history"] {
            assert!(
                icons.contains(&format!("name == \"{name}\"")),
                "missing icon {name}"
            );
        }
    }
}
