# Pitfalls, verified facts, environment traps

## Environment (Windows dev box `C:\Users\Sharif`)
- **No cargo/rustc locally.** Code compiles only in Codespace `shiny-spoon-r7r79q6479w435xg5` (`/workspaces/rfa-android-src`, Rust at `~/.cargo/bin`). Node 24 + npm exist locally.
- GitHub CLI is **not on PATH** in clean subagent shells: use `"$env:LOCALAPPDATA\gh-cli\bin\gh.exe"`. Verify with `Test-Path`.
- `git push` from the local clone worked only after `gh auth setup-git`; if a push hangs/fails, re-run `& "$env:LOCALAPPDATA\gh-cli\bin\gh.exe" auth setup-git`.
- Codespace SSH boilerplate (PowerShell):
  ```powershell
  $script = @'
  export PATH="$HOME/.cargo/bin:$PATH"
  cd /workspaces/rfa-android-src
  git fetch -q origin rust-rewrite && git reset -q --hard origin/rust-rewrite
  cargo test -p rfa-ui --lib 2>&1 | tail -n 40
  '@
  $b64 = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($script))
  & "$env:LOCALAPPDATA\gh-cli\bin\gh.exe" codespace ssh -c shiny-spoon-r7r79q6479w435xg5 -- "echo $b64 | base64 -d | bash"
  ```
  Long/complex scripts should be base64-encoded; avoid nested quotes.
- **Push lock**: only one agent pushes at a time. Concurrent commits from multiple agents are fine if each stages explicit paths (`git add <file> ...`), never `git add -A`. If push is rejected non-fast-forward: `git pull --rebase origin rust-rewrite` then push (or ask orchestrator).
- `scripts/cs-slint-check.ps1 [-Entry file.slint] [-Tail N]` tars the **local** `crates/rfa-ui/ui` dir, uploads base64 to `/tmp/slintcheck`, and runs `cargo check` on a tiny standalone Slint project (entry defaults to app.slint). It does NOT need git push; ideal for iterating on Slint files. First run downloads crates (minutes); later runs are fast. If the tarball upload is slow/fails, retry.
- Prototype screenshots for visual diff: `C:\Users\Sharif\AppData\Local\Temp\opencode\proto-shots\` (15 PNGs). Lucide static SVGs: `%TEMP%\lucide-dl\package\icons\*.svg` (v1.95.0).

## Slint 1.19.1 facts (verified from crate sources in `/tmp/slint-src`)
- `TextInput` has **no placeholder** — draw a `Text` overlay when text is empty (see `RfTextField`).
- `Image` has **no rotation** property; `ImageFit` for Path is `fit: contain` (also `fill`, `cover`, `preserve`). `Path` has `viewbox-width`, `viewbox-height`, `fill`, `stroke`, `stroke-width`, `stroke-line-cap`, `stroke-line-join`, `stroke-miter-limit`, `stroke-dash-array`, `fit`, `commands`.
- `Path.commands` accepts SVG path commands (uppercase M/L/H/V/C/S/Q/T/A/Z and lowercase relative variants, per the SVGs generated into icons.slint; if compile rejects a command form, convert to absolute M/L/C/Q/Z).
- Slint has no `FlowLayout`; `GridLayout` does not wrap. For wrapping grids use `FlexboxLayout { wrap: wrap; }` if it compiles, else fixed column `GridLayout`/`HorizontalLayout` rows, or horizontal ListView.
- `ListView`: vertical by default; `for x[i] in model` exposes index; `model.length`.
- `ScrollView { VerticalLayout { ... } }` / `Flickable`.
- Layout: `HorizontalLayout`, `VerticalLayout`, `GridLayout { columns: 4; }`, padding via `padding-*`, `spacing`; `HorizontalLayout { alignment: start|center|end|space-between|space-around; }`.
- Text: `overflow: elide; wrap: no-wrap;` or `wrap: word-wrap;`. Font weight is numeric (600/700). Letter spacing via `letter-spacing: 0.05em`.
- TouchArea: `clicked`, `double-clicked`, `pressed`, `has-hover`, `mouse-cursor: pointer;`; `enabled`.
- `PopupWindow` exists for menus; if troublesome use inline overlay Rectangles with `visible`.
- Colours: `rgba(r,g,b,a)` (0..1 floats) — no 8-digit hex with alpha in Slint. `transparent` is a valid colour.
- `Rectangle`: `background`, `border-width`, `border-color`, `border-radius`, `clip: true`, `opacity`; gradients via `@linear-gradient(...)` or `background: @linear-gradient(90deg, c1 0%, c2 100%)` (not needed much).
- Animation: `animate x { duration: 120ms; easing: ease-out; }` inside elements (optional).
- Structs can contain arrays and nested structs; `VmStore.vm` globals hold `AppVm`. Slint struct values in Rust: `NodeVm { field: ..., }` (snake_case fields), `ModelRc<T>` for arrays (`slint::ModelRc::new(slint::VecModel::from(vec))`), `SharedString`, `slint::Color::from_rgb_u8` / `from_argb_u8`.
- Callbacks: `AppActions.action(...)` global callback can be set from Rust via `ui.global::<AppActions>().on_action(move |name, arg, arg2, flag| ...)` (names: `SharedString`). (KIT agent verified compile of types/widgets; check progress log for status.)
- Don't write `return` inside Slint property bindings; use ternary `cond ? a : b`. `if` blocks are allowed inside layouts/elements.
- Custom components can't expose raw child slots except `@children`; avoid complex generics/templates.

## Process lessons
- Blind-written Rust from the first port had compile errors; RUSTFIX agent fixed them in Codespace (see progress log). Always compile in Codespace before trusting code.
- View files were written in parallel against `UI_CONTRACT.md`; **expect contract drift and Slint syntax errors** when compiling them together. When that happens: fix the view to match the contract, or (if the contract is wrong/missing a field) update `UI_CONTRACT.md`, `types.slint` and `vm.rs` together.
- The `modals/preview` agent could not run the check script (gh CLI not on PATH) — its files are unverified until someone runs `cs-slint-check.ps1 -Entry modals.slint` / `preview.slint`.
- Subagent reports are claims, not proof: check git status and actual compile output.
