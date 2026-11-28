# Lull App Icon

Parametric vector source and reproducible generator for the `Lull` macOS app icon and monochrome menu bar template icons.

## Design

Built in the shared machined architectural slab family of `kip`, `hark`, `zoet`, `quiet`, and `beck`:

- **Plate**: 824×824 superellipse (`n = 5`) on a 1024×1024 canvas (100 px macOS safe margin), solid obsidian `#141416`.
- **Mark**: A pure Euclidean disc (`R = 254 px`) cleaved along a `-10°` oblique horizon into two precision-milled shutter slabs — a heavier lowering upper dome (the resting lid) and a poised, softly offset lower horizon segment — finished with tangent-matched circular corner fillets (`26 px`) and brushed warm-silver top-left lighting.
- **Optical variants**:
  - `appicon.svg` (`> 32 px`): warm-silver linear gradients (`#FFFFFF → #EFECE5` upper dome, `#FFFFFF → #B0ABA1` lower cradle) with a soft lift drop shadow.
  - `appicon-flat.svg` (`24–32 px`): flat `#FAF9F6` / `#E6E3DC` with a wider negative-space slit for crisp small-size legibility.
  - `appicon-small.svg` (`16 px`): high-contrast bold slabs with a generous aperture for 16×16 pixel clarity.
- **Menu bar template icons**:
  - `tray-active.png` (32×32 `@2x` monochrome template): solid cleaved resting-shutter silhouette.
  - `tray-suppressed.png` (32×32 `@2x` monochrome template): minimal hollow outline of the same cleaved shutter, signaling active meeting/projection silence without visual clutter.

## Regenerating

Requires Node.js, `rsvg-convert` (`brew install librsvg`), and macOS `iconutil` (for `.icns`).

```sh
# Regenerate source SVGs and render PNG/ICNS/tray assets into apps/daemon/src-tauri/icons/
node assets/icon/generate.mjs

# Regenerate source SVGs only
node assets/icon/generate.mjs --svg-only
```
