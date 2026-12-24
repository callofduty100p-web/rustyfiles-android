# RustyFiles Android — Next Agent Context

**Repo:** `/data/data/com.termux/files/home/rustyfiles-android`
**Branch:** `rust-rewrite` (do NOT touch `main`)
**Last commit:** `3584d8d` (this context file)
**Previous:** `908c116`, `965c41a`, `95614bd`
**Remote:** `https://github.com/callofduty100p-web/rustyfiles-android` (pushed on `rust-rewrite`)
**Working tree:** clean

---

## Constraint reminder

No local Rust/Slint toolchain, builds, or tests. All validation runs in GitHub
Actions by committing/pushing on branch `rust-rewrite`. Workflows trigger on
push to `rust-rewrite`.

---

## CI status (last check, commit 908c116)

| Workflow | Run ID | Result |
|----------|--------|--------|
| Host Tests | 51649742439 | FAILED |
| Android Build | 51649742338 | FAILED |

**Rust/clippy side now passes.** The remaining blocker is **Slint compilation** in
`rfa-ui`'s build script.

---

## The core problem

Slint 1.19 conditional elements only support this form (confirmed from
slint-ui/slint v1.19.1 docs, "Repetition and Conditional Elements"):

```slint
if condition : id := Element { }
```

There is **no `else`** and **no `else if`** for conditional elements at the
Slint element level. Every `if cond : Element { } ... else : ... / else if : ...`
chain must be rewritten as separate `if` statements with negated guards.

### Fix pattern

```slint
BEFORE (INVALID in Slint 1.19):
    if condA : ElementA { ... }
    } else if condB : ElementB { ... }   // invalid
    } else : ElementC { ... }            // invalid

AFTER (VALID):
    if condA : ElementA { ... }
    if !condA && condB : ElementB { ... }
    if !condA && !condB : ElementC { ... }
```

### What to leave alone

`else {}` inside `clicked => { ... }` Rust closures (inside `=> { ... }`) is
valid Rust/Slint expression syntax — **leave it alone**. Only `else :` / `else
if :` at Slint element level (child of a component body) is invalid.

---

## Every `else :` / `else if :` site from CI logs

CI command to regenerate this list:

```bash
gh run view <run-id> --log-failed | sed 's/\x1b\[[0-9;]*m//g' \
  | grep -oE 'ui/[a-z-]+\.slint:[0-9]+:[0-9]+' | sort -u
```

### browser.slint

| Line | Code | Matches opening `if` | Fix |
|------|------|---------------------|-----|
| 174 | `} else : Rectangle {` | line 56: `if pane.selected-count > 0 : Rectangle {` | close block, then `if !(pane.selected-count > 0) : Rectangle { ... }` |
| 410 | `} else if pane.view-mode == "list" : ScrollView {` | line 392: `if pane.empty : VerticalLayout {` | `if !(pane.empty) && pane.view-mode == "list" : ScrollView { ... }` |
| 502 | `} else : ScrollView {` | line 392: `if pane.empty : VerticalLayout {` | `if !(pane.empty) && pane.view-mode != "list" : ScrollView { ... }` |
| 553 | `} else : VerticalLayout {` | line 533: `if pane.selected-count > 0 : Rectangle {` | `if !(pane.selected-count > 0) : VerticalLayout { ... }` |
| 684 | `} else : Rectangle {` | line 645: `if pane.selected-count > 0 : Rectangle {` | `if !(pane.selected-count > 0) : Rectangle { ... }` |
| 940 | `} else if pane.view-mode == "list" : VerticalLayout {` | line 922: `if pane.empty : VerticalLayout {` | `if !(pane.empty) && pane.view-mode == "list" : VerticalLayout { ... }` |
| 1026 | `} else : ScrollView {` | line 922: `if pane.empty : VerticalLayout {` | `if !(pane.empty) && pane.view-mode != "list" : ScrollView { ... }` |
| 1387 | `} else : FileChip {` | line 837: `if !pane.in-archive` | `if pane.in-archive : FileChip { ... }` |
| 1499 | `} else : FileChip {` | line 837: `if !pane.in-archive` | `if pane.in-archive : FileChip { ... }` |

### collections.slint

No `else :` chains found (already clean). NodeVm import already added; items typed
`<[NodeVm]>`.

### ferry.slint

| Line | Code | Matches opening `if` | Fix |
|------|------|---------------------|-----|
| 92 | `} else : VerticalLayout {` | `if VmStore.vm.ferry.incoming-empty : Rectangle {` (near line 85) | `if !(VmStore.vm.ferry.incoming-empty) : VerticalLayout { ... }` |
| 198 | `} else : VerticalLayout {` | `if VmStore.vm.ferry.peers-empty : Rectangle {` (near line 190) | `if !(VmStore.vm.ferry.peers-empty) : VerticalLayout { ... }` |
| 301 | `} else if VmStore.vm.ferry.queued-empty && !VmStore.vm.ferry.peers-empty : Rectangle {` | opening `if` chain starts before line 250 | convert whole chain to separate `if`s |
| 475 | `} else : Text {` | line 459: `if incoming-data.pending : HorizontalLayout {` | `if !incoming-data.pending : Text { ... }` |
| 592 | `} else : RfButton {` | `if queued-count > 0 : RfButton {` (near line 459) | `if !(queued-count > 0) : RfButton { ... }` |

### inspector.slint

| Line | Code | Matches opening `if` | Fix |
|------|------|---------------------|-----|
| 31 | `} else : ScrollView {` | line 24: `if !VmStore.vm.inspector.has-node : VerticalLayout {` | `if VmStore.vm.inspector.has-node : ScrollView { ... }` |
| 82 | `} else if VmStore.vm.inspector.node.is-dir : AppIcon {` | line 76: `if Assets.has-thumb(...) : Image {` | `if !(has-thumb) && is-dir : AppIcon { ... }` |
| 87 | `} else : FileChip {` | line 76: `if Assets.has-thumb(...) : Image {` | `if !(has-thumb) && !is-dir : FileChip { ... }` |
| 261 | `} else if checksum.character-count > 0 : Text {` | line 235: `if computing : HorizontalLayout {` | `if !computing && checksum.character-count > 0 : Text { ... }` |
| 270 | `} else : TouchArea {` | line 235: `if computing : HorizontalLayout {` | `if !computing && checksum.character-count == 0 : TouchArea { ... }` |

### operations.slint

| Line | Code | Matches opening `if` | Fix |
|------|------|---------------------|-----|
| 150 | `} else : VerticalLayout {` | `if VmStore.vm.operations.jobs-empty : Rectangle {` (near line 140) | `if !(jobs-empty) : VerticalLayout { ... }` |
| 207 | `} else : VerticalLayout {` | `if VmStore.vm.operations.journal-empty : Rectangle {` (near line 195) | `if !(journal-empty) : VerticalLayout { ... }` |

### preview.slint

| Line | Code | Matches opening `if` | Fix |
|------|------|---------------------|-----|
| 163 | `else if VmStore.vm.preview.kind == "video" \|\| ... : Rectangle {` | line 120: `if VmStore.vm.preview.kind == "image" : Rectangle {` | separate `if` with negated guard |
| 246 | `else if VmStore.vm.preview.kind == "text" \|\| ... : Rectangle {` | line 120 chain | separate `if` with negated guard |
| 361 | `else if VmStore.vm.preview.kind == "archive" : Rectangle {` | line 120 chain | separate `if` with negated guard |
| 487 | `else if VmStore.vm.preview.kind == "binary" : Rectangle {` | line 120 chain | separate `if` with negated guard |
| 514 | `else if VmStore.vm.preview.kind == "folder" : Rectangle {` | line 120 chain | separate `if` with negated guard |
| 547 | `else : Rectangle {` | line 120 chain | `if !(all previous kind checks) : Rectangle { ... }` |

Note: preview.slint lines 163/246/361/487/514/547 start with `else if`/`else` on their own line (not `} else if` on the same line as a closing brace). The opening `if` chain starts at line 120. Convert the entire chain to separate `if` statements.

### remote.slint

| Line | Code | Matches opening `if` | Fix |
|------|------|---------------------|-----|
| 194 | `} else : VerticalLayout {` | `if VmStore.vm.remote.empty : Rectangle {` (near line 187) | `if !(VmStore.vm.remote.empty) : VerticalLayout { ... }` |
| 302 | `} else : Badge {` | line 187: `if VmStore.vm.remote.empty : Badge {` ... actually `if connection-data.connected : Badge {` near line 298 | `if !connection-data.connected : Badge { ... }` |
| 333 | `} else : RfButton {` | line 298: `if connection-data.connected : RfButton {` | `if !connection-data.connected : RfButton { ... }` |

### topbar.slint

| Line | Code | Matches opening `if` | Fix |
|------|------|---------------------|-----|
| 119 | `else : Rectangle {` | line 32: `if root.width >= 768px : Rectangle {` | `if !(root.width >= 768px) : Rectangle { ... }` |

### modals.slint & settings.slint

Lines listed below show `} else : ... {` but have **no matching Slint `if`** — they
are `else {}` inside `clicked => { ... }` Rust closures, which are valid.
**Leave them alone.**

- modals.slint: 216, 226, 239, 299, 309, 730
- settings.slint: 69, 83, 95, 117, 131, 140

### app.slint (cascading errors — fix views first)

| Line | Error |
|------|-------|
| 3 | `import { SidebarView, PhoneBottomBarView } from "sidebar.slint"` — PhoneBottomBarView not exported (sidebar.slint doesn't compile) |
| 6 | `import { BrowserView } from "browser.slint"` — BrowserView not exported (browser.slint doesn't compile) |
| 66 | Unknown element 'BrowserView' |
| 119 | Unknown element 'PhoneBottomBarView' |

These cascade from sidebar/browser compile errors. Fix the view `.slint` files first, then these resolve.

---

## Exact verification workflow

### 1. Edit the `.slint` files

Apply the `else :` / `else if :` → separate `if` conversions listed above.
Only edit `crates/rfa-ui/ui/*.slint` view files.

### 2. Commit and push

```bash
cd /data/data/com.termux/files/home/rustyfiles-android
git add -A
git commit -m "rfa-ui: convert Slint else:/else-if: chains to separate if statements"
git push origin rust-rewrite
```

### 3. Check CI

```bash
# List runs for this branch
gh run list --branch rust-rewrite --limit 4 \
  --json databaseId,workflowName,status,conclusion,headSha

# Get failed logs (ANSI stripped)
gh run view <run-id> --log-failed | sed 's/\x1b\[[0-9;]*m//g'

# Extract remaining Slint error locations
gh run view <run-id> --log-failed | sed 's/\x1b\[[0-9;]*m//g' \
  | grep -oE 'ui/[a-z-]+\.slint:[0-9]+:[0-9]+' | sort -u
```

### 4. Iterate

Repeat steps 1–3 until both workflows pass:
- Host Tests (`host-tests.yml`)
- Android Build (`android-build.yml`)

### 5. Remaining CI steps after Slint compiles

Once clippy + Slint compile pass, these still run in the same workflow:
- `cargo test --workspace`
- `cargo test -p rfa-net --features net`
- `cargo test --release -p rfa-core --test bench -- --ignored`
- `cargo deny check`
- `cargo fmt --all -- --check`

Do not claim these pass until CI shows green.

---

## Prior completed work (already committed)

- `crates/rfa-fs/src/watch.rs`: let-chain fix (clippy::collapsible_if resolved)
- All invalid Slint 1.19 property/semantic fixes: `radius:`→`border-radius:`,
  removed `border-side`/`border-left-width`/`border-right-width`/`border-right-color`/
  `border-width-bottom`/CSS-string `border:`, removed `text-underline-offset`/
  `tabular-nums`/`font-variant-numeric`, `run-spacing`→`spacing-vertical`,
  `row/column-spacing`→`spacing-vertical/horizontal`, `wrap: true`→`flex-wrap: wrap`,
  `vertical/horizontal-align:`→`vertical/horizontal-alignment:`,
  `alignment: center_x/y`→`cross-axis-alignment: center`, `text-transform`→`.to-uppercase()`,
  `.concat/.toString/.to-string/.slice`→`+` concatenation, `transform:[Rotate]`→`transform-rotation`,
  `image-fit: ImageFit.Contain`→`image-fit: contain`
- `collections.slint`: added `NodeVm` import; `items` typed `<[NodeVm]>`
- `crates/rfa-ops/`: fixed 5 clippy warnings (unused `MetadataExt` import,
  `derivable_impls` Default for `ConflictPolicy` with `allow` since behavior differs,
  `collapsible-if` in `progress.rs` → let-chain, `bind_instead_of_map` with `allow`,
  `unnecessary_sort_by` → `sort_by_key(Reverse)`)

---

## File locations

- Repo: `/data/data/com.termux/files/home/rustyfiles-android/`
- Slint views: `crates/rfa-ui/ui/*.slint`
- Context file (this): `AGENT_CONTEXT_NEXT.md` (also copied to phone Download)
- GitHub: `https://github.com/callofduty100p-web/rustyfiles-android/tree/rust-rewrite`

---

**No physical Android device available.** Compile/host verification only — do not
claim on-device verification or report unmeasured numbers.