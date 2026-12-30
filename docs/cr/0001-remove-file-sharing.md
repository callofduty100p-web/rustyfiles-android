# CR 0001: remove file sharing

Owner request. Nearby device transfer ("Ferry") and the Android share sheet are removed.

- Crate `rfa-nearby` (WP-10) is deleted.
- `Platform::multicast_lock` leaves the `rfa-api` contract; only mDNS discovery used it.
- `ShellBackend::share_file` and `Bridge.shareFile` are deleted.
- `open_file` and its non-exported, read-only provider stay.
- SFTP/FTP remotes (`rfa-net`) are not sharing and stay.

Older records (case study, refactoring audit, earlier WP notes) still describe Ferry. They are
history, not requirements. `README.md` status figures predate this change.
