# WP-9 — `rfa-ui`: Slint user interface

## Status

`ui/app.slint` shell is now wired to all presentation views (`SidebarView`, `TopBarView`, `HomeView`, `BrowserView`, `InspectorView`, `FavoritesView`, `BigFilesView`, `SearchView`, `TrashView`, `ArchivesView`, `RecentView`, `OperationsView`, `FerryView`, `RemoteView`, `SettingsView`, `ModalsView`, `PreviewView`, `PhoneBottomBarView`) and re-exports `VmStore`, `Assets`, and `AppActions` for the Rust host layer.

## Remaining Integration

- Add the Rust `store` / `vm` / `app` adapter layer bridging `model.rs`, `seed.rs`, `logic.rs`, and `ops.rs` to `AppVm` and `AppActions::on_action`.
- Compile and verify `.slint` files with `cargo check -p rfa-ui` in GitHub Actions CI.
- Connect live filesystem engines (`rfa-core`, `rfa-fs`, `rfa-ops`, `rfa-archive`, `rfa-thumb`, `rfa-index`, `rfa-preview`, `rfa-nearby`, optional `rfa-net`) behind the UI action dispatcher.

## CI verification (2026-12-25/26)

Host Tests run `51843256987` on `rust-rewrite` commit `9deee70` passed:
`cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`
(rfa-ui unit tests: 57 passed, 0 failed), `cargo test -p rfa-net --features net`,
release bench, `cargo deny check`, and `cargo fmt --all -- --check`.
Android Build Check passed on `c94041f`. Gate G1.1/G1.2/G1.6 were decided on 2026-12-26
(Slint 1.19.1; Slint Royalty-free 2.0; Play distribution deferred). Device frame/PSS
measurements and live engine integration remain pending (G1.5 / Wave 2).
