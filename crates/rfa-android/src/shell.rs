//! Permission, SAF picker, keyboard, clipboard and FileProvider share logic.
//!
//! This is Rust-side glue that turns raw Java shim calls into state the UI can
//! present: which storage access mode is active, whether a persisted tree grant
//! is still valid (revocation emits [`ShellEvent::TreeRevoked`]), and typed
//! helpers for keyboard and clipboard. It is JNI-free and unit-tested on the
//! host with a fake [`ShellBackend`].

use std::sync::Arc;

use crate::events::{EventBus, ShellEvent};

/// What storage access the app currently has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccessState {
    /// `MANAGE_EXTERNAL_STORAGE` granted: direct file paths work.
    AllFilesGranted,
    /// All-files access is not granted, but at least one persisted SAF tree
    /// grant exists: the app browses those trees through SAF.
    SafTreesOnly(Vec<String>),
    /// Neither all-files access nor any persisted SAF tree grant.
    Denied,
}

impl AccessState {
    /// Short user-facing explanation of the denied/fallback state. The UI
    /// (WP-9) renders its own localized strings; this text is for diagnostics
    /// and the self-test harness.
    pub fn explanation(&self) -> &'static str {
        match self {
            Self::AllFilesGranted => "All-files access granted.",
            Self::SafTreesOnly(_) => {
                "All-files access is not granted. RustyFiles can only browse folders you picked with the system folder picker."
            }
            Self::Denied => {
                "Storage access is denied. Grant all-files access in Settings, or pick a folder with the system folder picker."
            }
        }
    }
}

/// Operations provided by the Android shim beyond the `rfa-api` traits.
pub trait ShellBackend: Send + Sync {
    fn all_files_access(&self) -> bool;
    fn open_all_files_settings(&self);
    fn pick_tree(&self);
    fn persisted_tree_uris(&self) -> Vec<String>;
    fn has_tree_grant(&self, uri: &str) -> bool;
    fn release_tree_grant(&self, uri: &str) -> bool;
    fn keyboard_show(&self);
    fn keyboard_hide(&self);
    fn keyboard_commit_text(&self, text: &str);
    fn clipboard_set_text(&self, text: &str) -> bool;
    fn clipboard_get_text(&self) -> Option<String>;
    fn share_file(&self, path: &str, mime: &str, title: &str) -> bool;
    fn open_file(&self, path: &str, mime: &str) -> bool;
}

/// Rust-side shell logic over a [`ShellBackend`].
pub struct Shell<B: ShellBackend> {
    backend: B,
    events: Arc<EventBus>,
}

impl<B: ShellBackend> Shell<B> {
    pub fn new(backend: B, events: Arc<EventBus>) -> Self {
        Self { backend, events }
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    /// Current storage access mode. Persisted grants that are no longer held
    /// by the OS are filtered out (and reported as revoked).
    pub fn access_state(&self) -> AccessState {
        if self.backend.all_files_access() {
            return AccessState::AllFilesGranted;
        }
        let mut valid = Vec::new();
        let mut revoked = Vec::new();
        for uri in self.backend.persisted_tree_uris() {
            if self.backend.has_tree_grant(&uri) {
                valid.push(uri);
            } else {
                revoked.push(uri);
            }
        }
        for uri in revoked {
            self.events.emit(ShellEvent::TreeRevoked(uri));
        }
        if valid.is_empty() {
            AccessState::Denied
        } else {
            AccessState::SafTreesOnly(valid)
        }
    }

    /// Checks one tree grant, emitting [`ShellEvent::TreeRevoked`] when it is
    /// gone so the UI can explain that a previously picked folder needs to be
    /// picked again. Returns whether the grant is still valid.
    pub fn check_tree_grant(&self, uri: &str) -> bool {
        let ok = self.backend.has_tree_grant(uri);
        if !ok {
            self.events.emit(ShellEvent::TreeRevoked(uri.to_owned()));
        }
        ok
    }

    pub fn request_all_files_access(&self) {
        self.backend.open_all_files_settings();
    }

    pub fn request_tree_access(&self) {
        self.backend.pick_tree();
    }

    pub fn release_tree_grant(&self, uri: &str) -> bool {
        let released = self.backend.release_tree_grant(uri);
        self.events.emit(ShellEvent::TreeRevoked(uri.to_owned()));
        released
    }

    pub fn keyboard_show(&self) {
        self.backend.keyboard_show();
    }

    pub fn keyboard_hide(&self) {
        self.backend.keyboard_hide();
    }

    pub fn keyboard_commit_text(&self, text: &str) {
        self.backend.keyboard_commit_text(text);
    }

    pub fn clipboard_set_text(&self, text: &str) -> bool {
        self.backend.clipboard_set_text(text)
    }

    pub fn clipboard_get_text(&self) -> Option<String> {
        self.backend.clipboard_get_text()
    }

    pub fn share_file(&self, path: &str, mime: &str, title: &str) -> bool {
        self.backend.share_file(path, mime, title)
    }

    pub fn open_file(&self, path: &str, mime: &str) -> bool {
        self.backend.open_file(path, mime)
    }
}
