//! Progress reporting for file operations.

use crossbeam_channel::{Receiver, Sender, bounded};
use rfa_api::{JobHost, JobId};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Progress update event.
#[derive(Debug, Clone, Copy)]
pub struct ProgressUpdate {
    pub bytes_done: u64,
    pub bytes_total: u64,
}

/// Internal progress state.
struct ProgressState {
    last_report: Instant,
    bytes_done: u64,
    bytes_total: u64,
    throttle_ms: u64,
}

/// Progress reporter that throttles updates to ~10 per second.
pub struct ProgressReporter {
    state: Arc<Mutex<ProgressState>>,
    job_id: JobId,
    host: Option<Arc<dyn JobHost>>,
    update_tx: Sender<ProgressUpdate>,
    update_rx: Receiver<ProgressUpdate>,
}

impl ProgressReporter {
    /// Creates a new progress reporter.
    pub fn new(job_id: JobId, host: Option<Arc<dyn JobHost>>) -> Self {
        let (update_tx, update_rx) = bounded(100);
        Self {
            state: Arc::new(Mutex::new(ProgressState {
                last_report: Instant::now(),
                bytes_done: 0,
                bytes_total: 0,
                throttle_ms: 100, // 10 updates/sec
            })),
            job_id,
            host,
            update_tx,
            update_rx,
        }
    }

    /// Creates a progress reporter with custom throttle.
    pub fn with_throttle(job_id: JobId, host: Option<Arc<dyn JobHost>>, throttle_ms: u64) -> Self {
        let (update_tx, update_rx) = bounded(100);
        Self {
            state: Arc::new(Mutex::new(ProgressState {
                last_report: Instant::now(),
                bytes_done: 0,
                bytes_total: 0,
                throttle_ms,
            })),
            job_id,
            host,
            update_tx,
            update_rx,
        }
    }

    /// Returns a sender for progress updates from worker threads.
    pub fn sender(&self) -> Sender<ProgressUpdate> {
        self.update_tx.clone()
    }

    /// Processes pending updates and sends to host if throttled interval elapsed.
    pub fn tick(&self) {
        let mut state = self.state.lock().unwrap();
        let mut should_report = false;

        // Drain channel
        while let Ok(update) = self.update_rx.try_recv() {
            state.bytes_done = update.bytes_done;
            state.bytes_total = update.bytes_total;
        }

        // Check throttle
        if state.last_report.elapsed() >= Duration::from_millis(state.throttle_ms) {
            should_report = true;
            state.last_report = Instant::now();
        }

        if should_report
            && state.bytes_total > 0
            && let Some(ref host) = self.host
        {
            host.job_progress(self.job_id, state.bytes_done, state.bytes_total);
        }
    }

    /// Forces a progress report (e.g., on completion).
    pub fn force_report(&self) {
        let state = self.state.lock().unwrap();
        if let Some(ref host) = self.host {
            host.job_progress(self.job_id, state.bytes_done, state.bytes_total);
        }
    }

    /// Sets the total bytes for the job.
    pub fn set_total(&self, total: u64) {
        let mut state = self.state.lock().unwrap();
        state.bytes_total = total;
    }

    /// Adds to the bytes done counter.
    pub fn add_done(&self, bytes: u64) {
        let mut state = self.state.lock().unwrap();
        state.bytes_done += bytes;
    }

    /// Gets current progress as a ratio (0.0 to 1.0).
    pub fn progress_ratio(&self) -> f64 {
        let state = self.state.lock().unwrap();
        if state.bytes_total == 0 {
            0.0
        } else {
            (state.bytes_done as f64) / (state.bytes_total as f64)
        }
    }
}

/// Background progress processor that runs in a separate thread.
pub struct ProgressProcessor {
    reporter: ProgressReporter,
    running: Arc<Mutex<bool>>,
}

impl ProgressProcessor {
    /// Starts a background progress processor.
    pub fn start(reporter: ProgressReporter) -> Self {
        let running = Arc::new(Mutex::new(true));
        let running_clone = running.clone();
        let reporter_clone = ProgressReporter {
            state: reporter.state.clone(),
            job_id: reporter.job_id,
            host: reporter.host.clone(),
            update_tx: reporter.update_tx.clone(),
            update_rx: reporter.update_rx.clone(),
        };

        std::thread::spawn(move || {
            while *running_clone.lock().unwrap() {
                reporter_clone.tick();
                std::thread::sleep(Duration::from_millis(50));
            }
            // Final report
            reporter_clone.force_report();
        });

        Self { reporter, running }
    }

    /// Stops the background processor.
    pub fn stop(&self) {
        *self.running.lock().unwrap() = false;
    }

    /// Returns the reporter for external use.
    pub fn reporter(&self) -> &ProgressReporter {
        &self.reporter
    }
}

impl Drop for ProgressProcessor {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfa_api::JobId;

    #[test]
    fn test_progress_reporter_basic() {
        let reporter = ProgressReporter::new(JobId(1), None);
        reporter.set_total(1000);
        reporter.add_done(500);

        // Should not report immediately (throttle)
        assert_eq!(reporter.progress_ratio(), 0.5);
    }

    #[test]
    fn test_progress_throttle() {
        let reporter = ProgressReporter::with_throttle(JobId(1), None, 10); // 10ms throttle
        reporter.set_total(1000);
        reporter.add_done(100);

        std::thread::sleep(Duration::from_millis(20));
        reporter.tick(); // Should report now

        reporter.add_done(200);
        std::thread::sleep(Duration::from_millis(20));
        reporter.tick(); // Should report again
    }

    #[test]
    fn test_progress_processor() {
        let reporter = ProgressReporter::new(JobId(1), None);
        let processor = ProgressProcessor::start(reporter);

        processor.reporter().set_total(1000);
        processor.reporter().add_done(500);

        std::thread::sleep(Duration::from_millis(200));
        processor.stop();
    }
}
