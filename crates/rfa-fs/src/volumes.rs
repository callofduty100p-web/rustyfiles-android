//! Volume discovery through the frozen `VolumeProvider` bridge trait.

use std::collections::HashSet;
use std::sync::Arc;

use rfa_api::{Volume, VolumeKind, VolumeProvider};

/// Volume catalogue backed by a `VolumeProvider` (Android in WP-8, fake in tests).
///
/// `list` queries the provider on demand, drops entries with an empty id or
/// label, and removes duplicate ids while preserving the provider's order.
/// The provider is expected to be cheap (Android returns a small cached list);
/// callers should invoke it on a background thread, not the UI thread.
#[derive(Clone)]
pub struct Volumes {
    provider: Arc<dyn VolumeProvider>,
}

impl Volumes {
    pub fn new(provider: Arc<dyn VolumeProvider>) -> Self {
        Self { provider }
    }

    /// Returns the current mounted volumes, sanitised and in provider order.
    pub fn list(&self) -> Vec<Volume> {
        let mut seen = HashSet::new();
        let mut volumes = Vec::new();
        for volume in self.provider.volumes() {
            if volume.id.is_empty() || volume.label.is_empty() {
                continue;
            }
            if !seen.insert(volume.id.clone()) {
                continue;
            }
            volumes.push(volume);
        }
        volumes
    }

    /// Volumes of one kind (for example `VolumeKind::SdCard`).
    pub fn by_kind(&self, kind: VolumeKind) -> Vec<Volume> {
        self.list()
            .into_iter()
            .filter(|volume| volume.kind == kind)
            .collect()
    }

    /// Looks up one volume by its stable provider id.
    pub fn find(&self, id: &str) -> Option<Volume> {
        if id.is_empty() {
            return None;
        }
        self.list().into_iter().find(|volume| volume.id == id)
    }

    /// Number of mounted volumes after sanitising.
    pub fn count(&self) -> usize {
        self.list().len()
    }
}
