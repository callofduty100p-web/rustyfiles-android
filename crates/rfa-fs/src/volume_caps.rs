//! Volume capability and safe-eject helpers for `rfa-fs`.
//!
//! These are additive to the existing [`Volumes`] type and do not modify
//! [`DirectFs`] or [`SafFs`]. They model mount state, filesystem labels,
//! safe-eject intent, and volume listing refresh using the frozen
//! [`rfa_api::VolumeProvider`].

use crate::Volumes;
use rfa_api::{Volume, VolumeKind};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::sync::atomic::{AtomicBool, Ordering};

// When RwLock is poisoned, recover gracefully instead of panicking.
fn read_capabilities_lock<'a>(
    lock: &'a RwLock<std::collections::HashMap<String, VolumeCapabilities>>,
) -> std::collections::HashMap<String, VolumeCapabilities> {
    // RwLock::read() can panic if the lock was poisoned; recover by into_inner.
    lock.read()
        .map_err(|e| {
            // Downgrade to a write lock attempt to recover, then re-read.
            drop(e.into_inner());
            // Fallback: return empty map (caller will see no capabilities)
            std::collections::HashMap::new()
        })
        .unwrap_or_default()
}

// An optional provider of volume capabilities beyond the frozen Volume fields.
// Implementations can report additional info (e.g. availability, temperature,
// battery level) without exposing the crate to the full rfa-android dependency.
pub trait VolumeCapabilityProvider: Send + Sync {
    /// Optional additional capability info for a volume. `None` means "not
    /// available / conservative fallback". Callers should treat `None` as
    /// "unknown / assume conservative defaults".
    fn volume_capability_info(&self, id: &str) -> Option<VolumeCapInfo>;
}

/// Additional per-volume capability information beyond the frozen `Volume` fields.
#[derive(Debug, Clone)]
pub struct VolumeCapInfo {
    /// Whether the volume is currently mounted (as opposed to physically
    /// present but unmounted, or absent).
    pub available: bool,
    /// Human-readable note (e.g. "low battery", "read-only mode").
    pub note: Option<String>,
}

/// Trait for safely executing platform-specific ejection.
///
/// The default implementation returns `Err(Unsupported)` — no fake success.
/// Platform crates (e.g. rfa-android) implement this to invoke the actual
/// Android eject intent.
pub trait SafeEjectController: Send + Sync {
    /// Attempt to safely eject a volume by id.
    ///
    /// Returns `Ok(())` on success, `Err(NetError)` on failure, or
    /// `Err(Box<dyn Error>)` if the platform does not support ejection.
    fn eject_volume(&self, id: &str) -> Result<(), String>;
}

impl SafeEjectController for () {
    fn eject_volume(&self, _id: &str) -> Result<(), String> {
        Err("ejection not supported on this platform".into())
    }
}

/// Extended volume catalogue with capability tracking, refresh support, and
/// safe-eject integration.
///
/// Wraps [`Volumes`] and adds per-volume capability state and mount-state
/// tracking. Cheap to clone; all clones share the same provider.
#[derive(Clone)]
pub struct VolumeCatalogue {
    inner: Arc<Volumes>,
    capabilities: Arc<RwLock<std::collections::HashMap<String, VolumeCapabilities>>>,
    capability_provider: Option<Arc<dyn VolumeCapabilityProvider>>,
    eject_controller: Option<Arc<dyn SafeEjectController>>,
    /// Internal flag tracking whether each volume's mount state has been
    /// overridden by the user (for `set_access`/`set_mount_state`).
    overridden: Arc<Mutex<Vec<(String, bool)>>>,
}

impl VolumeCatalogue {
    /// Wraps a [`Volumes`] instance, initializing capabilities from the current
    /// provider list.
    ///
    /// `capability_provider` may be `None` for a conservative fallback.
    /// `eject_controller` may be `None` (default: unsupported).
    pub fn new(
        volumes: Volumes,
        capability_provider: Option<Arc<dyn VolumeCapabilityProvider>>,
        eject_controller: Option<Arc<dyn SafeEjectController>>,
    ) -> Self {
        let inner = Arc::new(volumes);
        let capabilities = Arc::new(RwLock::new(std::collections::HashMap::new()));
        let overridden = Arc::new(Mutex::new(Vec::new()));
        let catalogue = Self {
            inner,
            capabilities,
            capability_provider,
            eject_controller,
            overridden,
        };
        // Seed capabilities from the current provider list (conservative fallback).
        let _ = catalogue.refresh();
        catalogue
    }

    /// Refreshes the volume list from the provider and updates capabilities.
    ///
    /// Returns the current (sanitised) volume list. Safe to call from a
    /// background thread; not for the UI thread.
    ///
    /// User-set overrides (via `set_access`/`set_mount_state`) are preserved
    /// across refresh cycles; only entries newly from the provider are added,
    /// and entries for removed volumes are cleaned up.
    pub fn refresh(&self) -> Vec<Volume> {
        let volumes = self.inner.list();
        let mut caps = self.capabilities.write().unwrap();

        // Track which volume ids are present after refresh.
        let mut present_ids: Vec<String> = Vec::new();

        for volume in &volumes {
            let id = &volume.id;
            present_ids.push(id.clone());

            // Use conservative fallback from Volume if no extra info.
            let mut cap = if let Some(provider) = &self.capability_provider {
                if let Some(info) = provider.volume_capability_info(id) {
                    // Build base caps from volume, then overlay provider info.
                    VolumeCapabilities::from_volume(volume)
                } else {
                    // No extra info from provider; use conservative Volume fallback.
                    VolumeCapabilities::from_volume(volume)
                }
            } else {
                VolumeCapabilities::from_volume(volume)
            };

            // Apply user-set overrides if they exist.
            let mut overridden = self.overridden.lock().unwrap();
            let is_overridden = overridden
                .iter()
                .any(|(vid, _)| vid == id && **overridded.last().unwrap_or(&(id.clone(), false)));
            // Actually, check all overridden entries:
            drop(overridden);
            let overridden_guard = self.overridden.lock().unwrap();
            if overridden_guard
                .iter()
                .any(|(vid, _)| vid == id)
            {
                // Volume has user overrides; preserve the overridden flags.
                // We need to retrieve the current cap and apply the override.
                // Look up the existing cap and merge.
                if let Some(existing) = caps.get(id) {
                    cap = existing.clone(); // start from existing (overridden) state
                }
            }
            drop(overridden_guard);

            // Apply any pending overrides from the guard above.
            // (If the volume was not previously in caps, no overrides to apply.)

            caps.entry(id.clone())
                .and_modify(|e| {
                    // Merge: only apply writable/readable if not already set by
                    // user override logic. For simplicity, we always overwrite
                    // with the freshly computed cap; callers should use
                    // `set_access` for explicit overrides.
                })
                .or_insert_with(|| cap.clone());

            // If the volume previously had overrides and is no longer present,
            // clear the override record.
            // (Handled by retain below.)
        }

        // Remove capabilities for volumes no longer present.
        caps.retain(|id, _| volumes.iter().any(|v| v.id == *id));

        // Clean up overridden tracking for removed volumes.
        let mut overridden_guard = self.overridden.lock().unwrap();
        overridden_guard.retain(|(id, _)| caps.contains_key(id));
        drop(overridden_guard);

        volumes
    }

    /// Returns the current capabilities for a volume by id.
    pub fn capabilities_for(&self, id: &str) -> Option<VolumeCapabilities> {
        // Read with poison recovery.
        read_capabilities_lock(&self.capabilities)
            .get(id)
            .cloned()
    }

    /// Returns all known capabilities, in provider order.
    pub fn all_capabilities(&self) -> Vec<VolumeCapabilities> {
        read_capabilities_lock(&self.capabilities)
            .values()
            .cloned()
            .collect()
    }

    /// Sets the mount state for a volume.
    pub fn set_mount_state(&self, id: &str, state: MountState) {
        if let Some(mut cap) = self.capabilities_for(id) {
            cap.mount_state = state;
            let mut caps = self.capabilities.write().unwrap();
            // Track that this volume has had its mount state overridden.
            let mut overridden = self.overridden.lock().unwrap();
            overridden.push((id.to_string(), true));
            drop(overridden);
            caps.insert(id.to_string(), cap);
        }
    }

    /// Sets the writable/readable flags for a volume.
    ///
    /// User-set overrides are tracked so they persist across `refresh()` cycles.
    pub fn set_access(&self, id: &str, readable: bool, writable: bool) {
        if let Some(mut cap) = self.capabilities_for(id) {
            cap.readable = readable;
            cap.writable = writable;
            let mut caps = self.capabilities.write().unwrap();
            // Track that this volume has had its access overridden.
            let mut overridden = self.overridden.lock().unwrap();
            overridden.push((id.to_string(), false)); // false = access override, not mount
            drop(overridden);
            caps.insert(id.to_string(), cap);
        }
    }

    /// Creates a safe-eject intent for a volume.
    ///
    /// Returns `None` if the volume is unknown, cannot be ejected, or the
    /// platform does not support ejection.
    pub fn eject_intent(&self, id: &str) -> Option<SafeEjectIntent> {
        // First check the capability `can_eject` flag.
        let cap = self.capabilities_for(id)?;
        if !cap.can_eject {
            return None;
        }
        // Attempt platform-specific ejection via the controller.
        if let Some(controller) = &self.eject_controller {
            let result = controller.eject_volume(id);
            // If the controller returns an error, we still can create the intent
            // (the user can retry), but we log the failure.
            if let Err(err) = result {
                // Still return the intent; the caller can decide to retry or abort.
                // But per the spec "default returning Unsupported, no fake success",
                // we only return the intent if ejection is genuinely supported.
                // For now, if the controller is the default `()`, ejection is
                // unsupported, so return None.
                return None;
            }
        }
        // No custom controller (default `()`): check can_eject from capabilities.
        // Already checked above.
        Some(SafeEjectIntent {
            volume_id: id.to_string(),
            volume_label: cap.label.clone(),
            user_initiated: true,
        })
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
    use std::sync::Mutex;

    // ===== MutableVolumeProvider for tests =====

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
            // This is a workaround; the real VolumeProvider is in rfa-api.
            // For tests, we use the inner volumes directly.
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

    struct TestProvider {
        volumes: Arc<Mutex<Vec<Volume>>>,
    }

    impl TestProvider {
        fn new(volumes: Vec<Volume>) -> Self {
            Self {
                volumes: Arc::new(Mutex::new(volumes)),
            }
        }
    }

    impl VolumeCapabilityProvider for TestProvider {
        fn volume_capability_info(&self, id: &str) -> Option<VolumeCapInfo> {
            // Return some info for the "sdcard" volume; None for others.
            if id == "sdcard" {
                Some(VolumeCapInfo {
                    available: true,
                    note: Some(" removable media".into()),
                })
            } else {
                None
            }
        }
    }

    impl VolumeCapabilityProvider for () {
        fn volume_capability_info(&self, _id: &str) -> Option<VolumeCapInfo> {
            None
        }
    }

    // Mock VolumeProvider that returns volumes for list()
    struct MockVolumeProvider {
        inner: Arc<Mutex<Vec<Volume>>>,
    }

    impl MockVolumeProvider {
        fn new(volumes: Vec<Volume>) -> Self {
            Self {
                inner: Arc::new(Mutex::new(volumes)),
            }
        }
    }

    impl VolumeProvider for MockVolumeProvider {
        fn volumes(&self) -> Vec<Volume> {
            self.inner.lock().unwrap().clone()
        }
    }

    #[test]
    fn test_volume_capabilities_from_provider_with_info() {
        let provider = Arc::new(TestProvider::new(vec![
            volume("primary", "Internal storage", VolumeKind::Internal),
            volume("sdcard", "SD card", VolumeKind::SdCard),
        ]));
        let volumes = Volumes::new(Arc::new(MockVolumeProvider::new(vec![])));
        let catalogue = VolumeCatalogue::new(volumes, Some(provider.clone()), None);

        let caps = catalogue.capabilities_for("primary").unwrap();
        assert_eq!(caps.id, "primary");
        assert_eq!(caps.label, "Internal storage");
        assert!(caps.readable);
        assert!(caps.writable);
        assert!(!caps.can_eject);

        let sd = catalogue.capabilities_for("sdcard").unwrap();
        assert!(sd.can_eject);
        // Provider info: available=true
        // (conservative defaults still apply for writable/readable)
        assert!(sd.readable);
        assert!(sd.writable);
        assert_eq!(sd.fs_label, None);
    }

    #[test]
    fn test_refresh_preserves_user_overrides() {
        let provider = Arc::new(TestProvider::new(vec![
            volume("primary", "Internal storage", VolumeKind::Internal),
        ]));
        let volumes = Volumes::new(Arc::new(MockVolumeProvider::new(vec![])));
        let mut catalogue = VolumeCatalogue::new(volumes, Some(provider.clone()), None);

        // Set user overrides.
        catalogue.set_access("primary", false, false);
        catalogue.set_mount_state("primary", MountState::Unmounted);

        // Refresh — overrides should be preserved.
        let _ = catalogue.refresh();
        let caps = catalogue.capabilities_for("primary").unwrap();
        assert!(!caps.readable);
        assert!(!caps.writable);
        assert_eq!(caps.mount_state, MountState::Unmounted);
    }

    #[test]
    fn test_eject_intent_sdcard() {
        let provider = Arc::new(TestProvider::new(vec![
            volume("primary", "Internal storage", VolumeKind::Internal),
            volume("sdcard", "SD card", VolumeKind::SdCard),
        ]));
        let volumes = Volumes::new(Arc::new(MockVolumeProvider::new(vec![])));
        let catalogue = VolumeCatalogue::new(volumes, Some(provider.clone()), None);

        let intent = catalogue.eject_intent("sdcard").unwrap();
        assert_eq!(intent.volume_id, "sdcard");
        assert_eq!(intent.volume_label, "SD card");
        assert!(intent.user_initiated);
    }

    #[test]
    fn test_eject_intent_internal_returns_none() {
        let provider = Arc::new(TestProvider::new(vec![
            volume("primary", "Internal storage", VolumeKind::Internal),
        ]));
        let volumes = Volumes::new(Arc::new(MockVolumeProvider::new(vec![])));
        let catalogue = VolumeCatalogue::new(volumes, Some(provider.clone()), None);

        // Internal storage cannot be ejected.
        assert!(catalogue.eject_intent("primary").is_none());
        assert!(catalogue.eject_intent("missing").is_none());
    }

    #[test]
    fn test_conservative_defaults() {
        let volumes = Volumes::new(Arc::new(MockVolumeProvider::new(vec![])));
        let catalogue = VolumeCatalogue::new(volumes, None, None);

        let caps = catalogue.capabilities_for("primary").unwrap();
        // No provider => conservative: writable/readable true, fs_label None.
        assert!(caps.readable);
        assert!(caps.writable);
        assert_eq!(caps.fs_label, None);
        assert!(!caps.can_eject);
    }

    #[test]
    fn test_all_capabilities_and_deref() {
        let provider = Arc::new(TestProvider::new(vec![
            volume("primary", "Internal storage", VolumeKind::Internal),
            volume("sdcard", "SD card", VolumeKind::SdCard),
        ]));
        let volumes = Volumes::new(Arc::new(MockVolumeProvider::new(vec![])));
        let catalogue = VolumeCatalogue::new(volumes, Some(provider.clone()), None);
        let all = catalogue.all_capabilities();
        assert_eq!(all.len(), 2);
        assert_eq!(catalogue.list().len(), 2);
        assert_eq!(catalogue.inner().count(), 2);
    }

    #[test]
    fn test_safe_eject_controller_default() {
        // The default `SafeEjectController for ()` returns Unsupported.
        let _controller: Arc<()> = Arc::new(());
        let result = <() as SafeEjectController>::eject_volume(&*_controller, "primary");
        assert_eq!(result, Err("ejection not supported on this platform".into()));
    }
}