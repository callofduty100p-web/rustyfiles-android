# WP-9 — `rfa-ui`: Slint user interface

## Status

`ui/app.slint` shell is now wired to all presentation views (`SidebarView`, `TopBarView`, `HomeView`, `BrowserView`, `InspectorView`, `FavoritesView`, `BigFilesView`, `SearchView`, `TrashView`, `ArchivesView`, `RecentView`, `OperationsView`, `FerryView`, `RemoteView`, `SettingsView`, `ModalsView`, `PreviewView`, `PhoneBottomBarView`) and re-exports `VmStore`, `Assets`, and `AppActions` for the Rust host layer.

## Remaining Integration

- Add the Rust `store` / `vm` / `app` adapter layer bridging `model.rs`, `seed.rs`, `logic.rs`, and `ops.rs` to `AppVm` and `AppActions::on_action`.
- Compile and verify `.slint` files with `cargo check -p rfa-ui` in GitHub Actions CI.
- Connect live filesystem engines (`rfa-core`, `rfa-fs`, `rfa-ops`, `rfa-archive`, `rfa-thumb`, `rfa-index`, `rfa-preview`, `rfa-nearby`, optional `rfa-net`) behind the UI action dispatcher.
