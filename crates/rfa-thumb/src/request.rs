//! Request/response types, priority, and source enumeration for thumbnails.

use crate::cache_mem::ThumbRequestKey;
use crossbeam_channel::Sender;
use rfa_api::{Bitmap, CancelToken};

/// Priority for thumbnail requests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    /// Low priority: background/prefetch thumbnails.
    Low = 0,
    /// Normal priority: visible thumbnails during scrolling.
    #[default]
    Normal = 1,
    /// High priority: immediately visible thumbnails (e.g., first few rows).
    High = 2,
    /// Critical priority: placeholder replacement, user interaction.
    Critical = 3,
}

/// Source of a thumbnail request.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ThumbSource {
    /// Local file path.
    FilePath { path: String },
    /// MediaBridge (video thumbnail, audio cover, APK icon).
    MediaBridge { uri: String },
    /// Archive entry (handled by rfa-archive, falls back to file decode).
    ArchiveEntry {
        archive_path: String,
        entry_path: String,
    },
    /// Synthetic/generated (for testing).
    Synthetic { seed: u64 },
}

/// Request for a thumbnail.
#[derive(Clone, Debug)]
pub struct ThumbRequest {
    /// Cache key for deduplication and caching.
    pub key: ThumbRequestKey,
    /// Source of the image.
    pub source: ThumbSource,
    /// Request priority.
    pub priority: Priority,
    /// Cancellation token (shared with caller).
    pub cancel: CancelToken,
    /// Response channel (single-use).
    pub response_tx: Sender<ThumbResponse>,
}

/// Response from a thumbnail request.
#[derive(Clone, Debug)]
pub struct ThumbResponse {
    /// The decoded bitmap, or None if decoding failed.
    pub bitmap: Option<Bitmap>,
    /// Whether this was a cache hit (memory or disk).
    pub cache_hit: bool,
    /// Which cache level provided the hit.
    pub cache_level: CacheLevel,
    /// Error message if decoding failed.
    pub error: Option<String>,
    /// Source that produced this thumbnail.
    pub source: ThumbSource,
}

/// Cache level that provided a hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheLevel {
    /// Memory cache hit.
    Memory,
    /// Disk cache hit.
    Disk,
    /// Freshly decoded (cache miss).
    Decoded,
    /// MediaBridge provided the thumbnail.
    MediaBridge,
    /// Placeholder generated.
    Placeholder,
}

/// In-flight request tracker for deduplication/coalescing.
#[derive(Clone, Debug)]
pub struct InFlightRequest {
    pub key: ThumbRequestKey,
    pub priority: Priority,
    pub cancel: CancelToken,
    pub waiters: Vec<Sender<ThumbResponse>>,
}

impl InFlightRequest {
    pub fn new(key: ThumbRequestKey, priority: Priority, cancel: CancelToken) -> Self {
        Self {
            key,
            priority,
            cancel,
            waiters: Vec::new(),
        }
    }

    pub fn add_waiter(&mut self, tx: Sender<ThumbResponse>) {
        self.waiters.push(tx);
    }

    pub fn notify_all(&self, response: ThumbResponse) {
        for tx in &self.waiters {
            let _ = tx.send(response.clone());
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }
}

/// Priority queue for thumbnail requests.
/// Uses a simple vec with priority sorting; for production a heap would be better
/// but the queue is bounded and small (max ~100 requests).
pub struct RequestQueue {
    requests: Vec<ThumbRequest>,
    max_size: usize,
}

impl RequestQueue {
    pub fn new(max_size: usize) -> Self {
        Self {
            requests: Vec::new(),
            max_size,
        }
    }

    // The queue returns the rejected request intact so callers can recover its response channel.
    #[allow(clippy::result_large_err)]
    pub fn push(&mut self, request: ThumbRequest) -> Result<(), ThumbRequest> {
        if self.requests.len() >= self.max_size {
            // Drop lowest priority request if new request is higher priority
            if let Some(min_idx) = self
                .requests
                .iter()
                .enumerate()
                .min_by_key(|(_, r)| r.priority)
                .map(|(i, _)| i)
            {
                if self.requests[min_idx].priority < request.priority {
                    let dropped = self.requests.remove(min_idx);
                    let _ = dropped.response_tx.send(ThumbResponse {
                        bitmap: None,
                        cache_hit: false,
                        cache_level: CacheLevel::Decoded,
                        error: Some("Queue full, dropped for higher priority".into()),
                        source: request.source.clone(),
                    });
                } else {
                    return Err(request);
                }
            } else {
                return Err(request);
            }
        }

        // Insert maintaining priority order (highest priority first)
        let insert_pos = self
            .requests
            .iter()
            .position(|r| r.priority < request.priority)
            .unwrap_or(self.requests.len());
        self.requests.insert(insert_pos, request);
        Ok(())
    }

    pub fn pop(&mut self) -> Option<ThumbRequest> {
        if self.requests.is_empty() {
            None
        } else {
            Some(self.requests.remove(0))
        }
    }

    pub fn len(&self) -> usize {
        self.requests.len()
    }

    pub fn is_empty(&self) -> bool {
        self.requests.is_empty()
    }

    /// Cancels and removes all requests matching a key (e.g., when row scrolls away).
    pub fn cancel_key(&mut self, key: &ThumbRequestKey) -> Vec<ThumbRequest> {
        let mut cancelled = Vec::new();
        self.requests.retain(|r| {
            if &r.key == key {
                r.cancel.cancel();
                cancelled.push(r.clone());
                false
            } else {
                true
            }
        });
        cancelled
    }

    /// Updates priority of requests matching a key (e.g., when row becomes visible).
    pub fn prioritize_key(&mut self, key: &ThumbRequestKey, new_priority: Priority) {
        for r in &mut self.requests {
            if &r.key == key && r.priority < new_priority {
                r.priority = new_priority;
            }
        }
        // Re-sort
        self.requests.sort_by_key(|r| std::cmp::Reverse(r.priority));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfa_api::CancelToken;

    #[test]
    fn priority_ordering() {
        assert!(Priority::Low < Priority::Normal);
        assert!(Priority::Normal < Priority::High);
        assert!(Priority::High < Priority::Critical);
    }

    #[test]
    fn request_queue_priority_order() {
        let mut queue = RequestQueue::new(10);
        let cancel = CancelToken::new();

        let low = ThumbRequest {
            key: ThumbRequestKey::new("low.jpg", 0, 0, 256),
            source: ThumbSource::FilePath {
                path: "low.jpg".into(),
            },
            priority: Priority::Low,
            cancel: cancel.clone(),
            response_tx: crossbeam_channel::unbounded().0,
        };
        let high = ThumbRequest {
            key: ThumbRequestKey::new("high.jpg", 0, 0, 256),
            source: ThumbSource::FilePath {
                path: "high.jpg".into(),
            },
            priority: Priority::High,
            cancel: cancel.clone(),
            response_tx: crossbeam_channel::unbounded().0,
        };
        let normal = ThumbRequest {
            key: ThumbRequestKey::new("normal.jpg", 0, 0, 256),
            source: ThumbSource::FilePath {
                path: "normal.jpg".into(),
            },
            priority: Priority::Normal,
            cancel: cancel.clone(),
            response_tx: crossbeam_channel::unbounded().0,
        };

        queue.push(low).unwrap();
        queue.push(high).unwrap();
        queue.push(normal).unwrap();

        // Should pop in priority order: High, Normal, Low
        let first = queue.pop().unwrap();
        assert_eq!(first.priority, Priority::High);
        let second = queue.pop().unwrap();
        assert_eq!(second.priority, Priority::Normal);
        let third = queue.pop().unwrap();
        assert_eq!(third.priority, Priority::Low);
    }

    #[test]
    fn request_queue_bounded_drops_low_priority() {
        let mut queue = RequestQueue::new(2);
        let cancel = CancelToken::new();

        let low1 = ThumbRequest {
            key: ThumbRequestKey::new("low1.jpg", 0, 0, 256),
            source: ThumbSource::FilePath {
                path: "low1.jpg".into(),
            },
            priority: Priority::Low,
            cancel: cancel.clone(),
            response_tx: crossbeam_channel::unbounded().0,
        };
        let low2 = ThumbRequest {
            key: ThumbRequestKey::new("low2.jpg", 0, 0, 256),
            source: ThumbSource::FilePath {
                path: "low2.jpg".into(),
            },
            priority: Priority::Low,
            cancel: cancel.clone(),
            response_tx: crossbeam_channel::unbounded().0,
        };
        let high = ThumbRequest {
            key: ThumbRequestKey::new("high.jpg", 0, 0, 256),
            source: ThumbSource::FilePath {
                path: "high.jpg".into(),
            },
            priority: Priority::High,
            cancel: cancel.clone(),
            response_tx: crossbeam_channel::unbounded().0,
        };

        queue.push(low1).unwrap();
        queue.push(low2).unwrap();
        // Queue is full (2), pushing high should drop one low
        queue.push(high).unwrap();

        assert_eq!(queue.len(), 2);
        let first = queue.pop().unwrap();
        assert_eq!(first.priority, Priority::High);
    }

    #[test]
    fn request_queue_cancel_key() {
        let mut queue = RequestQueue::new(10);
        let cancel = CancelToken::new();
        let key = ThumbRequestKey::new("cancel.jpg", 0, 0, 256);

        let req = ThumbRequest {
            key: key.clone(),
            source: ThumbSource::FilePath {
                path: "cancel.jpg".into(),
            },
            priority: Priority::Normal,
            cancel: cancel.clone(),
            response_tx: crossbeam_channel::unbounded().0,
        };
        queue.push(req).unwrap();

        let cancelled = queue.cancel_key(&key);
        assert_eq!(cancelled.len(), 1);
        assert!(cancelled[0].cancel.is_cancelled());
        assert!(queue.is_empty());
    }

    #[test]
    fn request_queue_prioritize_key() {
        let mut queue = RequestQueue::new(10);
        let cancel = CancelToken::new();
        let key = ThumbRequestKey::new("prio.jpg", 0, 0, 256);

        let req = ThumbRequest {
            key: key.clone(),
            source: ThumbSource::FilePath {
                path: "prio.jpg".into(),
            },
            priority: Priority::Low,
            cancel: cancel.clone(),
            response_tx: crossbeam_channel::unbounded().0,
        };
        queue.push(req).unwrap();

        queue.prioritize_key(&key, Priority::Critical);
        let popped = queue.pop().unwrap();
        assert_eq!(popped.priority, Priority::Critical);
    }

    #[test]
    fn in_flight_request_coalescing() {
        let cancel = CancelToken::new();
        let key = ThumbRequestKey::new("coalesce.jpg", 0, 0, 256);
        let mut in_flight = InFlightRequest::new(key.clone(), Priority::Normal, cancel);

        let (tx1, rx1) = crossbeam_channel::bounded(1);
        let (tx2, rx2) = crossbeam_channel::bounded(1);
        in_flight.add_waiter(tx1);
        in_flight.add_waiter(tx2);

        let response = ThumbResponse {
            bitmap: None,
            cache_hit: false,
            cache_level: CacheLevel::Decoded,
            error: None,
            source: ThumbSource::FilePath {
                path: "coalesce.jpg".into(),
            },
        };
        in_flight.notify_all(response.clone());

        assert!(rx1.try_recv().is_ok());
        assert!(rx2.try_recv().is_ok());
    }
}
