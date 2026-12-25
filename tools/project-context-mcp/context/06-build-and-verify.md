# Build & verify recipes

All commands assume PowerShell in `C:\Users\Sharif\rf-rust` unless noted. `GH = "$env:LOCALAPPDATA\gh-cli\bin\gh.exe"`. Codespace id: `shiny-spoon-r7r79q6479w435xg5`. Codespace repo: `/workspaces/rfa-android-src`.

## A. Slint-only compile check (no git push needed)
```powershell
powershell -ExecutionPolicy Bypass -File scripts\cs-slint-check.ps1 -Entry browser.slint -Tail 100
powershell -ExecutionPolicy Bypass -File scripts\cs-slint-check.ps1 -Tail 100            # full ui/app.slint
```
How it works: tars `crates/rfa-ui/ui` → base64 → Codespace `/tmp/slintcheck` (minimal crate: slint =1.19.1 + slint-build =1.19.1, entry `ui/<Entry>`) → `cargo check`. Reads LOCAL files, so run after editing. Entry must contain at least one exported component. Output prints last N lines incl. `SLINTCHECK_EXIT=...` (note: pipeline exit code is from tail; look for "error:" lines).

## B. Full crate build + unit tests in Codespace
```powershell
# 1. stage ONLY your files, commit, push (needs push lock)
git add <explicit paths>
git commit -m "rfa-ui: ..."
git push origin rust-rewrite
# 2. run in Codespace
$script = @'
export PATH="$HOME/.cargo/bin:$PATH"
cd /workspaces/rfa-android-src
git fetch -q origin rust-rewrite && git reset -q --hard origin/rust-rewrite
cargo test -p rfa-ui --lib 2>&1 | tail -n 60
'@
$b64 = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($script))
& "$env:LOCALAPPDATA\gh-cli\bin\gh.exe" codespace ssh -c shiny-spoon-r7r79q6479w435xg5 -- "echo $b64 | base64 -d | bash"
```
Notes: the Codespace clone is build-only (never commit there; `git reset --hard origin/rust-rewrite` each time). For desktop binary build: `cargo build -p rfa-ui --features desktop --bin rustyfiles`. For errors: `cargo check -p rfa-ui 2>&1 | grep -E "^(error|warning: unused)" -A 8 | head -n 160`.

## C. Headless screenshots (planned, not yet implemented)
`cargo run -p rfa-ui --features desktop -- --screenshot home out.png --width 1280 --height 800`
uses `i-slint-backend-testing` + `slint::testing::init_integration_test_with_mock_time()` + `window.take_snapshot()`; compare with `C:\Users\Sharif\AppData\Local\Temp\opencode\proto-shots\*.png`. Needs a PNG encoder dep (e.g. `png` crate, host-only) because `take_snapshot()` returns `SharedPixelBuffer<Rgba8Pixel>`.
Prototype reference shots: `proto-shots` (desktop/phone variants of routes).

## D. File transfer fallback (no git)
Base64 a tar of specific files, append chunks via `gh codespace ssh ... "printf '%s' '<chunk>' >> /tmp/x.b64"`, decode with `base64 -d | tar -xzf - -C <dir>`. Used by `cs-slint-check.ps1` when a 50KB chunking loop is fine. Prefer git when the file is committed.

## E. Updating this project memory
After meaningful progress, update `context/01-progress.md`, `context/04-tasks.md`, and append to `context/01-progress-log.md` (MCP tools `update_task` / `log_progress` do this, or edit the markdown directly). Keep facts short and dated (UTC). The MCP `get_project_state` also returns live git + file inventory so stale docs are detectable.
