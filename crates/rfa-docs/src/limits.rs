//! Hard bounds and per-reader budgets.
//!
//! Callers may tighten limits, but [`DocumentLimits::clamped`] (applied by
//! [`crate::DocumentReader::open`]) prevents raising any value above the
//! absolute caps declared here, so a hostile caller or bug cannot disable
//! memory/CPU protection.

/// Absolute cap for one decompressed ZIP entry or plain document.
pub const HARD_MAX_ENTRY_BYTES: u64 = 256 * 1024 * 1024;
/// Absolute cap for all bytes read while producing one document stream.
pub const HARD_MAX_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;
/// Absolute cap for one XML token / one text block / one line.
pub const HARD_MAX_BUFFER_BYTES: u64 = 8 * 1024 * 1024;
/// Absolute cap for emitted blocks per document.
pub const HARD_MAX_BLOCKS: u64 = 5_000_000;
/// Absolute cap for ZIP entries (and relationship/manifest entries).
pub const HARD_MAX_ENTRIES: u64 = 65_535;
/// Absolute cap for XML element nesting depth.
pub const HARD_MAX_DEPTH: u64 = 1024;
/// Absolute cap for spreadsheet rows per sheet (and CSV rows per document).
pub const HARD_MAX_ROWS: u64 = 2_000_000;
/// Absolute cap for spreadsheet cells per document.
pub const HARD_MAX_CELLS: u64 = 20_000_000;
/// Absolute cap for columns in one row.
pub const HARD_MAX_COLUMNS: u64 = 65_536;
/// Absolute cap for the in-memory XLSX shared-strings table.
pub const HARD_MAX_SHARED_BYTES: u64 = 128 * 1024 * 1024;

/// Resource limits for one opened document.
///
/// The defaults are deliberately moderate for phones; the `HARD_MAX_*`
/// constants are the upper bounds enforced by [`Self::clamped`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentLimits {
    /// Maximum decompressed size of any single entry (or plain file).
    pub max_entry_bytes: u64,
    /// Maximum total bytes read while streaming the document.
    pub max_total_bytes: u64,
    /// Maximum size of one XML token, paragraph/cell text, or text line.
    pub max_buffer_bytes: u64,
    /// Maximum number of blocks returned per document.
    pub max_blocks: u64,
    /// Maximum number of ZIP / manifest entries inspected.
    pub max_entries: u64,
    /// Maximum XML element nesting depth.
    pub max_depth: u64,
    /// Maximum rows per sheet (CSV: per document; ODS repeats count).
    pub max_rows: u64,
    /// Maximum cells per document (XLSX/ODS/CSV) and shared strings.
    pub max_cells: u64,
    /// Maximum columns in one row.
    pub max_columns: u64,
    /// Maximum approximate in-memory size of XLSX shared strings.
    pub max_shared_bytes: u64,
}

impl Default for DocumentLimits {
    fn default() -> Self {
        Self {
            max_entry_bytes: 64 * 1024 * 1024,
            max_total_bytes: 256 * 1024 * 1024,
            max_buffer_bytes: 1024 * 1024,
            max_blocks: 1_000_000,
            max_entries: 10_000,
            max_depth: 128,
            max_rows: 200_000,
            max_cells: 2_000_000,
            max_columns: 16_384,
            max_shared_bytes: 16 * 1024 * 1024,
        }
    }
}

impl DocumentLimits {
    /// Clamp every field to its absolute hard bound.
    pub fn clamped(mut self) -> Self {
        self.max_entry_bytes = self.max_entry_bytes.min(HARD_MAX_ENTRY_BYTES);
        self.max_total_bytes = self.max_total_bytes.min(HARD_MAX_TOTAL_BYTES);
        self.max_buffer_bytes = self.max_buffer_bytes.min(HARD_MAX_BUFFER_BYTES);
        self.max_blocks = self.max_blocks.min(HARD_MAX_BLOCKS);
        self.max_entries = self.max_entries.min(HARD_MAX_ENTRIES);
        self.max_depth = self.max_depth.min(HARD_MAX_DEPTH);
        self.max_rows = self.max_rows.min(HARD_MAX_ROWS);
        self.max_cells = self.max_cells.min(HARD_MAX_CELLS);
        self.max_columns = self.max_columns.min(HARD_MAX_COLUMNS);
        self.max_shared_bytes = self.max_shared_bytes.min(HARD_MAX_SHARED_BYTES);
        self
    }

    /// Read chunk size derived from the buffer limit (1 KiB ..= 64 KiB).
    pub(crate) fn read_chunk(&self) -> usize {
        self.max_buffer_bytes.clamp(1024, 64 * 1024) as usize
    }

}
