/**
 * Builds the Lull app icon SVGs, menu bar template icons, and all macOS Tauri icon assets.
 *
 * Built in the exact machined architectural slab family of kip, hark, zoet, quiet, and beck:
 *   - Plate: 824x824 superellipse (n=5) on a 1024 canvas (100 px safe margin), solid obsidian #141416
 *   - Mark: A pure Euclidean disc (R = 252 px) cleaved along a serene -10 deg oblique horizon
 *     into two precision-milled shutter slabs — a heavier lowering upper dome (the resting lid)
 *     and a poised lower horizon segment — with exact tangent-matched circular corner fillets
 *     and brushed warm-silver top-left lighting (#FFFFFF -> #EFECE5 / #B0ABA1).
 *   - Optical 3-tier sizing: machined warm-silver (>32 px), crisp flat #FAF9F6 (24-32 px),
 *     and widened-slit bold flat #FAF9F6 (16 px)
 *   - Menu bar template icons: crisp 16pt (@2x 32x32) monochrome cleaved-shutter glyph
 *
 * Usage:
 *   node assets/icon/generate.mjs             # generate SVGs + render all PNG/ICNS assets
 *   node assets/icon/generate.mjs --svg-only  # regenerate source SVGs only
 */
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const C = 512;
const PLATE_A = 412;
const PLATE_N = 5;
const PLATE_BG = "#141416";

const iconDir = dirname(fileURLToPath(import.meta.url));
const repoRoot = join(iconDir, "..", "..");
const tauriIconsDir = join(repoRoot, "apps", "daemon", "src-tauri", "icons");
const svgOnly = process.argv.includes("--svg-only");

const fmt = (n) => n.toFixed(2);

/** macOS body: 824x824 superellipse (n=5) centered on the canvas, 100 px safe margin. */
function squircle(steps = 720, digits = 2) {
  const pts = [];
  for (let i = 0; i < steps; i++) {
    const t = (i / steps) * 2 * Math.PI;
    const ct = Math.cos(t);
    const st = Math.sin(t);
    const x = C + PLATE_A * Math.sign(ct) * Math.abs(ct) ** (2 / PLATE_N);
    const y = C + PLATE_A * Math.sign(st) * Math.abs(st) ** (2 / PLATE_N);
    pts.push(`${x.toFixed(digits)} ${y.toFixed(digits)}`);
  }
  return `M${pts.join("L")}Z`;
}

/**
 * Constructs a mathematically exact filleted circular cap (segment of a disc of radius R
 * cut by a horizontal chord y = yCut, with true circular corner fillets of radius `filletR`
 * tangent to both the outer circle and the straight chord).
 *
 * `isUpper = true` keeps the region y <= yCut (upper dome).
 * `isUpper = false` keeps the region y >= yCut (lower cradle).
 * Optionally shifts in local (dx, dy) and rotates by `angleDeg` around canvas center (C, C).
 */
function buildFilletedCap({ R, yCut, filletR, isUpper, dx = 0, dy = 0, angleDeg = -10 }) {
  // Clamp filletR safely so fillets never overlap
  const capHeight = isUpper ? R + yCut : R - yCut;
  const r = Math.min(filletR, capHeight * 0.44);

  // Fillet center lies at distance `r` inside the chord AND at distance `(R - r)` from circle center (0, 0).
  const fy = isUpper ? yCut - r : yCut + r;
  const fx = Math.sqrt(Math.max(0, (R - r) * (R - r) - fy * fy));

  // Tangent point on the outer circle (radial ray from origin through fillet center)
  const scale = R / (R - r);
  const rightOuter = [fx * scale, fy * scale];
  const leftOuter = [-fx * scale, fy * scale];

  // Tangent point on the straight chord
  const rightChord = [fx, yCut];
  const leftChord = [-fx, yCut];

  const rad = (angleDeg * Math.PI) / 180;
  const cos = Math.cos(rad);
  const sin = Math.sin(rad);
  const xform = ([x, y]) => {
    const sx = x + dx;
    const sy = y + dy;
    return [C + sx * cos - sy * sin, C + sx * sin + sy * cos];
  };

  const pLO = xform(leftOuter);
  const pRO = xform(rightOuter);
  const pRC = xform(rightChord);
  const pLC = xform(leftChord);

  if (isUpper) {
    // Clockwise: leftOuter -> big arc over top -> rightOuter -> fillet -> rightChord -> chord -> leftChord -> fillet -> leftOuter
    const largeArc = yCut > 0 ? 1 : 0;
    return [
      `M ${fmt(pLO[0])} ${fmt(pLO[1])}`,
      `A ${fmt(R)} ${fmt(R)} 0 ${largeArc} 1 ${fmt(pRO[0])} ${fmt(pRO[1])}`,
      `A ${fmt(r)} ${fmt(r)} 0 0 1 ${fmt(pRC[0])} ${fmt(pRC[1])}`,
      `L ${fmt(pLC[0])} ${fmt(pLC[1])}`,
      `A ${fmt(r)} ${fmt(r)} 0 0 1 ${fmt(pLO[0])} ${fmt(pLO[1])}`,
      "Z",
    ].join(" ");
  } else {
    // Clockwise: rightOuter -> big arc around bottom -> leftOuter -> fillet -> leftChord -> chord -> rightChord -> fillet -> rightOuter
    const largeArc = yCut < 0 ? 1 : 0;
    return [
      `M ${fmt(pRO[0])} ${fmt(pRO[1])}`,
      `A ${fmt(R)} ${fmt(R)} 0 ${largeArc} 1 ${fmt(pLO[0])} ${fmt(pLO[1])}`,
      `A ${fmt(r)} ${fmt(r)} 0 0 1 ${fmt(pLC[0])} ${fmt(pLC[1])}`,
      `L ${fmt(pRC[0])} ${fmt(pRC[1])}`,
      `A ${fmt(r)} ${fmt(r)} 0 0 1 ${fmt(pRO[0])} ${fmt(pRO[1])}`,
      "Z",
    ].join(" ");
  }
}

/**
 * Generates the two-slab cleaved resting shutter mark:
 *   - Upper heavy closing dome (covers upper ~55% of the disc, canted -10 deg)
 *   - Lower poised horizon cradle (slightly offset along the cleave axis for kinetic poise)
 */
function buildMark({ R = 252, upperCut = -6, lowerCut = 62, filletR = 26, shiftX = 14, angleDeg = -10 }) {
  const upperSlab = buildFilletedCap({
    R,
    yCut: upperCut,
    filletR,
    isUpper: true,
    dx: -shiftX * 0.5,
    dy: 0,
    angleDeg,
  });
  const lowerSlab = buildFilletedCap({
    R,
    yCut: lowerCut,
    filletR,
    isUpper: false,
    dx: shiftX * 0.5,
    dy: 0,
    angleDeg,
  });
  return { upperSlab, lowerSlab };
}

const platePath = squircle();

function buildMetalSvg() {
  const { upperSlab, lowerSlab } = buildMark({
    R: 254,
    upperCut: -4,
    lowerCut: 58,
    filletR: 26,
    shiftX: 16,
    angleDeg: -10,
  });
  return `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
  <!-- Generated by assets/icon/generate.mjs; edit the script, not this file. -->
  <path d="${platePath}" fill="${PLATE_BG}"/>
  <defs>
    <linearGradient id="slab-upper" x1="0.15" y1="0" x2="0.85" y2="1">
      <stop offset="0" stop-color="#FFFFFF"/>
      <stop offset="1" stop-color="#EFECE5"/>
    </linearGradient>
    <linearGradient id="slab-lower" x1="0.15" y1="0" x2="0.85" y2="1">
      <stop offset="0" stop-color="#FFFFFF"/>
      <stop offset="1" stop-color="#B0ABA1"/>
    </linearGradient>
    <filter id="lift" x="-25%" y="-25%" width="150%" height="160%">
      <feDropShadow dx="0" dy="18" stdDeviation="22" flood-color="#000000" flood-opacity="0.65"/>
    </filter>
  </defs>
  <g filter="url(#lift)">
    <path d="${upperSlab}" fill="url(#slab-upper)"/>
    <path d="${lowerSlab}" fill="url(#slab-lower)"/>
  </g>
</svg>
`;
}

function buildFlatSvg() {
  const { upperSlab, lowerSlab } = buildMark({
    R: 258,
    upperCut: -10,
    lowerCut: 68,
    filletR: 24,
    shiftX: 16,
    angleDeg: -10,
  });
  return `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
  <path d="${platePath}" fill="${PLATE_BG}"/>
  <path d="${upperSlab}" fill="#FAF9F6"/>
  <path d="${lowerSlab}" fill="#E6E3DC"/>
</svg>
`;
}

function buildSmallSvg() {
  const { upperSlab, lowerSlab } = buildMark({
    R: 266,
    upperCut: -16,
    lowerCut: 80,
    filletR: 22,
    shiftX: 14,
    angleDeg: -8,
  });
  return `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
  <path d="${platePath}" fill="${PLATE_BG}"/>
  <path d="${upperSlab}" fill="#FFFFFF"/>
  <path d="${lowerSlab}" fill="#FAF9F6"/>
</svg>
`;
}

function buildTrayActiveSvg() {
  // Exact scaled-down cleaved resting-shutter silhouette on 1024 -> 32 viewport for razor-sharp Retina rendering
  const { upperSlab, lowerSlab } = buildMark({
    R: 356,
    upperCut: -24,
    lowerCut: 108,
    filletR: 38,
    shiftX: 20,
    angleDeg: -10,
  });
  return `<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="32" height="32">
  <path d="${upperSlab}" fill="#000000"/>
  <path d="${lowerSlab}" fill="#000000"/>
</svg>
`;
}

function buildTraySuppressedSvg() {
  // Minimal hollow outline of the exact same cleaved shutter silhouette — no noisy slash.
  // At 16pt in the macOS menu bar: filled = active guard, hollow outline = silently yielded.
  const { upperSlab, lowerSlab } = buildMark({
    R: 344,
    upperCut: -28,
    lowerCut: 112,
    filletR: 38,
    shiftX: 20,
    angleDeg: -10,
  });
  return `<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="32" height="32">
  <path d="${upperSlab}" fill="none" stroke="#000000" stroke-width="64" stroke-linejoin="round"/>
  <path d="${lowerSlab}" fill="none" stroke="#000000" stroke-width="64" stroke-linejoin="round"/>
</svg>
`;
}

const metalSvgPath = join(iconDir, "appicon.svg");
const flatSvgPath = join(iconDir, "appicon-flat.svg");
const smallSvgPath = join(iconDir, "appicon-small.svg");
const trayActiveSvgPath = join(iconDir, "tray-active.svg");
const traySuppressedSvgPath = join(iconDir, "tray-suppressed.svg");

writeFileSync(metalSvgPath, buildMetalSvg());
writeFileSync(flatSvgPath, buildFlatSvg());
writeFileSync(smallSvgPath, buildSmallSvg());
writeFileSync(trayActiveSvgPath, buildTrayActiveSvg());
writeFileSync(traySuppressedSvgPath, buildTraySuppressedSvg());

console.log(
  "Generated SVGs: appicon.svg, appicon-flat.svg, appicon-small.svg, tray-active.svg, tray-suppressed.svg",
);

if (svgOnly) {
  process.exit(0);
}

function svgForSize(size) {
  if (size <= 16) return smallSvgPath;
  if (size <= 32) return flatSvgPath;
  return metalSvgPath;
}

function renderSvgToPng(svgPath, size) {
  const res = spawnSync("rsvg-convert", ["-w", String(size), "-h", String(size), svgPath], {
    maxBuffer: 32 * 1024 * 1024,
  });
  if (res.error) {
    throw new Error(
      `Failed to run rsvg-convert (${res.error.message}). Install librsvg (e.g. \`brew install librsvg\`).`,
    );
  }
  if (res.status !== 0) {
    throw new Error(`rsvg-convert failed for ${svgPath} @ ${size}px: ${res.stderr.toString("utf8")}`);
  }
  return res.stdout;
}

mkdirSync(tauriIconsDir, { recursive: true });

const pngOutputs = [
  ["32x32.png", 32],
  ["128x128.png", 128],
  ["128x128@2x.png", 256],
  ["icon.png", 1024],
];

for (const [filename, size] of pngOutputs) {
  writeFileSync(join(tauriIconsDir, filename), renderSvgToPng(svgForSize(size), size));
}

writeFileSync(join(tauriIconsDir, "tray-active.png"), renderSvgToPng(trayActiveSvgPath, 32));
writeFileSync(join(tauriIconsDir, "tray-suppressed.png"), renderSvgToPng(traySuppressedSvgPath, 32));

const tmpRoot = mkdtempSync(join(tmpdir(), "lull-icon-"));
const iconsetDir = join(tmpRoot, "icon.iconset");
mkdirSync(iconsetDir, { recursive: true });
try {
  const icnsSlots = [
    ["icon_16x16.png", 16],
    ["icon_16x16@2x.png", 32],
    ["icon_32x32.png", 32],
    ["icon_32x32@2x.png", 64],
    ["icon_128x128.png", 128],
    ["icon_128x128@2x.png", 256],
    ["icon_256x256.png", 256],
    ["icon_256x256@2x.png", 512],
    ["icon_512x512.png", 512],
    ["icon_512x512@2x.png", 1024],
  ];
  for (const [name, size] of icnsSlots) {
    writeFileSync(join(iconsetDir, name), renderSvgToPng(svgForSize(size), size));
  }
  const icnsOut = join(tauriIconsDir, "icon.icns");
  const iconutil = spawnSync("iconutil", ["-c", "icns", iconsetDir, "-o", icnsOut]);
  if (iconutil.error || iconutil.status !== 0) {
    throw new Error(
      `Failed to generate icon.icns via iconutil (${iconutil.error?.message ?? iconutil.stderr.toString("utf8")}).`,
    );
  }
} finally {
  rmSync(tmpRoot, { recursive: true, force: true });
}

console.log("Rendered Tauri macOS icons & menu bar templates into apps/daemon/src-tauri/icons/");
