#![deny(unsafe_code)]
//! WP-1 S2 spike: virtual list over the `rfa-mock` 100k arena with a Slint
//! `Model`, plus an in-app scroll/tap measurement harness for a real device.
//! Reference only, never merged into app crates.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::Model as _;

slint::slint! {
    #[edition = "1.19"]
    import { ListView, Button } from "std-widgets.slint";

    export struct RowData {
        name: string,
        detail: string,
        is_dir: bool,
        hidden: bool,
    }

    export component MainWindow inherits Window {
        title: "RFA S2 100k";
        preferred-width: 400px;
        preferred-height: 720px;
        background: #1b1b1d;

        in property <[RowData]> rows;
        in-out property <length> scroll-y: 0px;
        in-out property <int> taps: 0;
        in-out property <string> status: "ready - press Scroll bench";
        in-out property <string> last-tap: "";

        callback row-activated(int);
        callback run-bench();

        VerticalLayout {
            padding: 12px;
            spacing: 8px;

            HorizontalLayout {
                spacing: 8px;
                Text {
                    text: "S2 100k";
                    color: #f4efe8;
                    font-size: 20px;
                    vertical-alignment: center;
                }
                Button {
                    text: "Scroll bench";
                    clicked => { root.run-bench(); }
                }
            }
            Text { text: root.status; color: #e8622c; font-size: 13px; }
            Text { text: root.last-tap; color: #f4efe8; font-size: 13px; }

            ListView {
                content-y <=> root.scroll-y;
                for row[idx] in root.rows : Rectangle {
                    height: 48px;
                    background: row.is_dir ? #26262a : #1b1b1d;
                    HorizontalLayout {
                        padding-left: 8px;
                        padding-right: 8px;
                        spacing: 8px;
                        Text {
                            text: row.name;
                            color: row.hidden ? #8a8a92 : #f4efe8;
                            font-size: 15px;
                            vertical-alignment: center;
                            overflow: elide;
                        }
                        Text {
                            text: row.detail;
                            color: #a9a9b2;
                            font-size: 12px;
                            vertical-alignment: center;
                            horizontal-alignment: end;
                        }
                    }
                    TouchArea {
                        clicked => {
                            root.taps += 1;
                            root.row-activated(idx);
                        }
                    }
                }
            }
        }
    }
}

pub mod arena;
pub mod model;

pub use model::ArenaModel;

const ROW_HEIGHT: f32 = 48.0;
const BENCH_STEPS: usize = 600;
const BENCH_TICK: Duration = Duration::from_millis(16);

thread_local! {
    static BENCH_TIMER: RefCell<Option<slint::Timer>> = const { RefCell::new(None) };
}

/// Wires the tap and scroll-bench callbacks onto `window`. Shared by the Android
/// entry point and host type-check.
pub fn wire(window: &MainWindow) {
    let weak = window.as_weak();

    window.on_row_activated(move |idx| {
        let started = Instant::now();
        if let Some(w) = weak.upgrade() {
            // Simulates the cheap tap-to-feedback path: update visible state only.
            w.set_last_tap(slint::SharedString::from(format!(
                "tap #{idx} ack in {} us",
                started.elapsed().as_micros()
            )));
        }
        eprintln!(
            "s2: row {idx} tapped, handler {} us",
            started.elapsed().as_micros()
        );
    });

    let weak = window.as_weak();
    window.on_run_bench(move || {
        let Some(w) = weak.upgrade() else { return };
        let rows = w.get_rows().row_count();
        if rows == 0 {
            return;
        }
        let max_scroll = (rows as f32 * ROW_HEIGHT - 600.0).max(0.0);
        let step = (max_scroll / BENCH_STEPS as f32).max(ROW_HEIGHT);
        let samples: Rc<RefCell<Vec<f64>>> = Rc::new(RefCell::new(Vec::with_capacity(BENCH_STEPS)));
        let state = Rc::new(RefCell::new((0usize, 0.0f32, Instant::now())));
        let timer = slint::Timer::default();
        let weak_timer = weak.clone();
        let samples_timer = Rc::clone(&samples);
        let state_timer = Rc::clone(&state);
        timer.start(
            slint::TimerMode::Repeated,
            BENCH_TICK,
            move || {
                let Some(w) = weak_timer.upgrade() else { return };
                let mut st = state_timer.borrow_mut();
                let now = Instant::now();
                let dt_ms = (now - st.2).as_secs_f64() * 1000.0;
                st.2 = now;
                st.0 += 1;
                st.1 += step;
                if st.1 > max_scroll {
                    st.1 = 0.0;
                }
                w.set_scroll_y(st.1);
                if st.0 > 1 {
                    samples_timer.borrow_mut().push(dt_ms);
                }
                if st.0 >= BENCH_STEPS {
                    let mut v = samples_timer.borrow().clone();
                    v.sort_by(|a, b| a.total_cmp(b));
                    let p = |q: f64| -> f64 {
                        if v.is_empty() {
                            0.0
                        } else {
                            v[((v.len() - 1) as f64 * q).round() as usize]
                        }
                    };
                    w.set_status(slint::SharedString::from(format!(
                        "timer ticks n={} p50={:.1}ms p95={:.1}ms (frame time needs gfxinfo)",
                        v.len(),
                        p(0.5),
                        p(0.95)
                    )));
                    drop(st);
                }
            },
        );
        // Keep the running timer alive on the UI thread; a new click replaces it.
        BENCH_TIMER.with(|slot| {
            *slot.borrow_mut() = Some(timer);
        });
    });
}

#[cfg(target_os = "android")]
#[allow(unsafe_code)]
// `#[unsafe(no_mangle)]` is required to export android-activity's `android_main`
// entry symbol; this spike is reference-only and not part of the app crates.
mod android_entry {
    use super::*;
    use rfa_mock::{FOLDER_100K, MockFs};
    use slint::ModelRc;

    #[unsafe(no_mangle)]
    pub extern "C" fn android_main(app: slint::android::AndroidApp) {
        slint::android::init(app).expect("slint::android::init failed");
        let fs = MockFs::new();
        // 100k names average ~24 bytes; pre-reserve 2.6 MiB of name arena.
        let listed = arena::list_reserved(&fs, &fs.folder(FOLDER_100K), 100_000, 2_600_000)
            .expect("mock 100k listing failed");
        eprintln!(
            "s2: listed {} rows in {:?}, arena heap {} bytes ({} B/row)",
            listed.arena.len(),
            listed.elapsed,
            listed.arena.heap_bytes(),
            listed.arena.heap_bytes() / listed.arena.len().max(1)
        );
        let model = ArenaModel::new(listed.arena);
        let window = MainWindow::new().expect("MainWindow::new failed");
        window.set_rows(ModelRc::new(model));
        wire(&window);
        window.run().expect("Slint event loop failed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfa_mock::{FOLDER_10K, MockFs};
    use slint::Model;

    #[test]
    fn model_reads_mock_10k_without_eager_rows() {
        let fs = MockFs::new();
        let listed =
            arena::list_reserved(&fs, &fs.folder(FOLDER_10K), 10_000, 300_000).unwrap();
        assert_eq!(listed.arena.len(), 10_000);
        assert_eq!(listed.arena.pending_meta(), 0);
        let model = ArenaModel::new(listed.arena);
        assert_eq!(model.row_count(), 10_000);
        let first = model.row_data(0).unwrap();
        assert!(!first.name.is_empty());
        assert!(first.detail.contains('·'));
        assert!(model.row_data(10_000).is_none());
    }
}
