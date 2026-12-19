use std::sync::Arc;

use rfa_api::{Volume, VolumeKind, VolumeProvider};
use rfa_fs::Volumes;
use rfa_mock::fakes::FakeVolumeProvider;

struct PanicProvider;
impl VolumeProvider for PanicProvider {
    fn volumes(&self) -> Vec<Volume> {
        Vec::new()
    }
}

#[test]
fn standard_fake_volumes_are_listed_in_provider_order() {
    let volumes = Volumes::new(Arc::new(FakeVolumeProvider::standard()));
    let list = volumes.list();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].id, "primary");
    assert_eq!(list[0].kind, VolumeKind::Internal);
    assert_eq!(list[1].id, "sdcard");
    assert_eq!(list[1].kind, VolumeKind::SdCard);
    assert_eq!(volumes.count(), 2);
    assert_eq!(volumes.find("sdcard").unwrap().label, "SD card");
    assert!(volumes.find("missing").is_none());
    assert!(volumes.find("").is_none());
    assert_eq!(volumes.by_kind(VolumeKind::SdCard).len(), 1);
    assert_eq!(volumes.by_kind(VolumeKind::Usb).len(), 0);
}

#[test]
fn duplicate_ids_and_empty_fields_are_dropped_preserving_order() {
    let provider = FakeVolumeProvider::new(vec![
        Volume {
            id: "usb".into(),
            label: "USB drive".into(),
            kind: VolumeKind::Usb,
        },
        Volume {
            id: "usb".into(),
            label: "Duplicate USB".into(),
            kind: VolumeKind::Usb,
        },
        Volume {
            id: "".into(),
            label: "No id".into(),
            kind: VolumeKind::Other,
        },
        Volume {
            id: "no-label".into(),
            label: "".into(),
            kind: VolumeKind::Other,
        },
        Volume {
            id: "primary".into(),
            label: "Internal".into(),
            kind: VolumeKind::Internal,
        },
    ]);
    let volumes = Volumes::new(Arc::new(provider));
    let list = volumes.list();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].id, "usb");
    assert_eq!(list[0].label, "USB drive");
    assert_eq!(list[1].id, "primary");
    assert_eq!(volumes.by_kind(VolumeKind::Usb).len(), 1);
}

#[test]
fn empty_provider_yields_empty_list() {
    let volumes = Volumes::new(Arc::new(PanicProvider));
    assert!(volumes.list().is_empty());
    assert_eq!(volumes.count(), 0);
}
