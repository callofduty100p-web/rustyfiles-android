// Configurable resource limits for archive reading/extraction on small Android devices.
use std::fmt;

/// Limits applied to archive decoding. Exceeding any cap returns an [`ArchiveLimitError`]
/// (downcastable from `anyhow::Error`) with a clear message instead of OOM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveLimits {
    /// Decoder memory budget (dictionaries + buffers), passed to `rarchive`.
    pub max_memory_bytes: u64,
    /// Largest single LZMA/LZMA2/RAR dictionary accepted.
    pub max_dictionary_bytes: u64,
    /// Most uncompressed bytes extraction may write; `u64::MAX` disables the cap.
    pub max_write_bytes: u64,
    /// Most archive members accepted when listing.
    pub max_entries: usize,
}

impl Default for ArchiveLimits {
    fn default() -> Self {
        // Conservative phone defaults: 128 MiB decoder budget, 64 MiB dictionary,
        // 2 GiB write cap, 1M entries.
        Self {
            max_memory_bytes: 128 << 20,
            max_dictionary_bytes: 64 << 20,
            max_write_bytes: 2 << 30,
            max_entries: 1_000_000,
        }
    }
}

impl ArchiveLimits {
    pub const fn unlimited() -> Self {
        Self {
            max_memory_bytes: u64::MAX,
            max_dictionary_bytes: u64::MAX,
            max_write_bytes: u64::MAX,
            max_entries: usize::MAX,
        }
    }
    pub fn with_memory_bytes(mut self, n: u64) -> Self {
        self.max_memory_bytes = n;
        self
    }
    pub fn with_dictionary_bytes(mut self, n: u64) -> Self {
        self.max_dictionary_bytes = n;
        self
    }
    pub fn with_write_bytes(mut self, n: u64) -> Self {
        self.max_write_bytes = n;
        self
    }
    pub fn with_entries(mut self, n: usize) -> Self {
        self.max_entries = n;
        self
    }
}

/// Error returned when an archive exceeds a configured [`ArchiveLimits`] cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveLimitError {
    /// Decoder/compressor memory budget exceeded.
    Memory { needed: u64, limit: u64 },
    /// A codec dictionary is larger than allowed.
    Dictionary { needed: u64, limit: u64 },
    /// Extraction would write more bytes than allowed.
    WriteBytes { limit: u64 },
    /// Listing would produce more entries than allowed.
    Entries { limit: usize },
}

impl fmt::Display for ArchiveLimitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Memory { needed, limit } => write!(
                f,
                "archive needs about {} MiB of decoder memory, limit is {} MiB",
                needed / (1 << 20),
                limit / (1 << 20)
            ),
            Self::Dictionary { needed, limit } => write!(
                f,
                "archive dictionary {} MiB exceeds limit {} MiB",
                needed / (1 << 20),
                limit / (1 << 20)
            ),
            Self::WriteBytes { limit } => {
                write!(f, "extracted output exceeds write limit of {limit} bytes")
            }
            Self::Entries { limit } => write!(f, "archive has more than {limit} entries"),
        }
    }
}

impl std::error::Error for ArchiveLimitError {}
