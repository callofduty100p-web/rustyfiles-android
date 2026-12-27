# Smooth scrolling UI (initial code)

- In the initial code pass, `crates/rfa-ui/ui/browser.slint` uses `ListView` for the phone
  list (`pane.items`, 56 px rows) and the desktop list (`ListRow`, `row-height`), so only
  visible rows are instantiated instead of building every row inside `ScrollView`/`VerticalLayout`.
- `crates/rfa-ui/ui/collections.slint` adds a reusable `VirtualNodeList` (single `ListView`
  `for` child, 60 px `NodeRow`) and uses it for Favorites, Big files, Search results, Trash,
  Archives and Recent. Headers stay fixed above the list; `EmptyMessage` remains for empty
  states. Trash keeps `selectable: true` row checkboxes.
- No fake settings toggle was added: Slint 1.19 `ListView` has no per-list smoothing toggle;
  kinetic fling/virtualization is always on, and no observable app-level smooth-scrolling
  setting is exposed yet (documented as a gap for a later programmatic `scroll-to`/selection
  follow feature).
- Not compiled locally (code-first pass). Cloud `Android Build Check` will validate Slint
  syntax and `rfa-ui` compilation.
- TODO: per-tab/folder scroll restore, reduced-motion handling for programmatic scrolls,
  grid/dual-pane virtualization, and Perfetto frame-timing measurement on device.
