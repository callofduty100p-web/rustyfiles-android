# RustyFiles Android: remediation report

Base commit: `4008522`. Applied on branch `remediation/full-audit-fixes` from `rustyfiles-remediation.patch`.

The verification results below were recorded while preparing the supplied patch. This application environment had no Rust, Java, or Android toolchain, so the checks were not re-run here.

## Read this first
The APK ships `rfa-ui`, which depends on Slint and regex only. It shows seeded sample data and calls no backend crate, and CI does not package `rfa-android`. So the bugs below are real in the libraries, but users of the current APK cannot reach them. Wiring the UI to the backends is separate work.

## File sharing removed
- `rfa-nearby` crate, the Ferry/Transfers screens and state, and the "send" actions.
- Android share-sheet code, multicast lock and Wi-Fi permissions. `INTERNET` stays for SFTP/FTP.
- The same feature in the React prototype, design files, plan and CI smoke test.
- Kept: local copy/move, SFTP/FTP remotes, and "open with" (now read-only).
- Contract change recorded in `docs/cr/0001-remove-file-sharing.md`.

Remaining search matches are older records (case study, refactoring audit, earlier work-package and gate notes, upstream history), a few design docs and mockups with sample names or passing mentions, "share" used in the programming sense, and sample files named "Ferry_...jpg" and "ferry_crossing_clip.mp4".

## Fixes
| Problem | Fix |
|---|---|
| SAF passed internal `saf://` text to Android | Real document URIs; opaque child IDs resolved by name in Java |
| SAF overwrite could leave old bytes | Opens with `wt` |
| SAF cross-folder "rename" reported success | Returns Unsupported |
| SAF delete was recursive | Refuses non-empty folders |
| Unsynchronized listing sessions | `CursorSessions` with per-session locking |
| Metadata cancel deadlock (reproduced) | Receiver dropped before the worker is joined |
| Index loader could panic or loop on bad files | One validated parser for both loaders; atomic save |
| JNI exception handler called Java with an exception pending | Cleared first; panics caught; local references freed |
| Folder move deleted uncopied symlinks (reproduced) | Refused up front; source verified before deletion |
| Undo of "keep both" or "skip" hit the wrong file (reproduced) | Journal records the real destination |
| Undo could overwrite a newer file, or delete a filled new folder | Refused |
| Replace with several sources kept only the last (reproduced) | Refused |
| Partial folders left after a failed copy (reproduced) | Cleaned up |
| `rfa-index` did not build on its own | Declares the `serde` feature it needs |

## Verification
| Check | Before | After |
|---|---|---|
| Workspace tests (passed / failed / ignored) | 549 / 1 / 13 | 551 / 1 / 13 |
| clippy (after: warnings as errors), rustfmt | clean | clean |

- The one failure, `extract_preserves_mtime`, predates this work (fixture date is off by 7 days).
- `rfa-net` with `net`: 23 passed.
- `rfa-api`, `rfa-android`, `rfa-fs`, `rfa-index`, `rfa-ops` type-check for `aarch64-linux-android`.
- Java session stress test passed.
- Prototype: type-check clean, 27 tests pass. Its Vite build fails both before and after.

## Not verified
- No APK build and no device or emulator run (no Android SDK/NDK here).
- Java was compiled only against API 23: the same number of errors (11) before and after, from newer APIs.
- SAF changes have not run against a real document provider.
- Edited CI workflows, including new bottom-tab tap positions, have not run.
- Used Rust 1.100.0; the repo pins 1.100.1. `cargo deny` was not run.

## Remaining risks
- Release builds are signed with the debug key.
- Undoing a folder copy still deletes files added to that copy later.
- Cross-volume moves do not preserve modification times or sync parent folders.
- SAF name resolution costs extra queries and rejects duplicate names on opaque providers.
- Releasing a read-only folder grant may fail.
- Keyboard helpers in `Bridge.java` do not switch to the UI thread.
