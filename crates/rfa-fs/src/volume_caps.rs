//! Volume capability and safe-eject helpers for `rfa-fs`.
//!
//! These are additive to the existing [`Volumes`] type and do not modify
//! [`DirectFs`] or [`SafFs`]. They model mount state, filesystem labels,
//! safe-eject intent, and volume listing refresh using the frozen
//! [`rfa_api::VolumeProvider`].

use crate::Volumes;
use rfa_api::{Volume, VolumeKind};
use std::path::PathBuf;
use std::sync::Arc;

/// Current mount state of a volume as observed by the engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MountState {
    /// Volume is mounted and accessible.
    #[default]
    Mounted,
    /// Volume is not currently mounted.
    Unmounted,
    /// Volume is in the process of being ejected.
    Ejecting,
    /// Volume encountered an error (e.g., permission revoked, media removed).
    Error,
}

/// Capabilities and metadata for a single volume.
#[derive(Debug, Clone)]
pub struct VolumeCapabilities {
    /// Stable provider id (e.g. `"primary"`, `"sdcard"`).
    pub id: String,
    /// Human-readable label (e.g. `"Internal storage"`, `"SD card"`).
    pub label: String,
    /// Volume kind.
    pub kind: VolumeKind,
    /// Filesystem label if known (e.g. volume name from FAT/NTFS/exFAT).
    pub fs_label: Option<String>,
    /// Whether the volume supports safe ejection.
    pub can_eject: bool,
    /// Whether the volume is currently writable.
    pub writable: bool,
    /// Whether the volume is currently readable.
    pub readable: bool,
    /// Current mount state.
    pub mount_state: MountState,
    /// Optional mount path (Android: `/storage/emulated/0`, etc.).
    pub mount_path: Option<PathBuf>,
}

impl VolumeCapabilities {
    pub fn new(volume: &Volume) -> Self {
        Self {
            id: volume.id.clone(),
            label: volume.label.clone(),
            kind: volume.kind,
            fs_label: None,
            can_eject: matches!(volume.kind, VolumeKind::SdCard | VolumeKind::Usb),
            writable: true,
            readable: true,
            mount_state: MountState::Mounted,
            mount_path: None,
        }
    }
}

/// Intent to safely eject a volume. Created by the engine and handled by the
/// platform (Android) via system storage settings.
#[derive(Debug, Clone)]
pub struct SafeEjectIntent {
    /// Volume id to eject.
    pub volume_id: String,
    /// Human-readable label shown in the eject confirmation.
    pub volume_label: String,
    /// Whether the eject was requested by the user.
    pub user_initiated: bool,
}

/// Extended volume catalogue with capability tracking and refresh support.
///
/// Wraps [`Volumes`] and adds per-volume capability state and mount-state
/// tracking. Cheap to clone; all clones share the same provider.
#[derive(Clone)]
pub struct VolumeCatalogue {
    inner: Arc<Volumes>,
    capabilities: Arc<std::sync::RwLock<std::collections::HashMap<String, VolumeCapabilities>>>,
}

impl VolumeCatalogue {
    /// Wraps a [`Volumes`] instance, initializing capabilities from the current
    /// provider list.
    pub fn new(volumes: Volumes) -> Self {
        let inner = Arc::new(volumes);
        let caps = std::collections::HashMap::new();
        let catalogue = Self {
            inner,
            capabilities: Arc::new(std::sync::RwLock::new(caps)),
        };
        // Seed capabilities from the current provider list.
        let _ = catalogue.refresh();
        catalogue
    }

    /// Refreshes the volume list from the provider and updates capabilities.
    ///
    /// Returns the current (sanitised) volume list. Safe to call from a
    /// background thread; not for the UI thread.
    pub fn refresh(&self) -> Vec<Volume> {
        let volumes = self.inner.list();
        let mut caps = self.capabilities.write().unwrap();
        for volume in &volumes {
            caps.entry(volume.id.clone())
                .or_insert_with(|| VolumeCapabilities::new(volume));
        }
        // Remove capabilities for volumes no longer present.
        caps.retain(|id, _| volumes.iter().any(|v| v.id == *id));
        volumes
    }

    /// Returns the current capabilities for a volume by id.
    pub fn capabilities_for(&self, id: &str) -> Option<VolumeCapabilities> {
        self.capabilities.read().unwrap().get(id).cloned()
    }

    /// Returns all known capabilities, in provider order.
    pub fn all_capabilities(&self) -> Vec<VolumeCapabilities> {
        let volumes = self.inner.list();
        let caps = self.capabilities.read().unwrap();
        volumes
            .iter()
            .filter_map(|v| caps.get(&v.id).cloned())
            .collect()
    }

    /// Sets the mount state for a volume.
    pub fn set_mount_state(&self, id: &str, state: MountState) {
        if let Some(mut cap) = self.capabilities_for(id) {
            cap.mount_state = state;
            let _ = self
                .capabilities
                .write()
                .unwrap()
                .insert(id.to_string(), cap);
        }
    }

    /// Sets the writable/readable flags for a volume.
    pub fn set_access(&self, id: &str, readable: bool, writable: bool) {
        if let Some(mut cap) = self.capabilities_for(id) {
            cap.readable = readable;
            cap.writable = writable;
            let _ = self
                .capabilities
                .write()
                .unwrap()
                .insert(id.to_string(), cap);
        }
    }

    /// Sets the filesystem label for a volume.
    pub fn set_fs_label(&self, id: &str, label: String) {
        if let Some(mut cap) = self.capabilities_for(id) {
            cap.fs_label = Some(label);
            let _ = self
                .capabilities
                .write()
                .unwrap()
                .insert(id.to_string(), cap);
        }
    }

    /// Creates a safe-eject intent for a volume.
    ///
    /// Returns `None` if the volume is unknown or cannot be ejected.
    pub fn eject_intent(&self, id: &str) -> Option<SafeEjectIntent> {
        let cap = self.capabilities_for(id)?;
        if !cap.can_eject {
            return None;
        }
        Some(SafeEjectIntent {
            volume_id: id.to_string(),
            volume_label: cap.label.clone(),
            user_initiated: true,
        })
    }

    /// Returns the underlying [`Volumes`] for direct queries.
    pub fn inner(&self) -> &Volumes {
        &self.inner
    }
}

impl std::ops::Deref for VolumeCatalogue {
    type Target = Volumes;
    fn deref(&self) -> &Volumes {
        &self.inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfa_api::VolumeProvider;
    use std::sync::Mutex;

    struct MutableVolumeProvider {
        volumes: Arc<Mutex<Vec<Volume>>>,
    }

    impl MutableVolumeProvider {
        fn new(volumes: Vec<Volume>) -> Self {
            Self {
                volumes: Arc::new(Mutex::new(volumes)),
            }
        }

        fn set(&self, volumes: Vec<Volume>) {
            *self.volumes.lock().unwrap() = volumes;
        }
    }

    impl VolumeProvider for MutableVolumeProvider {
        fn volumes(&self) -> Vec<Volume> {
            self.volumes.lock().unwrap().clone()
        }
    }

    fn volume(id: &str, label: &str, kind: VolumeKind) -> Volume {
        Volume {
            id: id.into(),
            label: label.into(),
            kind,
        }
    }

    #[test]
    fn test_volume_capabilities_from_provider() {
        let volumes = Volumes::new(Arc::new(rfa_mock::fakes::FakeVolumeProvider::standard()));
        let catalogue = VolumeCatalogue::new(volumes);

        let caps = catalogue.capabilities_for("primary").unwrap();
        assert_eq!(caps.id, "primary");
        assert_eq!(caps.label, "Internal storage");
        assert!(caps.readable);
        assert!(caps.writable);
        assert_eq!(caps.mount_state, MountState::Mounted);
        assert!(!caps.can_eject);

        let sd = catalogue.capabilities_for("sdcard").unwrap();
        assert!(sd.can_eject);
        assert_eq!(sd.fs_label, None);
    }

    #[test]
    fn test_refresh_updates_capabilities() {
        let provider = Arc::new(MutableVolumeProvider::new(vec![volume(
            "a",
            "A",
            VolumeKind::Internal,
        )]));
        struct Shared(Arc<MutableVolumeProvider>);
        impl VolumeProvider for Shared {
            fn volumes(&self) -> Vec<Volume> {
                VolumeProvider::volumes(&*self.0)
            }
        }
        let catalogue = VolumeCatalogue::new(Volumes::new(Arc::new(Shared(provider.clone()))));
        assert!(catalogue.capabilities_for("a").is_some());
        assert!(catalogue.capabilities_for("b").is_none());

        // Mount an SD card and remove the internal volume.
        provider.set(vec![volume("b", "B", VolumeKind::SdCard)]);
        let after = catalogue.refresh();
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].id, "b");
        assert!(catalogue.capabilities_for("a").is_none());
        let b = catalogue.capabilities_for("b").unwrap();
        assert_eq!(b.mount_state, MountState::Mounted);
        assert!(b.can_eject);
    }

    #[test]
    fn test_set_mount_state_access_and_fs_label() {
        let volumes = Volumes::new(Arc::new(rfa_mock::fakes::FakeVolumeProvider::standard()));
        let catalogue = VolumeCatalogue::new(volumes);

        catalogue.set_mount_state("primary", MountState::Unmounted);
        assert_eq!(
            catalogue.capabilities_for("primary").unwrap().mount_state,
            MountState::Unmounted
        );
        catalogue.set_access("primary", false, false);
        let caps = catalogue.capabilities_for("primary").unwrap();
        assert!(!caps.readable);
        assert!(!caps.writable);
        catalogue.set_fs_label("sdcard", "SDCARD".into());
        assert_eq!(
            catalogue
                .capabilities_for("sdcard")
                .unwrap()
                .fs_label
                .as_deref(),
            Some("SDCARD")
        );
    }

    #[test]
    fn test_eject_intent() {
        let volumes = Volumes::new(Arc::new(rfa_mock::fakes::FakeVolumeProvider::standard()));
        let catalogue = VolumeCatalogue::new(volumes);

        let intent = catalogue.eject_intent("sdcard").unwrap();
        assert_eq!(intent.volume_id, "sdcard");
        assert_eq!(intent.volume_label, "SD card");
        assert!(intent.user_initiated);

        // Internal storage cannot be ejected.
        assert!(catalogue.eject_intent("primary").is_none());
        assert!(catalogue.eject_intent("missing").is_none());
    }

    #[test]
    fn test_all_capabilities_and_deref() {
        let volumes = Volumes::new(Arc::new(rfa_mock::fakes::FakeVolumeProvider::standard()));
        let catalogue = VolumeCatalogue::new(volumes);
        let all = catalogue.all_capabilities();
        assert_eq!(all.len(), 2);
        assert_eq!(catalogue.list().len(), 2);
        assert_eq!(catalogue.inner().count(), 2);
    }
}
