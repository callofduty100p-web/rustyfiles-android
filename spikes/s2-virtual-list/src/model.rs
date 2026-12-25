//! Slint `Model` adapter + compact display formatting for the S2 spike.

use std::rc::Rc;

use slint::{Model, SharedString};

use crate::arena::{EntryArena, FLAG_HIDDEN};
use crate::RowData;

/// Read-only Slint model over an [`EntryArena`]. `row_data` formats only the
/// rows Slint asks for (the visible viewport + a small cache), never the whole
/// listing, and the model itself stores no per-row `RowData`.
#[derive(Clone)]
pub struct ArenaModel {
    arena: Rc<EntryArena>,
}

impl ArenaModel {
    pub fn new(arena: EntryArena) -> Self {
        Self {
            arena: Rc::new(arena),
        }
    }

    pub fn arena(&self) -> &EntryArena {
        &self.arena
    }

    /// Builds the `size · modified` detail string for one row.
    pub fn detail(&self, row: usize) -> String {
        format_size_and_time(
            self.arena.size(row),
            self.arena.modified_ms(row),
            self.arena.is_dir(row),
        )
    }
}

impl Model for ArenaModel {
    type Data = RowData;

    fn row_count(&self) -> usize {
        self.arena.len()
    }

    fn row_data(&self, row: usize) -> Option<RowData> {
        if row >= self.arena.len() {
            return None;
        }
        Some(RowData {
            name: SharedString::from(self.arena.name(row)),
            detail: SharedString::from(self.detail(row)),
            is_dir: self.arena.is_dir(row),
            hidden: self.arena.flags(row) & FLAG_HIDDEN != 0,
        })
    }

    fn model_tracker(&self) -> &dyn slint::ModelTracker {
        &()
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// `"1.2 MB · 2026-12-18 09:41"` (directories show `"—"` for size).
pub fn format_size_and_time(size: u64, modified_ms: i64, is_dir: bool) -> String {
    let mut out = String::with_capacity(32);
    if is_dir {
        out.push_str("—");
    } else {
        push_size(&mut out, size);
    }
    out.push_str(" · ");
    push_utc_datetime(&mut out, modified_ms);
    out
}

fn push_size(out: &mut String, size: u64) {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if size < 1024 {
        out.push_str(&size.to_string());
        out.push_str(" B");
        return;
    }
    let mut value = size as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    let tenths = (value * 10.0).round() as u64;
    out.push_str(&(tenths / 10).to_string());
    out.push('.');
    out.push_str(&(tenths % 10).to_string());
    out.push(' ');
    out.push_str(UNITS[unit]);
}

/// UTC `YYYY-MM-DD HH:MM` from Unix milliseconds (no chrono dependency).
fn push_utc_datetime(out: &mut String, modified_ms: i64) {
    let secs = modified_ms.div_euclid(1000);
    let days = secs.div_euclid(86_400);
    let sec_of_day = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = sec_of_day / 3600;
    let minute = (sec_of_day % 3600) / 60;
    use std::fmt::Write as _;
    let _ = write!(out, "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}");
}

/// Howard Hinnant's `civil_from_days` (days since 1970-01-01 -> y/m/d).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_known_timestamps() {
        assert_eq!(format_size_and_time(0, 0, false), "0 B · 1970-01-01 00:00");
        assert_eq!(
            format_size_and_time(1536, 1_700_000_000_000, false),
            "1.5 KB · 2023-11-14 22:13"
        );
        assert_eq!(format_size_and_time(123, 1_700_000_000_000, true), "— · 2023-11-14 22:13");
    }
}
