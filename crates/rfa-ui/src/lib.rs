// `deny` rather than `forbid`: Slint's generated code emits `#[allow(unsafe_code)]`
// on its internal vtable statics, which `forbid` would reject.
#![deny(unsafe_code)]
//! `rfa-ui`: Slint UI and state for RustyFiles Pro.
//!
//! The prototype in `prototype/` is the visual source of truth. The Rust side
//! owns all data, logic and view-model construction; the `.slint` files are a
//! pure presentation layer driven by the `AppVm` struct.

slint::include_modules!();

/// Palette tokens copied from `prototype/src/index.css`.
pub mod theme {
    /// Theme selector values mirrored in the UI.
    pub const DARK: bool = true;
}

/// Screen-space constants shared by the host shell and screenshot tooling.
pub mod viewport {
    pub const DESKTOP_W: u32 = 1280;
    pub const DESKTOP_H: u32 = 800;
    pub const MOBILE_W: u32 = 412;
    pub const MOBILE_H: u32 = 915;
}

pub mod app;
pub mod logic;
pub mod model;
pub mod ops;
pub mod seed;
pub mod store;
pub mod vm;
