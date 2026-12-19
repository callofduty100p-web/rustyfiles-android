package dev.rustyfiles.spike.s4;

import android.os.ParcelFileDescriptor;
import java.io.File;
import java.io.IOException;

/**
 * WP-1 S4 spike Java side (reference only, NOT the WP-8 bridge/shim).
 * Load with System.loadLibrary("s4_bridge") from the app's native lib dir.
 */
public final class BridgeSpike {
    static {
        System.loadLibrary("s4_bridge");
    }

    public static native int nativeRoundTrip(int x);

    public static native String nativeEcho(String input);

    /**
     * Reads up to 64 KiB from a raw fd and closes it. Returns bytes read, or
     * -errno if read(2) failed. Ownership of the fd passes to Rust.
     */
    public static native long nativeReadAllFd(int fd);

    private BridgeSpike() {}

    /** Expected result of nativeRoundTrip; mirrors round_trip_value() in Rust. */
    public static int expectedRoundTrip(int x) {
        return x * 31 + 7;
    }

    /**
     * Fd hand-off sanity check: detach a read-only file descriptor and let Rust
     * read it to EOF and close it.
     */
    public static long readFileViaFd(File file) throws IOException {
        ParcelFileDescriptor pfd =
                ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY);
        try {
            int raw = pfd.detachFd(); // Java must not close raw afterwards; Rust owns it.
            return nativeReadAllFd(raw);
        } finally {
            pfd.close(); // No-op after detachFd(); safe if open() succeeded.
        }
    }
}
