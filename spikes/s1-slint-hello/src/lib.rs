//! WP-1 S1 spike: minimal Slint "hello world" with a LineEdit (IME text entry), a tap
//! counter and an entered-text echo. Reference only, never merged into app crates.
//!
//! The Android entry point is `android_main` (required by Slint's
//! `backend-android-activity-06` backend, which wraps `android-activity` 0.6 /
//! `NativeActivity`). The same `.slint` UI is compiled on every target so host
//! `cargo check` validates the markup.

slint::slint! {
    #[edition = "1.19"]
    import { VerticalBox, Button, LineEdit } from "std-widgets.slint";

    export component MainWindow inherits Window {
        title: "RFA S1 Hello";
        preferred-width: 360px;
        preferred-height: 640px;
        background: #1b1b1d;

        in-out property <int> taps: 0;
        in-out property <string> typed: "";
        in-out property <string> committed: "";
        callback submit(string);

        VerticalBox {
            padding: 24px;
            spacing: 12px;
            alignment: start;

            Text {
                text: "RustyFiles S1";
                color: #f4efe8;
                font-size: 24px;
            }
            Text {
                text: "taps: " + root.taps;
                color: #e8622c;
                font-size: 18px;
            }
            LineEdit {
                placeholder-text: "Type a name, then press Enter";
                text <=> root.typed;
                edited(text) => { root.typed = text; }
                accepted(text) => {
                    root.committed = text;
                    root.submit(text);
                }
            }
            Button {
                text: "Tap me";
                clicked => { root.taps += 1; }
            }
            Button {
                text: "Commit typed text";
                clicked => {
                    root.committed = root.typed;
                    root.submit(root.typed);
                }
            }
            Text {
                text: root.committed == "" ? "(entered text will show here)" : "Entered: " + root.committed;
                color: #f4efe8;
                wrap: word-wrap;
            }
        }
    }
}

/// Shared callback wiring used by the Android entry point. Kept outside the
/// `cfg(target_os = "android")` block so host builds type-check it too.
#[allow(dead_code)]
pub fn wire(window: &MainWindow) {
    window.on_submit(|text| {
        // Log to logcat via stderr on Android; a real app would route this to the engine.
        eprintln!("s1: submitted text ({} chars)", text.chars().count());
    });
}

#[cfg(target_os = "android")]
mod android_entry {
    use super::*;

    #[unsafe(no_mangle)]
    pub extern "C" fn android_main(app: slint::android::AndroidApp) {
        slint::android::init(app).expect("slint::android::init failed");
        let window = MainWindow::new().expect("MainWindow::new failed");
        wire(&window);
        window.run().expect("Slint event loop failed");
    }
}
