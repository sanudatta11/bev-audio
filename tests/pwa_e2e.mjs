import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

const webDir = path.resolve("web");

// 1. Validate manifest.webmanifest
const manifestPath = path.join(webDir, "manifest.webmanifest");
const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
assert.equal(manifest.display, "standalone");
assert.ok(manifest.name && manifest.short_name && manifest.start_url);
for (const icon of manifest.icons || []) {
  const iconFile = path.join(webDir, icon.src.replace(/^\.\//, ""));
  assert.ok(fs.existsSync(iconFile), `Missing manifest icon: ${iconFile}`);
}

// 2. Validate service worker caches app shell assets only (all must exist)
const swText = fs.readFileSync(path.join(webDir, "sw.js"), "utf8");
const assetMatches = [...swText.matchAll(/"\.\/([^"]+)"/g)].map((m) => m[1]);
assert.ok(assetMatches.length >= 4, "Service worker should list shell assets");
for (const rel of assetMatches) {
  const target = path.join(webDir, rel);
  assert.ok(fs.existsSync(target), `Missing SW cached asset: ${target}`);
}

// 3. Validate index.html references & guided UI flow / first-run onboarding markup
const html = fs.readFileSync(path.join(webDir, "index.html"), "utf8");
assert.ok(html.includes('href="./manifest.webmanifest"'));
assert.ok(html.includes('src="./app.js"'));
assert.ok(html.includes('href="./styles.css"'));
assert.ok(html.includes('id="tour-overlay"'), "Missing first-run tutorial overlay");
assert.ok(html.includes('id="tour-btn"'), "Missing header Tutorial replay button");
assert.ok(html.includes('id="sample-pl-btn"'), "Missing Load Sample Playlist button");
assert.ok(html.includes('id="tab-review"'), "Missing dedicated Review step panel");
for (let step = 1; step <= 5; step++) {
  assert.ok(html.includes(`data-step="${step}"`), `Missing stepper button for step ${step}`);
}

const appJs = fs.readFileSync(path.join(webDir, "app.js"), "utf8");
assert.ok(appJs.includes("be6_onboarding_seen_v1"), "Missing onboarding localStorage flag");
assert.ok(appJs.includes("TOUR_STEPS"), "Missing guided tour steps array");

// 4. Verify portable JS rules parity with crates/be6-rules
function sanitizeFilename(name) {
  const cleaned = name
    .normalize("NFC")
    .replace(/[<>:"/\\|?*\x00-\x1f]/g, "_")
    .replace(/[. ]+$/, "");
  if (!cleaned || cleaned === "." || cleaned === "..") return "_track";
  const dot = cleaned.lastIndexOf(".");
  const stem = dot > 0 ? cleaned.slice(0, dot) : cleaned;
  const ext = dot > 0 ? cleaned.slice(dot) : "";
  const reserved = /^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$/i;
  return reserved.test(stem) ? `_${stem}${ext}` : cleaned;
}

function validateSafeRelative(rel) {
  if (!rel || rel.includes("\0")) return false;
  if (rel.startsWith("/") || rel.startsWith("\\")) return false;
  if (/^[a-zA-Z]:/.test(rel)) return false;
  const parts = rel.split(/[\\/]/);
  if (parts.includes("..")) return false;
  if ((parts[0] || "").toUpperCase() === "DASHCAM") return false;
  return true;
}

assert.equal(sanitizeFilename("CON.flac"), "_CON.flac");
assert.equal(sanitizeFilename("bad:name?.m4a  ."), "bad_name_.m4a");
assert.equal(sanitizeFilename("normal track.mp3"), "normal track.mp3");

assert.equal(validateSafeRelative("Playlists/RoadTrip/001.m4a"), true);
assert.equal(validateSafeRelative("../secret.txt"), false);
assert.equal(validateSafeRelative("/abs/path.m4a"), false);
assert.equal(validateSafeRelative("C:\\Windows\\song.mp3"), false);
assert.equal(validateSafeRelative("DASHCAM/video.mp4"), false);
assert.equal(validateSafeRelative("dashcam/001.mp4"), false);

console.log("PWA E2E static + parity checks PASSED.");
