//! WP-1 S4 spike: JNI round trip, string echo, and file-descriptor hand-off.
//!
//! Reference only: the real bridge is WP-8 (`rfa-android` + Kotlin shim).
//! The `Java_dev_rustyfiles_spike_s4_BridgeSpike_*` exports are compile- and
//! link-checked for `aarch64-linux-android`; runtime JNI cost and SAF timings
//! require a device and are not measured here.

use jni::objects::{JClass, JString};
use jni::sys::{jint, jlong};
use jni::{EnvUnowned, JNIEnv};

/// Pure transform used by `nativeRoundTrip`: `x * 31 + 7` (wrapping).
pub fn round_trip_value(x: i32) -> i32 {
    x.wrapping_mul(31).wrapping_add(7)
}

/// Sum helper exposed to Java as a primitive-array-free check in tests.
pub fn sum_i32(values: &[i32]) -> i64 {
    values.iter().map(|v| i64::from(*v)).sum()
}

/// Extracts an entry display name from a SAF document URI without allocating:
/// returns the byte range after the last `%2F` / `%2f` / `/` in the URI path.
pub fn saf_display_name_range(uri: &str) -> (usize, usize) {
    let bytes = uri.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'/' {
            start = i + 1;
            i += 1;
        } else if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && bytes[i + 1] == b'2'
            && (bytes[i + 2] == b'F' || bytes[i + 2] == b'f')
        {
            start = i + 3;
            i += 3;
        } else {
            i += 1;
        }
    }
    (start, bytes.len())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_rustyfiles_spike_s4_BridgeSpike_nativeRoundTrip(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    x: jint,
) -> jint {
    round_trip_value(x)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_rustyfiles_spike_s4_BridgeSpike_nativeEcho<'caller>(
    mut unowned_env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    input: JString<'caller>,
) -> JString<'caller> {
    let outcome = unowned_env.with_env(|env| -> Result<_, jni::errors::Error> {
        let text: String = input.to_string();
        let reply = format!("echo:{text}");
        JString::from_str(env, reply)
    });
    outcome.resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// Reads up to 64 KiB from a raw fd handed over by Java, then closes the fd.
/// Returns bytes read, or `-errno` on a read error. Ownership of `fd` transfers
/// to Rust, matching `ParcelFileDescriptor.detachFd()` on the Java side.
#[cfg(target_os = "linux")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_rustyfiles_spike_s4_BridgeSpike_nativeReadAllFd(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    fd: jint,
) -> jlong {
    let mut buf = [0u8; 65_536];
    let mut total = 0usize;
    loop {
        // SAFETY: `fd` is an open descriptor whose ownership Java detached to us,
        // and `buf[total..]` is a valid writable slice for the requested length.
        let n = unsafe {
            libc::read(
                fd,
                buf.as_mut_ptr().add(total).cast(),
                buf.len() - total,
            )
        };
        if n < 0 {
            let err = std::io::Error::last_os_error();
            let code = err.raw_os_error().unwrap_or(libc::EIO);
            // SAFETY: closing the transferred descriptor exactly once on error.
            unsafe { libc::close(fd) };
            return -(code as jlong);
        }
        if n == 0 {
            break;
        }
        total += n as usize;
        if total == buf.len() {
            break;
        }
    }
    // SAFETY: closing the transferred descriptor exactly once on success.
    unsafe { libc::close(fd) };
    total as jlong
}

#[cfg(not(target_os = "linux"))]
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_rustyfiles_spike_s4_BridgeSpike_nativeReadAllFd(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    _fd: jint,
) -> jlong {
    -libc_stub::ENOSYS
}

#[cfg(not(target_os = "linux"))]
mod libc_stub {
    pub const ENOSYS: i64 = 38;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_transform_matches_java_expectation() {
        assert_eq!(round_trip_value(0), 7);
        assert_eq!(round_trip_value(1), 38);
        assert_eq!(round_trip_value(-1), -24);
        assert_eq!(sum_i32(&[1, 2, 3, 4]), 10);
    }

    #[test]
    fn saf_uri_display_name_ranges() {
        let primary = "content://com.android.externalstorage.documents/tree/primary%3ADocuments/document/primary%3ADocuments%2FReport%202026.pdf";
        let (s, e) = saf_display_name_range(primary);
        assert_eq!(&primary[s..e], "Report%202026.pdf");
        let nested = "content://com.android.externalstorage.documents/document/primary%3ADCIM/photo.jpg";
        let (s, e) = saf_display_name_range(nested);
        assert_eq!(&nested[s..e], "photo.jpg");
        let (s, e) = saf_display_name_range("plain.txt");
        assert_eq!(&"plain.txt"[s..e], "plain.txt");
    }
}
