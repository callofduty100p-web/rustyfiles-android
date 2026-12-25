//! Combined cache metrics for monitoring and debugging.

use crate::cache_disk::DiskCacheMetrics;
use crate::cache_mem::MemCacheMetrics;
use serde::{Deserialize, Serialize};

/// Combined metrics for both memory and disk caches.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct CacheMetrics {
    pub mem: MemCacheMetrics,
    pub disk: DiskCacheMetrics,
}

impl CacheMetrics {
    /// Returns total hit rate across both caches.
    pub fn total_hit_rate(&self) -> f64 {
        let total_requests = self.mem.total_requests + self.disk.total_requests;
        if total_requests == 0 {
            return 0.0;
        }
        let total_hits = self.mem.hit_count + self.disk.hit_count;
        total_hits as f64 / total_requests as f64
    }

    /// Returns total current memory usage (memory cache + disk cache metadata).
    pub fn total_bytes(&self) -> usize {
        self.mem.current_bytes + self.disk.current_bytes
    }

    /// Returns true if memory cache is over 90% utilization.
    pub fn mem_pressure(&self) -> bool {
        self.mem.utilization() > 0.9
    }

    /// Returns true if disk cache is over 90% utilization.
    pub fn disk_pressure(&self) -> bool {
        if self.disk.max_bytes == 0 {
            false
        } else {
            self.disk.current_bytes as f64 / self.disk.max_bytes as f64 > 0.9
        }
    }

    /// Returns a summary string for logging.
    pub fn summary(&self) -> String {
        format!(
            "Cache: mem={:.1}% ({}/{} bytes, {} entries, hit={:.1}%), \
             disk={:.1}% ({}/{} bytes, {} entries, hit={:.1}%), \
             total_hit={:.1}%",
            self.mem.utilization() * 100.0,
            self.mem.current_bytes,
            self.mem.max_bytes,
            self.mem.entry_count,
            self.mem.hit_rate() * 100.0,
            self.disk.utilization() * 100.0,
            self.disk.current_bytes,
            self.disk.max_bytes,
            self.disk.entry_count,
            self.disk.hit_rate() * 100.0,
            self.total_hit_rate() * 100.0
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache_disk::DiskCacheMetrics;
    use crate::cache_mem::MemCacheMetrics;

    #[test]
    fn cache_metrics_total_hit_rate() {
        let metrics = CacheMetrics {
            mem: MemCacheMetrics {
                hit_count: 80,
                miss_count: 20,
                total_requests: 100,
                ..Default::default()
            },
            disk: DiskCacheMetrics {
                hit_count: 15,
                miss_count: 5,
                total_requests: 20,
                ..Default::default()
            },
        };
        // Total hits = 95, total requests = 120
        assert!((metrics.total_hit_rate() - 95.0 / 120.0).abs() < 0.001);
    }

    #[test]
    fn cache_metrics_zero_requests() {
        let metrics = CacheMetrics::default();
        assert_eq!(metrics.total_hit_rate(), 0.0);
    }

    #[test]
    fn cache_metrics_mem_pressure() {
        let metrics = CacheMetrics {
            mem: MemCacheMetrics {
                current_bytes: 95 * 1024 * 1024,
                max_bytes: 100 * 1024 * 1024,
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(metrics.mem_pressure());

        let metrics2 = CacheMetrics {
            mem: MemCacheMetrics {
                current_bytes: 80 * 1024 * 1024,
                max_bytes: 100 * 1024 * 1024,
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(!metrics2.mem_pressure());
    }

    #[test]
    fn cache_metrics_summary() {
        let metrics = CacheMetrics {
            mem: MemCacheMetrics {
                current_bytes: 50 * 1024 * 1024,
                max_bytes: 100 * 1024 * 1024,
                entry_count: 1000,
                hit_count: 900,
                miss_count: 100,
                total_requests: 1000,
                ..Default::default()
            },
            disk: DiskCacheMetrics {
                current_bytes: 200 * 1024 * 1024,
                max_bytes: 500 * 1024 * 1024,
                entry_count: 5000,
                hit_count: 4000,
                miss_count: 1000,
                total_requests: 5000,
                ..Default::default()
            },
        };
        let summary = metrics.summary();
        assert!(summary.contains("mem=50.0%"));
        assert!(summary.contains("disk=40.0%"));
        // 4900/6000 = 81.666...% -> formatted as 81.7%
        assert!(summary.contains("hit=81.7%"));
    }
}
