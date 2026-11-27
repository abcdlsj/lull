/**
 * Builds the Lull app icon SVGs, menu bar template icons, and all macOS Tauri icon assets.
 *
 * Follows the machined architectural slab family of kip/hark/gaze/zoet/quiet/beck:
 *   - macOS body: 824x824 superellipse (n=5) on a 1024 canvas, 100 px safe margin
 *   - Plate: deep warm twilight-charcoal gradient (#262E2E -> #171B1C -> #0F1213)
 *     with subtle top-light inner rim highlight
 *   - Mark: precision-milled bowed upper eyelid arch + quiet lower horizon slab
 *     cradling a luminous mist-sage distant gaze focal orb
 *   - Optical 3-tier sizing: machined porcelain (>32 px), crisp flat (24-32 px),
 *     and widened-aperture small (16 px)
 *   - Menu bar monochrome template icons: tray-active.png & tray-suppressed.png (32x32 @2x)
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

const iconDir = dirname(fileURLToPath(import.meta.url));
const repoRoot = join(iconDir, "..", "..");
const tauriIconsDir = join(repoRoot, "apps", "daemon", "src-tauri", "icons");
const svgOnly = process.argv.includes("--svg-only");

const fmt = (n) => n.toFixed(2);

/** macOS body: 824x824 superellipse (n=5) centered on the canvas, 100 px safe margin. */
function squircle(radius = PLATE_A, steps = 720, digits = 2) {
  const pts = [];
  for (let i = 0; i < steps; i++) {
    const t = (i / steps) * 2 * Math.PI;
    const ct = Math.cos(t);
    const st = Math.sin(t);
    const x = C + radius * Math.sign(ct) * Math.abs(ct) ** (2 / PLATE_N);
    const y = C + radius * Math.sign(st) * Math.abs(st) ** (2 / PLATE_N);
    pts.push(`${x.toFixed(digits)} ${y.toFixed(digits)}`);
  }
  return `M${pts.join("L")}Z`;
}

/**
 * Generates a precision-milled bowed eyelid arch path centered horizontally at C.
 * Computes exact analytical offset curves along y(t) = baseY - peakRise * sin(pi * t)
 * with tangent-aligned semicircular endcaps so the silhouette is uniformly thick and
 * completely free of endcap kinks.
 */
function buildArchPath({ halfSpan, baseY, peakRise, thickness, steps = 96 }) {
  const r = thickness / 2;
  const centerPt = (t) => {
    const x = C - halfSpan + 2 * halfSpan * t;
    const y = baseY - peakRise * Math.sin(Math.PI * t);
    return [x, y];
  };
  const normalAt = (t) => {
    const dx = 2 * halfSpan;
    const dy = -peakRise * Math.PI * Math.cos(Math.PI * t);
    const len = Math.hypot(dx, dy);
    // Outward-upward unit normal: (dy / len, -dx / len)
    return [dy / len, -dx / len];
  };

  const upper = [];
  const lower = [];
  for (let i = 0; i <= steps; i++) {
    const t = i / steps;
    const [cx, cy] = centerPt(t);
    const [nx, ny] = normalAt(t);
    upper.push([cx + nx * r, cy + ny * r]);
    lower.push([cx - nx * r, cy - ny * r]);
  }

  const cmds = [`M ${fmt(upper[0][0])} ${fmt(upper[0][1])}`];
  for (let i = 1; i < upper.length; i++) {
    cmds.push(`L ${fmt(upper[i][0])} ${fmt(upper[i][1])}`);
  }
  const endLow = lower[lower.length - 1];
  cmds.push(`A ${fmt(r)} ${fmt(r)} 0 0 1 ${fmt(endLow[0])} ${fmt(endLow[1])}`);
  for (let i = lower.length - 2; i >= 0; i--) {
    cmds.push(`L ${fmt(lower[i][0])} ${fmt(lower[i][1])}`);
  }
  cmds.push(`A ${fmt(r)} ${fmt(r)} 0 0 1 ${fmt(upper[0][0])} ${fmt(upper[0][1])}`);
  cmds.push("Z");
  return cmds.join(" ");
}

/** Quiet lower horizon bar with true pill ends. */
function buildHorizonPath({ halfSpan, centerY, thickness }) {
  const x = C - halfSpan;
  const y = centerY - thickness / 2;
  const w = halfSpan * 2;
  const r = thickness / 2;
  return [
    `M ${fmt(x + r)} ${fmt(y)}`,
    `H ${fmt(x + w - r)}`,
    `A ${fmt(r)} ${fmt(r)} 0 0 1 ${fmt(x + w - r)} ${fmt(y + thickness)}`,
    `H ${fmt(x + r)}`,
    `A ${fmt(r)} ${fmt(r)} 0 0 1 ${fmt(x + r)} ${fmt(y)}`,
    "Z",
  ].join(" ");
}

const platePath = squircle(PLATE_A);
const rimPath = squircle(PLATE_A - 3);

function buildMetalSvg() {
  const arch = buildArchPath({
    halfSpan: 246,
    baseY: 468,
    peakRise: 162,
    thickness: 76,
  });
  const horizon = buildHorizonPath({
    halfSpan: 222,
    centerY: 654,
    thickness: 66,
  });
  const dotCx = C;
  const dotCy = 526;
  const dotR = 64;

  return `<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">
  <defs>
    <radialGradient id="plateGrad" cx="38%" cy="22%" r="86%" fx="36%" fy="20%">
      <stop offset="0%" stop-color="#283132"/>
      <stop offset="52%" stop-color="#181C1E"/>
      <stop offset="100%" stop-color="#0E1112"/>
    </radialGradient>
    <linearGradient id="rimGrad" x1="20%" y1="0%" x2="80%" y2="100%">
      <stop offset="0%" stop-color="#DCEEE7" stop-opacity="0.20"/>
      <stop offset="45%" stop-color="#A8C4BA" stop-opacity="0.06"/>
      <stop offset="100%" stop-color="#000000" stop-opacity="0.25"/>
    </linearGradient>
    <linearGradient id="archGrad" x1="18%" y1="0%" x2="82%" y2="100%">
      <stop offset="0%" stop-color="#FCFBF8"/>
      <stop offset="65%" stop-color="#EFECE4"/>
      <stop offset="100%" stop-color="#DAD6CC"/>
    </linearGradient>
    <linearGradient id="horizonGrad" x1="15%" y1="0%" x2="85%" y2="100%">
      <stop offset="0%" stop-color="#ECE9E1"/>
      <stop offset="100%" stop-color="#C8C4B9"/>
    </linearGradient>
    <radialGradient id="orbGrad" cx="38%" cy="32%" r="72%">
      <stop offset="0%" stop-color="#D4F2E7"/>
      <stop offset="55%" stop-color="#98CEBA"/>
      <stop offset="100%" stop-color="#6AA692"/>
    </radialGradient>
    <radialGradient id="orbGlow" cx="50%" cy="50%" r="50%">
      <stop offset="0%" stop-color="#8ACAB3" stop-opacity="0.28"/>
      <stop offset="100%" stop-color="#8ACAB3" stop-opacity="0"/>
    </radialGradient>
    <filter id="lift" x="-20%" y="-20%" width="140%" height="145%">
      <feDropShadow dx="0" dy="14" stdDeviation="16" flood-color="#040708" flood-opacity="0.52"/>
    </filter>
  </defs>

  <path d="${platePath}" fill="url(#plateGrad)"/>
  <path d="${rimPath}" fill="none" stroke="url(#rimGrad)" stroke-width="5"/>

  <circle cx="${dotCx}" cy="${dotCy}" r="180" fill="url(#orbGlow)"/>

  <g filter="url(#lift)">
    <path d="${arch}" fill="url(#archGrad)"/>
    <circle cx="${dotCx}" cy="${dotCy}" r="${dotR}" fill="url(#orbGrad)"/>
    <path d="${horizon}" fill="url(#horizonGrad)"/>
  </g>
</svg>
`;
}

function buildFlatSvg() {
  const arch = buildArchPath({
    halfSpan: 252,
    baseY: 462,
    peakRise: 168,
    thickness: 84,
  });
  const horizon = buildHorizonPath({
    halfSpan: 226,
    centerY: 668,
    thickness: 74,
  });

  return `<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">
  <path d="${platePath}" fill="#171C1D"/>
  <path d="${arch}" fill="#FAF9F5"/>
  <circle cx="${C}" cy="528" r="68" fill="#99CEBA"/>
  <path d="${horizon}" fill="#E6E3DB"/>
</svg>
`;
}

function buildSmallSvg() {
  const arch = buildArchPath({
    halfSpan: 262,
    baseY: 454,
    peakRise: 178,
    thickness: 98,
  });
  const horizon = buildHorizonPath({
    halfSpan: 234,
    centerY: 684,
    thickness: 88,
  });

  return `<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">
  <path d="${platePath}" fill="#171C1D"/>
  <path d="${arch}" fill="#FFFFFF"/>
  <circle cx="${C}" cy="528" r="76" fill="#A5DAC6"/>
  <path d="${horizon}" fill="#ECEAE3"/>
</svg>
`;
}

function buildTrayActiveSvg() {
  // 16x16pt optical grid drawn on 32x32 viewBox, pure #000000 for macOS template image
  return `<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" width="32" height="32">
  <path d="M 4.5 15.2 C 9.2 7.8, 22.8 7.8, 27.5 15.2" fill="none" stroke="#000000" stroke-width="2.9" stroke-linecap="round"/>
  <circle cx="16" cy="17.2" r="3.1" fill="#000000"/>
  <line x1="7.5" y1="23.6" x2="24.5" y2="23.6" stroke="#000000" stroke-width="2.6" stroke-linecap="round"/>
</svg>
`;
}

function buildTraySuppressedSvg() {
  // Subtle hollow / slashed state indicating meeting/projection shield is active
  return `<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" width="32" height="32">
  <path d="M 4.5 15.2 C 9.2 7.8, 22.8 7.8, 27.5 15.2" fill="none" stroke="#000000" stroke-width="2.6" stroke-linecap="round" opacity="0.45"/>
  <circle cx="16" cy="17.2" r="2.8" fill="none" stroke="#000000" stroke-width="2.2" opacity="0.55"/>
  <line x1="7.5" y1="23.6" x2="24.5" y2="23.6" stroke="#000000" stroke-width="2.4" stroke-linecap="round" opacity="0.45"/>
  <line x1="6.2" y1="25.8" x2="25.8" y2="6.2" stroke="#000000" stroke-width="2.5" stroke-linecap="round"/>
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

// Render monochrome menu bar template icons (32x32 for @2x Retina 16pt)
writeFileSync(join(tauriIconsDir, "tray-active.png"), renderSvgToPng(trayActiveSvgPath, 32));
writeFileSync(join(tauriIconsDir, "tray-suppressed.png"), renderSvgToPng(traySuppressedSvgPath, 32));

// macOS ICNS via iconutil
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
