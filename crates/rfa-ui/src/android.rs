//! Android JNI glue for storage access.
//!
//! `android_main` hands us the `AndroidApp` (JavaVM + Activity global ref). We
//! keep the raw VM pointer and the Activity jobject in process-wide statics and
//! call the static `dev.rustyfiles.android.Bridge` helpers on the Java side:
//!
//! * `attachUi(Activity)` stores the Activity in `Bridge.activity` without
//!   requiring the optional WP-8 `librfa_android.so`.
//! * `allFilesAccess()` checks `Environment.isExternalStorageManager()`.
//! * `openAllFilesSettings()` opens the system "All files access" screen for
//!   this package.
//!
//! Only compiled for `target_os = "android"`; host builds use the in-memory
//! demo seed or unit tests over `storage.rs`.

#![allow(unsafe_code)]

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use jni::objects::{JClass, JObject, JValue};
use jni::sys::jobject;
use jni::{JNIEnv as Env, JavaVM};
use slint::android::AndroidApp;

const BRIDGE_CLASS: &str = "dev/rustyfiles/android/Bridge";

static VM: OnceLock<JavaVM> = OnceLock::new();
static ACTIVITY: AtomicUsize = AtomicUsize::new(0);

/// Remember the JavaVM/Activity pointers for later JNI calls.
pub fn init(app: &AndroidApp) {
    // SAFETY: `AndroidApp::vm_as_ptr` returns a valid JavaVM pointer for the
    // lifetime of the process; JavaVM::from_raw only checks for NULL.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    if let Ok(vm) = vm {
        let _ = VM.set(vm);
    }
    ACTIVITY.store(app.activity_as_ptr() as usize, Ordering::Relaxed);
    attach_activity();
}

fn with_bridge<R>(
    f: impl FnOnce(&mut Env<'_>, &JClass<'_>) -> jni::errors::Result<R>,
) -> Option<R> {
    let vm = VM.get()?;
    let mut guard = vm.attach_current_thread().ok()?;
    let env: &mut Env<'_> = &mut guard;
    attach_on(env);
    let class = env.find_class(BRIDGE_CLASS).ok()?;
    match f(env, &class) {
        Ok(value) => Some(value),
        Err(_) => {
            let _ = env.exception_clear();
            None
        }
    }
}

fn attach_on(env: &mut Env<'_>) {
    let ptr = ACTIVITY.load(Ordering::Relaxed);
    if ptr == 0 {
        return;
    }
    let Ok(class) = env.find_class(BRIDGE_CLASS) else {
        let _ = env.exception_clear();
        return;
    };
    // SAFETY: the jobject is the activity global ref supplied by
    // android-activity and stays valid while `AndroidApp` lives.
    let activity = unsafe { JObject::from_raw(ptr as jobject) };
    let result = env.call_static_method(
        &class,
        "attachUi",
        "(Landroid/app/Activity;)V",
        &[JValue::Object(&activity)],
    );
    if result.is_err() {
        let _ = env.exception_clear();
    }
}

fn attach_activity() {
    let Some(vm) = VM.get() else { return };
    let Ok(mut guard) = vm.attach_current_thread() else {
        return;
    };
    let env: &mut Env<'_> = &mut guard;
    attach_on(env);
}

/// Whether the app currently holds `MANAGE_EXTERNAL_STORAGE` (or is pre-API 30).
pub fn all_files_access() -> bool {
    with_bridge(|env, class| {
        let value = env.call_static_method(class, "allFilesAccess", "()Z", &[])?;
        value.z()
    })
    .unwrap_or(false)
}

/// Open the system "All files access" screen for this package.
pub fn open_all_files_settings() {
    with_bridge(|env, class| {
        let _ = env.call_static_method(class, "openAllFilesSettings", "()V", &[])?;
        Ok(())
    });
}

/// Primary shared-storage root browsable with all-files access.
pub fn primary_storage_root() -> PathBuf {
    PathBuf::from("/storage/emulated/0")
}
