//! Android JNI implementation of [`NativeBackend`]/[`ShellBackend`] and the
//! native exports called by the Java shim `dev.rustyfiles.android.Bridge`.
//!
//! Global reference discipline:
//! - `JNI_OnLoad` caches the `JavaVM` (not a reference).
//! - `nativeInit` caches **one** global reference to the `Bridge` class in
//!   `BRIDGE_CLASS`, wrapped in [`TrackedGlobalRef`]; a second `nativeInit`
//!   replaces it (the old reference is released and counted), and
//!   `nativeShutdown` releases it.
//! - All Java strings/arrays are local references that die when the enclosing
//!   native call returns; nothing else is promoted to a global reference.

use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};

use jni::objects::{JByteArray, JClass, JObject, JString, JValue, JValueOwned};
use jni::sys::{JNI_VERSION_1_6, jint, jlong, jstring};
use jni::{JNIEnv, JavaVM};
use rfa_api::{Bitmap, FsError, JobId, Kind, Mode, OwnedFd, Volume, VolumeProvider};

use crate::bridge::AndroidBridge;
use crate::callbacks;
use crate::codec;
use crate::events::{ShellEvent, global_events};
use crate::exception::{guarded, map_java_exception};
use crate::global_ref::{GLOBAL_REFS, TrackedGlobalRef};
use crate::native::{ListPage, ListRecord, NativeBackend};
use crate::shell::{Shell, ShellBackend};

static VM: OnceLock<JavaVM> = OnceLock::new();
static BRIDGE_CLASS: OnceLock<Mutex<Option<TrackedGlobalRef>>> = OnceLock::new();

fn class_slot() -> &'static Mutex<Option<TrackedGlobalRef>> {
    BRIDGE_CLASS.get_or_init(|| Mutex::new(None))
}

fn bridge_class() -> Result<jni::objects::GlobalRef, FsError> {
    let guard = class_slot()
        .lock()
        .map_err(|_| FsError::Other("bridge class cache poisoned".into()))?;
    match guard.as_ref() {
        Some(tracked) => Ok(tracked.inner().clone()),
        None => Err(FsError::Unsupported),
    }
}

fn attached<R>(f: impl FnOnce(&mut JNIEnv<'_>) -> Result<R, FsError>) -> Result<R, FsError> {
    let vm = VM.get().ok_or(FsError::Unsupported)?;
    let mut guard = vm
        .attach_current_thread()
        .map_err(|e| FsError::Other(format!("jni attach failed: {e}").into()))?;
    // Threads the VM already attached keep local references until they return
    // to Java, so each call frees its own.
    guard
        .with_local_frame(16, |env| Ok::<_, jni::errors::Error>(f(env)))
        .unwrap_or_else(|error| Err(FsError::Other(format!("jni error: {error}").into())))
}

/// Clears the pending Java exception (if any) and maps it to an `FsError`.
fn take_java_exception(env: &mut JNIEnv<'_>) -> FsError {
    let mut class_name = String::new();
    let mut message = String::new();
    let throwable = env.exception_occurred();
    // Almost no JNI function may be called while an exception is pending, so
    // clear it before asking the throwable about itself.
    let _ = env.exception_clear();
    if let Ok(throwable) = throwable
        && !throwable.is_null()
    {
        if let Ok(class) = env.get_object_class(&throwable)
            && let Ok(value) = env.call_method(&class, "getName", "()Ljava/lang/String;", &[])
            && let Ok(obj) = value.l()
            && !obj.is_null()
            && let Ok(text) = env.get_string(&JString::from(obj))
        {
            class_name = text.into();
        }
        if let Ok(value) = env.call_method(&throwable, "getMessage", "()Ljava/lang/String;", &[])
            && let Ok(obj) = value.l()
            && !obj.is_null()
            && let Ok(text) = env.get_string(&JString::from(obj))
        {
            message = text.into();
        }
    }
    // Anything raised while inspecting the throwable is discarded too.
    let _ = env.exception_clear();
    map_java_exception(&class_name, &message)
}

/// Runs one JNI closure; Java exceptions are cleared and mapped, other JNI
/// errors become `FsError::Other`.
fn jni_call<R>(
    env: &mut JNIEnv<'_>,
    f: impl FnOnce(&mut JNIEnv<'_>) -> jni::errors::Result<R>,
) -> Result<R, FsError> {
    match f(env) {
        Ok(value) => Ok(value),
        Err(jni::errors::Error::JavaException) => Err(take_java_exception(env)),
        Err(error) => Err(FsError::Other(format!("jni error: {error}").into())),
    }
}

enum Arg<'a> {
    Str(&'a str),
    Int(jint),
    Long(jlong),
    Bool(bool),
}

fn call_static_raw<R>(
    method: &str,
    sig: &str,
    args: &[Arg<'_>],
    finish: impl FnOnce(&mut JNIEnv<'_>, JValueOwned<'_>) -> jni::errors::Result<R>,
) -> Result<R, FsError> {
    let class = bridge_class()?;
    attached(|env| {
        let class_ref: &JClass<'_> = class.as_obj().into();
        jni_call(env, |env| {
            let mut objects: Vec<JObject<'_>> = Vec::new();
            let string_args = args.iter().filter(|a| matches!(a, Arg::Str(_))).count();
            objects.reserve(string_args);
            for arg in args {
                if let Arg::Str(text) = arg {
                    objects.push(JObject::from(env.new_string(*text)?));
                }
            }
            let mut values: Vec<JValue<'_, '_>> = Vec::with_capacity(args.len());
            let mut next_object = 0usize;
            for arg in args {
                match arg {
                    Arg::Str(_) => {
                        values.push(JValue::Object(&objects[next_object]));
                        next_object += 1;
                    }
                    Arg::Int(value) => values.push(JValue::Int(*value)),
                    Arg::Long(value) => values.push(JValue::Long(*value)),
                    Arg::Bool(value) => values.push(JValue::Bool(if *value { 1 } else { 0 })),
                }
            }
            let result = env.call_static_method(class_ref, method, sig, &values)?;
            finish(env, result)
        })
    })
}

fn call_string(method: &str, sig: &str, args: &[Arg<'_>]) -> Result<String, FsError> {
    call_static_raw(method, sig, args, |env, value| {
        let obj = value.l()?;
        if obj.is_null() {
            return Ok(String::new());
        }
        let jstr = JString::from(obj);
        let text = env.get_string(&jstr)?;
        Ok(text.into())
    })
}

fn call_bool(method: &str, sig: &str, args: &[Arg<'_>]) -> Result<bool, FsError> {
    call_static_raw(method, sig, args, |_env, value| value.z())
}

fn call_int(method: &str, sig: &str, args: &[Arg<'_>]) -> Result<jint, FsError> {
    call_static_raw(method, sig, args, |_env, value| value.i())
}

fn call_long(method: &str, sig: &str, args: &[Arg<'_>]) -> Result<jlong, FsError> {
    call_static_raw(method, sig, args, |_env, value| value.j())
}

fn call_void(method: &str, sig: &str, args: &[Arg<'_>]) -> Result<(), FsError> {
    call_static_raw(method, sig, args, |_env, value| value.v())
}

fn call_optional_string(method: &str, sig: &str, args: &[Arg<'_>]) -> Option<String> {
    call_static_raw(method, sig, args, |env, value| {
        let obj = value.l()?;
        if obj.is_null() {
            return Ok(None);
        }
        let jstr = JString::from(obj);
        let text = env.get_string(&jstr)?;
        Ok(Some(text.into()))
    })
    .ok()
    .flatten()
}

fn clamp_i64(value: u64) -> jlong {
    value.min(i64::MAX as u64) as jlong
}

/// The JNI-backed Android implementation. Zero-sized: the `JavaVM`, cached
/// class reference and callback registry are process-wide.
#[derive(Clone, Copy, Debug, Default)]
pub struct JniBackend;

impl NativeBackend for JniBackend {
    fn volumes(&self) -> Result<Vec<Volume>, FsError> {
        let text = call_string("volumes", "()Ljava/lang/String;", &[])?;
        codec::decode_volumes(&text)
    }

    fn saf_list_open(&self, tree: &str, document: &str) -> Result<i64, FsError> {
        call_long(
            "safListOpen",
            "(Ljava/lang/String;Ljava/lang/String;)J",
            &[Arg::Str(tree), Arg::Str(document)],
        )
    }

    fn saf_list_page(&self, session: i64, limit: u32) -> Result<ListPage, FsError> {
        let limit = jint::try_from(limit).unwrap_or(jint::MAX).max(1);
        let text = call_string(
            "safListPage",
            "(JI)Ljava/lang/String;",
            &[Arg::Long(session), Arg::Int(limit)],
        )?;
        codec::decode_page(&text)
    }

    fn saf_list_close(&self, session: i64) {
        let _ = call_void("safListClose", "(J)V", &[Arg::Long(session)]);
    }

    fn saf_stat(&self, tree: &str, document: &str) -> Result<ListRecord, FsError> {
        let text = call_string(
            "safStat",
            "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            &[Arg::Str(tree), Arg::Str(document)],
        )?;
        codec::decode_stat(&text)
    }

    fn saf_open_fd(&self, uri: &str, mode: Mode) -> Result<OwnedFd, FsError> {
        let fd = call_int(
            "safOpenFd",
            "(Ljava/lang/String;Ljava/lang/String;)I",
            &[Arg::Str(uri), Arg::Str(codec::mode_wire(mode))],
        )?;
        Ok(OwnedFd(fd))
    }

    fn saf_create(
        &self,
        tree: &str,
        parent: &str,
        name: &str,
        kind: Kind,
    ) -> Result<String, FsError> {
        call_string(
            "safCreate",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Z)Ljava/lang/String;",
            &[
                Arg::Str(tree),
                Arg::Str(parent),
                Arg::Str(name),
                Arg::Bool(kind == Kind::Dir),
            ],
        )
    }

    fn saf_rename(&self, tree: &str, document: &str, new_name: &str) -> Result<String, FsError> {
        call_string(
            "safRename",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            &[Arg::Str(tree), Arg::Str(document), Arg::Str(new_name)],
        )
    }

    fn saf_remove(&self, tree: &str, document: &str) -> Result<(), FsError> {
        call_void(
            "safRemove",
            "(Ljava/lang/String;Ljava/lang/String;)V",
            &[Arg::Str(tree), Arg::Str(document)],
        )
    }

    fn media_thumbnail(&self, uri: &str, max_px: u32) -> Option<Bitmap> {
        let max_px = jint::try_from(max_px).unwrap_or(jint::MAX).max(1);
        let bytes = call_static_raw(
            "mediaThumbnail",
            "(Ljava/lang/String;I)[B",
            &[Arg::Str(uri), Arg::Int(max_px)],
            |env, value| {
                let obj = value.l()?;
                if obj.is_null() {
                    return Ok(None);
                }
                let array = JByteArray::from(obj);
                let bytes = env.convert_byte_array(&array)?;
                Ok(Some(bytes))
            },
        )
        .ok()
        .flatten()?;
        // Java returns encoded JPEG bytes; dimensions are unknown without a
        // second JNI call, so the contract's 1x1 placeholder is used.
        Bitmap::new_encoded(1, 1, bytes)
    }

    fn job_started(&self, id: JobId, title: &str) {
        let _ = call_void(
            "jobStarted",
            "(JLjava/lang/String;)V",
            &[Arg::Long(clamp_i64(id.0)), Arg::Str(title)],
        );
    }

    fn job_progress(&self, id: JobId, done: u64, total: u64) {
        let _ = call_void(
            "jobProgress",
            "(JJJ)V",
            &[
                Arg::Long(clamp_i64(id.0)),
                Arg::Long(clamp_i64(done)),
                Arg::Long(clamp_i64(total)),
            ],
        );
    }

    fn job_finished(&self, id: JobId) {
        let _ = call_void("jobFinished", "(J)V", &[Arg::Long(clamp_i64(id.0))]);
    }

    fn on_low_memory(&self, callback: Box<dyn Fn() + Send + Sync>) {
        callbacks::register_low_memory(callback);
    }

    // --- Keystore (WP-13) ---
    // Stubs: the Java-side Android Keystore bridge methods are wired up in
    // WP-8's Java `Bridge` class. These JNI calls are placeholders returning
    // "not yet implemented" until the Java side is connected.
    fn keystore_store(
        &self,
        _handle_id: &str,
        _handle_label: &str,
        _handle_username: &str,
        _password: Option<&str>,
        _private_key_pem: Option<&str>,
        _private_key_passphrase: Option<&str>,
    ) -> Result<(), FsError> {
        Err(FsError::Other(
            "keystore store not yet implemented on NativeBackend".into(),
        ))
    }

    fn keystore_retrieve(
        &self,
        _handle_id: &str,
    ) -> Result<(Option<String>, Option<String>, Option<String>), FsError> {
        Err(FsError::Other(
            "keystore retrieve not yet implemented on NativeBackend".into(),
        ))
    }

    fn keystore_delete(&self, _handle_id: &str) -> Result<(), FsError> {
        Err(FsError::Other(
            "keystore delete not yet implemented on NativeBackend".into(),
        ))
    }

    fn keystore_list(&self) -> Result<Vec<(String, String, String)>, FsError> {
        Err(FsError::Other(
            "keystore list not yet implemented on NativeBackend".into(),
        ))
    }

    fn keystore_exists(&self, _handle_id: &str) -> Result<bool, FsError> {
        Err(FsError::Other(
            "keystore exists not yet implemented on NativeBackend".into(),
        ))
    }
}

impl ShellBackend for JniBackend {
    fn all_files_access(&self) -> bool {
        call_bool("allFilesAccess", "()Z", &[]).unwrap_or(false)
    }

    fn open_all_files_settings(&self) {
        let _ = call_void("openAllFilesSettings", "()V", &[]);
    }

    fn pick_tree(&self) {
        let _ = call_void("pickTree", "()V", &[]);
    }

    fn persisted_tree_uris(&self) -> Vec<String> {
        call_string("persistedTreeUris", "()Ljava/lang/String;", &[])
            .ok()
            .and_then(|text| codec::decode_string_list(&text).ok())
            .unwrap_or_default()
    }

    fn has_tree_grant(&self, uri: &str) -> bool {
        call_bool("hasTreeGrant", "(Ljava/lang/String;)Z", &[Arg::Str(uri)]).unwrap_or(false)
    }

    fn release_tree_grant(&self, uri: &str) -> bool {
        call_bool(
            "releaseTreeGrant",
            "(Ljava/lang/String;)Z",
            &[Arg::Str(uri)],
        )
        .unwrap_or(false)
    }

    fn keyboard_show(&self) {
        let _ = call_void("keyboardShow", "()V", &[]);
    }

    fn keyboard_hide(&self) {
        let _ = call_void("keyboardHide", "()V", &[]);
    }

    fn keyboard_commit_text(&self, text: &str) {
        let _ = call_void(
            "keyboardCommitText",
            "(Ljava/lang/String;)V",
            &[Arg::Str(text)],
        );
    }

    fn clipboard_set_text(&self, text: &str) -> bool {
        call_bool(
            "clipboardSetText",
            "(Ljava/lang/String;)Z",
            &[Arg::Str(text)],
        )
        .unwrap_or(false)
    }

    fn clipboard_get_text(&self) -> Option<String> {
        call_optional_string("clipboardGetText", "()Ljava/lang/String;", &[])
    }

    fn open_file(&self, path: &str, mime: &str) -> bool {
        call_bool(
            "openFile",
            "(Ljava/lang/String;Ljava/lang/String;)Z",
            &[Arg::Str(path), Arg::Str(mime)],
        )
        .unwrap_or(false)
    }
}

// ---------------------------------------------------------------------------
// Native exports
// ---------------------------------------------------------------------------

/// Called by the JVM when `System.loadLibrary("rfa_android")` runs. Caches the
/// `JavaVM`; the class global ref is taken in `nativeInit` from the actual
/// `Bridge` class (avoiding class-loader lookup issues in `JNI_OnLoad`).
#[unsafe(no_mangle)]
pub extern "system" fn JNI_OnLoad(vm: JavaVM, _reserved: *mut c_void) -> jint {
    let _ = VM.set(vm);
    JNI_VERSION_1_6
}

/// Caches/replaces the single tracked global reference to `Bridge.class`.
/// Returns 0 on success, -1 if the JVM refused the reference.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_rustyfiles_android_Bridge_nativeInit(
    env: JNIEnv<'_>,
    class: JClass<'_>,
) -> jint {
    guarded(-1, || {
        let tracked = match TrackedGlobalRef::new(&env, &class) {
            Ok(tracked) => tracked,
            Err(_) => {
                let _ = env.exception_clear();
                return -1;
            }
        };
        match class_slot().lock() {
            Ok(mut guard) => {
                *guard = Some(tracked); // drops (and releases) any previous class ref
                0
            }
            Err(_) => -1,
        }
    })
}

/// Releases the cached class reference (used by tests/tools; the app keeps it
/// for the process lifetime).
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_rustyfiles_android_Bridge_nativeShutdown(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) {
    guarded((), || {
        if let Ok(mut guard) = class_slot().lock() {
            *guard = None;
        }
    })
}

/// Live JNI global references held by this crate (audit hook).
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_rustyfiles_android_Bridge_nativeGlobalRefs(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jint {
    guarded(-1, || GLOBAL_REFS.live() as jint)
}

/// Runs every registered low-memory callback (called from
/// `Activity.onTrimMemory`/`onLowMemory` via `Bridge.lowMemory()`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_rustyfiles_android_Bridge_nativeOnLowMemory(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jint {
    guarded(0, || callbacks::dispatch_low_memory() as jint)
}

fn jstring_arg(env: &mut JNIEnv<'_>, value: &JString<'_>) -> Option<String> {
    match env.get_string(value) {
        Ok(text) => Some(text.into()),
        Err(_) => {
            let _ = env.exception_clear();
            None
        }
    }
}

/// SAF tree picker result (`uri` already has a persisted read/write grant).
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_rustyfiles_android_Bridge_nativeOnTreePicked(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    uri: JString<'_>,
) {
    guarded((), || {
        if let Some(uri) = jstring_arg(&mut env, &uri) {
            global_events().emit(ShellEvent::TreePicked(uri));
        }
    })
}

/// A persisted tree grant was released or detected as revoked.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_rustyfiles_android_Bridge_nativeOnTreeRevoked(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    uri: JString<'_>,
) {
    guarded((), || {
        if let Some(uri) = jstring_arg(&mut env, &uri) {
            global_events().emit(ShellEvent::TreeRevoked(uri));
        }
    })
}

/// Text committed by the soft keyboard / input method.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_rustyfiles_android_Bridge_nativeOnTextCommitted(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    text: JString<'_>,
) {
    guarded((), || {
        if let Some(text) = jstring_arg(&mut env, &text) {
            global_events().emit(ShellEvent::TextCommitted(text));
        }
    })
}

fn self_test_report() -> String {
    let bridge = AndroidBridge::new(JniBackend);
    let volumes = bridge.volumes();
    let shell = Shell::new(JniBackend, global_events().clone());
    let access = shell.access_state();
    let mut out = String::new();
    out.push_str("RustyFiles WP-8 bridge self-test\n");
    out.push_str(&format!("volumes: {}\n", volumes.len()));
    for volume in &volumes {
        out.push_str(&format!(
            "  - {} [{}] {:?}\n",
            volume.id, volume.label, volume.kind
        ));
    }
    out.push_str(&format!(
        "storage access: {:?} ({})\n",
        access,
        access.explanation()
    ));
    out.push_str(&format!(
        "persisted tree grants: {}\n",
        shell.backend().persisted_tree_uris().len()
    ));
    out.push_str(&format!(
        "JNI global refs: live={} created={} deleted={}\n",
        GLOBAL_REFS.live(),
        GLOBAL_REFS.created(),
        GLOBAL_REFS.deleted()
    ));
    out.push_str(&format!(
        "low-memory callbacks registered: {}",
        callbacks::low_memory_callback_count()
    ));
    out
}

/// Minimal on-device harness shown by `MainActivity` (no device available in
/// WP-8; compiled and link-checked only).
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_rustyfiles_android_Bridge_nativeSelfTest(
    env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jstring {
    guarded(std::ptr::null_mut(), || {
        match env.new_string(self_test_report()) {
            Ok(text) => text.into_raw(),
            Err(_) => {
                let _ = env.exception_clear();
                std::ptr::null_mut()
            }
        }
    })
}
