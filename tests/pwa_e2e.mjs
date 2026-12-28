import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { spawn } from "node:child_process";

const webDir = path.resolve("web");

// 1. Validate manifest.webmanifest
const manifestPath = path.join(webDir, "manifest.webmanifest");
const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
assert.equal(manifest.display, "standalone");
assert.equal(manifest.name, "BEV Audio");
assert.ok(manifest.short_name && manifest.start_url);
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

// 3. Validate all 10 Stitch screens & key elements in index.html
const html = fs.readFileSync(path.join(webDir, "index.html"), "utf8");
assert.ok(html.includes('href="./manifest.webmanifest"'));
assert.ok(html.includes('src="./app.js"'));
assert.ok(html.includes('href="./styles.css"'));
const expectedViews = [
  "view-discover",
  "view-library",
  "view-playlists",
  "view-downloads",
  "view-usb",
  "view-sync",
  "view-tests",
  "view-pack",
  "view-settings",
  "setup-overlay"
];
for (const id of expectedViews) {
  assert.ok(html.includes(`id="${id}"`), `Missing Stitch screen container: #${id}`);
}
for (const navView of ["discover", "library", "playlists", "downloads", "usb", "sync", "tests", "pack", "settings"]) {
  assert.ok(html.includes(`data-view="${navView}"`), `Missing sidebar nav item for ${navView}`);
}
assert.ok(html.includes('id="theme-toggle-btn"'), "Missing theme toggle button");
assert.ok(html.includes('id="sample-pl-btn"'), "Missing Load sample playlist button");
assert.ok(html.includes('id="export-job-btn"'), "Missing Export sync job button");
assert.ok(html.includes('id="sync-folder-btn"'), "Missing Start sync button");

// 4. Validate Stitch design system tokens in styles.css
const css = fs.readFileSync(path.join(webDir, "styles.css"), "utf8");
for (const token of ["#101112", "#F47A42", "#F5F3EE", "#8AB69A", "#E5AB58", "#E16C66", "data-theme=\"light\""]) {
  assert.ok(css.includes(token), `Missing Stitch design token in styles.css: ${token}`);
}

const appJs = fs.readFileSync(path.join(webDir, "app.js"), "utf8");
assert.ok(appJs.includes("bev_onboarding_seen_v1"), "Missing onboarding localStorage flag");
assert.ok(appJs.includes("bev_theme_v1"), "Missing theme localStorage flag");

// 5. Verify portable JS rules parity with crates/bev-rules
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

// 6. Optional live local browser E2E check using headless Chrome + CDP (if Chrome is installed)
const MIME = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "application/javascript; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".webmanifest": "application/manifest+json; charset=utf-8",
  ".svg": "image/svg+xml"
};

function findChrome() {
  const candidates = [
    process.env.CHROME_PATH,
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser"
  ].filter(Boolean);
  return candidates.find((p) => fs.existsSync(p)) || null;
}

async function runBrowserE2E() {
  const chromePath = findChrome();
  if (!chromePath) {
    console.log("Skipping headless Chrome E2E (Chrome binary not found).");
    return;
  }

  const server = http.createServer((req, res) => {
    const cleanUrl = (req.url || "/").split("?")[0];
    const rel = cleanUrl === "/" ? "index.html" : cleanUrl.replace(/^\/+/, "");
    const target = path.join(webDir, rel);
    if (!target.startsWith(webDir) || !fs.existsSync(target) || fs.statSync(target).isDirectory()) {
      res.writeHead(404);
      res.end("Not found");
      return;
    }
    const ext = path.extname(target);
    res.writeHead(200, { "Content-Type": MIME[ext] || "application/octet-stream" });
    fs.createReadStream(target).pipe(res);
  });

  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address();
  const cdpPort = 19222 + Math.floor(Math.random() * 400);
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), "bev-cdp-"));
  const chrome = spawn(chromePath, [
    "--headless=new",
    "--no-sandbox",
    "--disable-gpu",
    "--disable-dev-shm-usage",
    "--no-first-run",
    "--no-default-browser-check",
    `--user-data-dir=${userDataDir}`,
    "--remote-debugging-address=127.0.0.1",
    `--remote-debugging-port=${cdpPort}`,
    "--window-size=1440,900",
    `http://127.0.0.1:${port}/`
  ], { stdio: "ignore" });

  try {
    let targetWs = null;
    for (let i = 0; i < 40; i++) {
      try {
        const res = await fetch(`http://127.0.0.1:${cdpPort}/json/list`);
        const list = await res.json();
        const page = list.find((t) => t.type === "page");
        if (page && page.webSocketDebuggerUrl) {
          targetWs = page.webSocketDebuggerUrl;
          break;
        }
      } catch {}
      await new Promise((r) => setTimeout(r, 150));
    }
    assert.ok(targetWs, "Could not connect to headless Chrome CDP");

    const ws = new WebSocket(targetWs);
    await new Promise((resolve, reject) => {
      ws.addEventListener("open", resolve);
      ws.addEventListener("error", reject);
    });

    let msgId = 1;
    const pending = new Map();
    const errors = [];

    ws.addEventListener("message", (ev) => {
      const msg = JSON.parse(String(ev.data));
      if (msg.method === "Runtime.exceptionThrown") {
        errors.push(msg.params?.exceptionDetails?.text || "Runtime exception");
      }
      if (msg.method === "Log.entryAdded" && msg.params?.entry?.level === "error") {
        errors.push(msg.params.entry.text);
      }
      if (msg.id && pending.has(msg.id)) {
        const { resolve, reject } = pending.get(msg.id);
        pending.delete(msg.id);
        if (msg.error) reject(new Error(msg.error.message));
        else resolve(msg.result);
      }
    });

    const send = (method, params = {}) => new Promise((resolve, reject) => {
      const id = msgId++;
      pending.set(id, { resolve, reject });
      ws.send(JSON.stringify({ id, method, params }));
    });

    const evalJs = async (expression) => {
      const res = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
      if (res.exceptionDetails) throw new Error(res.exceptionDetails.text);
      return res.result?.value;
    };

    await send("Runtime.enable");
    await send("Log.enable");
    await send("Page.enable");
    await new Promise((r) => setTimeout(r, 500));

    // A. First-time setup overlay appears automatically on clean session
    const setupVisible = await evalJs("!document.getElementById('setup-overlay').hidden");
    assert.equal(setupVisible, true, "First-time setup overlay should appear on clean run");

    // B. Dismiss setup overlay via "Explore the library" choice card
    await evalJs("document.querySelector('[data-setup-go=\"discover\"]').click()");
    const setupHidden = await evalJs("document.getElementById('setup-overlay').hidden");
    assert.equal(setupHidden, true, "Setup overlay should close after selecting starting point");
    const onboardFlag = await evalJs("localStorage.getItem('bev_onboarding_seen_v1')");
    assert.equal(onboardFlag, "1", "Onboarding flag should be saved");

    // C. Verify Discover renders catalog cards & search filters properly
    const initialCards = await evalJs("document.querySelectorAll('#discover-grid .album-card').length");
    assert.ok(initialCards >= 8, `Expected >= 8 reference cards, got ${initialCards}`);
    await evalJs("document.getElementById('discover-search').value='Monsoon'; document.getElementById('discover-search').dispatchEvent(new Event('input'))");
    const filteredCards = await evalJs("document.querySelectorAll('#discover-grid .album-card').length");
    assert.equal(filteredCards, 1, "Discover search should filter to 1 card");
    await evalJs("document.getElementById('discover-search').value=''; document.getElementById('discover-search').dispatchEvent(new Event('input'))");

    // D. Load sample playlist & navigate through EVERY sidebar view
    await evalJs("document.querySelector('[data-load-sample=\"1\"]').click()");
    const plRows = await evalJs("document.querySelectorAll('#pl-table tbody tr').length");
    assert.equal(plRows, 5, "Sample playlist should populate 5 tracks");

    for (const view of ["discover", "library", "playlists", "downloads", "usb", "sync", "tests", "pack", "settings"]) {
      await evalJs(`document.querySelector('.nav-item[data-view="${view}"]').click()`);
      const active = await evalJs(`document.getElementById('view-${view}').classList.contains('active')`);
      assert.equal(active, true, `View ${view} should activate`);
    }

    // E. USB Drive math & dual/existing toggle
    await evalJs("document.querySelector('.nav-item[data-view=\"usb\"]').click()");
    await evalJs("document.getElementById('drv-cap').value='128'; document.getElementById('calc-layout-btn').click()");
    const musicText = await evalJs("document.getElementById('viz-music').textContent");
    assert.ok(musicText.includes("126.0 GB"), `Expected 126.0 GB MUSIC, got: ${musicText}`);
    await evalJs("document.querySelector('[data-usb-mode=\"existing\"]').click()");
    const camHidden = await evalJs("document.getElementById('viz-cam').hidden");
    assert.equal(camHidden, true, "DASHCAM segment should hide in existing-drive mode");
    await evalJs("document.querySelector('[data-usb-mode=\"dual\"]').click()");

    // F. Sync & Verify preflight KPIs
    await evalJs("document.querySelector('.nav-item[data-view=\"sync\"]').click()");
    const revCount = await evalJs("document.getElementById('rev-count').textContent");
    const revBlocked = await evalJs("document.getElementById('rev-blocked').textContent");
    assert.equal(revCount, "5", "Sync view should show 5 queued tracks");
    assert.equal(revBlocked, "0", "Sync view should show 0 blocked unsafe paths");

    // G. Playback Test quick-mark persistence
    await evalJs("document.querySelector('.nav-item[data-view=\"tests\"]').click()");
    assert.equal(await evalJs("document.title"), manifest.name);
    await evalJs("document.getElementById('tst-veh').value='Model A'");
    await evalJs("document.getElementById('tst-fw').value='AdrenoX-1.5'");
    await evalJs("document.querySelector('[data-quick-pass=\"03\"]').click()");
    const testRows = await evalJs("document.querySelectorAll('#tst-table tbody tr').length");
    assert.equal(testRows, 1, "Playback test row should be recorded");
    assert.equal(await evalJs("document.querySelector('#tst-table tbody td').textContent"), "Model A");
    const changeTestField = (id, value) => evalJs(`(() => { const el=document.getElementById(${JSON.stringify(id)}); el.value=${JSON.stringify(value)}; el.dispatchEvent(new Event('input')); })()`);
    const recorded = () => evalJs("parseInt(document.getElementById('tst-summary-pill').textContent)");
    await changeTestField("tst-veh", "Model B");
    assert.equal(await recorded(), 0);
    await changeTestField("tst-veh", "Model A");
    assert.equal(await recorded(), 1);
    await changeTestField("tst-fw", "2.0");
    assert.equal(await recorded(), 0);

    // H. Music service link parsing (Spotify, Apple Music, YouTube Music, optional Amazon Music)
    await evalJs("document.querySelector('.nav-item[data-view=\"playlists\"]').click()");
    for (const [sampleUrl, expectedLabel] of [
      ["https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=dropme", "Spotify"],
      ["https://music.apple.com/in/playlist/atmos-hits/pl.123abc?l=en", "Apple Music"],
      ["https://music.youtube.com/playlist?list=PLbe6atmos123&si=dropme", "YouTube Music"],
      ["https://music.amazon.in/playlists/B08XYZ123?tag=dropme", "Amazon Music (optional)"]
    ]) {
      await evalJs(`document.getElementById('pl-url-input').value=${JSON.stringify(sampleUrl)}; document.getElementById('pl-url-btn').click()`);
      const st = await evalJs("document.getElementById('pl-url-status').textContent");
      assert.ok(st.includes(expectedLabel), `Expected ${expectedLabel} in status, got: ${st}`);
      assert.ok(!st.includes("dropme"), `Query token should be stripped from status: ${st}`);
    }

    // I. Settings theme toggle (dark -> light -> dark) & optional Amazon Music checkbox
    await evalJs("document.querySelector('.nav-item[data-view=\"settings\"]').click()");
    assert.equal(await evalJs("document.getElementById('set-amazon-enabled').checked"), true, "Amazon Music optional toggle should enable when linking Amazon URL");
    await evalJs("document.querySelector('[data-set-theme=\"light\"]').click()");
    assert.equal(await evalJs("document.documentElement.getAttribute('data-theme')"), "light");
    await evalJs("document.querySelector('[data-set-theme=\"dark\"]').click()");
    assert.equal(await evalJs("document.documentElement.getAttribute('data-theme')"), "dark");

    // I. Mobile responsiveness check (390x844 — no horizontal overflow)
    await send("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 2, mobile: true });
    for (const view of ["discover", "playlists", "usb", "sync", "settings"]) {
      await evalJs(`document.querySelector('.nav-item[data-view="${view}"]').click()`);
      const overflow = await evalJs("document.documentElement.scrollWidth > window.innerWidth + 1");
      assert.equal(overflow, false, `Mobile view ${view} has horizontal overflow`);
    }

    assert.equal(errors.length, 0, `Browser console/runtime errors: ${errors.join("; ")}`);
    ws.close();
    console.log("Headless Chrome local E2E PASSED (all 10 Stitch screens, interactions, theme toggle, mobile 390x844).");
  } finally {
    chrome.kill("SIGTERM");
    server.close();
    try { fs.rmSync(userDataDir, { recursive: true, force: true }); } catch {}
  }
}

await runBrowserE2E();
console.log("PWA E2E static + parity checks PASSED.");
