# RustyFiles logo

The RustyFiles mark is a warm ivory folder carrying a bold geometric **R**, set on a rust-orange tile with a peach back flap. It keeps the existing RustyFiles identity: rust-orange accent, warm neutrals, crisp file-manager geometry, no gradients or stock template shapes.

## Files

| File | Use |
|---|---|
| `logo.svg` | Primary app/web/social mark with rounded rust-orange tile |
| `logo-mark.svg` | Transparent folder-and-R mark for dark/light surfaces |
| `logo-monochrome.svg` | Single-colour silhouette for Android themed icons |
| `logo-preview.png` | 512 px preview of `logo.svg` |
| `logo-monochrome-preview.png` | 512 px preview of the monochrome mark over warm charcoal |
| `render_preview.py` | Regenerates both previews with Python's standard library only (no third-party packages): `python3 branding/render_preview.py` |

Android launcher resources live in `android/app/src/main/res/`:

- `drawable/ic_launcher_fg.xml` — two-tone folder + R foreground (108 dp viewport, 66 dp safe zone)
- `drawable/ic_launcher_mono.xml` — even-odd monochrome silhouette
- `mipmap-anydpi-v26/ic_launcher.xml`, `ic_launcher_round.xml` — adaptive icon wiring
- `values/colors.xml` — `#E8622C` rust-orange background

The in-app sidebar brand badge uses the matching `R` monogram.

## Palette

| Role | Hex |
|---|---|
| Rust-orange tile | `#E8622C` |
| Peach back flap | `#FFD2B3` |
| Warm ivory front | `#FFF7F0` |
| Charcoal R | `#231A16` |

## Clear space and sizes

Keep clear space of at least 25% of the mark's width around the folder glyph. The mark is designed to read at 24–48 px; the folder and R remain within Android's 66 dp adaptive-icon safe zone on circular, squircle and rounded-square masks.
