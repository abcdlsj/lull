# Lull App Icon

Parametric vector source and reproducible generator for the `Lull` macOS app icon and monochrome menu bar template icons.

## Design

Built in the shared machined architectural slab family of `kip`, `hark`, `gaze`, `zoet`, `quiet`, and `beck`, tuned for Lull's calm visual-rest aesthetic:

- **Plate**: 824×824 superellipse (`n = 5`) on a 1024×1024 canvas (100 px macOS safe margin), deep warm twilight-charcoal gradient (`#262E2E → #171B1C → #0F1213`) with a restrained top-light rim highlight.
- **Mark**: Two precision-milled horizontal forms — a gently bowed upper eyelid arch and a grounded lower horizon bar — cradling a luminous mist-sage distant focal point (`#B8DFD0 → #7FB9A5`), evoking the 6-meter distant gaze at the heart of eye rest.
- **Optical variants**:
  - `appicon.svg` (`> 32 px`): top-left lit warm porcelain slabs (`#FCFBF8 → #DFDDD5`), mist-sage radial orb, and soft ambient lift shadow.
  - `appicon-flat.svg` (`24–32 px`): crisp flat `#FAF9F5` slabs and `#9AD0BC` dot on solid `#171C1D` with widened aperture.
  - `appicon-small.svg` (`16 px`): high-contrast simplified geometry with generous spacing for 16×16 pixel clarity.
- **Menu bar template icons**:
  - `tray-active.png` (32×32 `@2x` monochrome template): calm arched eyelid + dot.
  - `tray-suppressed.png` (32×32 `@2x` monochrome template): hollow resting mark with a subtle diagonal shield slash indicating active meeting/projection suppression.

## Regenerating

Requires Node.js, `rsvg-convert` (`brew install librsvg`), and macOS `iconutil` (for `.icns`).

```sh
# Regenerate source SVGs and render PNG/ICNS/tray assets into apps/daemon/src-tauri/icons/
node assets/icon/generate.mjs

# Regenerate source SVGs only
node assets/icon/generate.mjs --svg-only
```
