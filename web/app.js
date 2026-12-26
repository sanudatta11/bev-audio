// BE 6 USB Music — Guided PWA client (Update 0.1 + First-Run Onboarding)
(() => {
  const ONBOARDING_KEY = "be6_onboarding_seen_v1";

  const hasDirPicker = typeof window.showDirectoryPicker === "function";
  const capBadge = document.getElementById("cap-badge");
  if (hasDirPicker) {
    capBadge.textContent = "Direct folder sync available";
    capBadge.classList.add("ok");
  } else {
    capBadge.textContent = "Fallback mode: export be6-job.json";
    capBadge.classList.add("warn");
  }

  // Register service worker (app shell only)
  if ("serviceWorker" in navigator) {
    navigator.serviceWorker.register("./sw.js").catch(() => {});
  }

  // Install prompt handling
  let deferredPrompt = null;
  const installBtn = document.getElementById("install-btn");
  window.addEventListener("beforeinstallprompt", (e) => {
    e.preventDefault();
    deferredPrompt = e;
    installBtn.style.display = "inline-block";
  });
  installBtn.addEventListener("click", async () => {
    if (!deferredPrompt) return;
    deferredPrompt.prompt();
    await deferredPrompt.userChoice;
    deferredPrompt = null;
    installBtn.style.display = "none";
  });

  // Stepper & tab navigation
  const completedSteps = new Set();
  function activateTab(tabName) {
    document.querySelectorAll("nav.stepper button").forEach((b) => {
      b.classList.toggle("active", b.dataset.tab === tabName);
      b.classList.toggle("done", completedSteps.has(b.dataset.tab));
    });
    document.querySelectorAll(".panel").forEach((p) => {
      p.classList.toggle("active", p.id === `tab-${tabName}`);
    });
    if (tabName === "review") {
      renderReview();
    }
  }
  function markStepDone(tabName) {
    completedSteps.add(tabName);
    const btn = document.querySelector(`nav.stepper button[data-tab="${tabName}"]`);
    if (btn) btn.classList.add("done");
  }

  document.querySelectorAll("nav.stepper button").forEach((btn) => {
    btn.addEventListener("click", () => activateTab(btn.dataset.tab));
  });
  document.querySelectorAll("[data-next]").forEach((btn) => {
    btn.addEventListener("click", () => activateTab(btn.dataset.next));
  });

  // First-run guided tutorial
  const TOUR_STEPS = [
    {
      tab: "layout",
      title: "Welcome to BE 6 USB Music",
      body: "This quick walkthrough shows what each screen does. Your audio stays on your device, and nothing is ever formatted without preview and confirmation."
    },
    {
      tab: "layout",
      title: "1. Drive & Layout Preview",
      body: "Preview the recommended dual-partition setup: DASHCAM (1.5–2.0 GB, exFAT, 128 KiB clusters) and MUSIC (remaining space, FAT32, 32 KiB clusters). Formatting still requires the desktop app or CLI."
    },
    {
      tab: "pack",
      title: "2. 11-Part Archive Check",
      body: "Verify that BE6_Audio.7z.001 through .011 are present and sized properly without loading 109 GB into browser storage. Extract locally with 7-Zip or `be6 pack import`."
    },
    {
      tab: "playlist",
      title: "3. Playlist & Quality Policy",
      body: "Import an M3U8 or portable JSON playlist—or try 'Load Sample BE 6 Playlist'—then pick Atmos preferred, Atmos only (no downgrade), or Stereo."
    },
    {
      tab: "review",
      title: "4. Review Before Writing",
      body: "Double-check queued tracks, policy, conflict preservation, and blocked unsafe paths (DASHCAM destinations are always rejected) before copying or exporting."
    },
    {
      tab: "sync",
      title: "5. Sync, Handoff & BE 6 Tests",
      body: "On Chrome/Edge, copy directly to a dedicated MUSIC folder with SHA-256 readback. Otherwise export `be6-job.json` for `be6 job import`. Then log parked car results in BE 6 Tests."
    }
  ];

  const tourOverlay = document.getElementById("tour-overlay");
  const tourBadge = document.getElementById("tour-step-badge");
  const tourTitle = document.getElementById("tour-title");
  const tourBody = document.getElementById("tour-body");
  const tourDots = document.getElementById("tour-dots");
  const tourPrev = document.getElementById("tour-prev-btn");
  const tourNext = document.getElementById("tour-next-btn");
  let tourIndex = 0;

  function renderTourStep() {
    const step = TOUR_STEPS[tourIndex];
    tourBadge.textContent = `Step ${tourIndex + 1} of ${TOUR_STEPS.length}`;
    tourTitle.textContent = step.title;
    tourBody.textContent = step.body;
    tourPrev.disabled = tourIndex === 0;
    tourNext.textContent = tourIndex === TOUR_STEPS.length - 1 ? "Finish" : "Next";
    tourDots.innerHTML = TOUR_STEPS.map((_, i) =>
      `<span class="tour-dot${i === tourIndex ? " active" : ""}"></span>`
    ).join("");
    activateTab(step.tab);
  }

  function openTour(startAt = 0) {
    tourIndex = startAt;
    tourOverlay.hidden = false;
    renderTourStep();
  }

  function closeTour() {
    tourOverlay.hidden = true;
    localStorage.setItem(ONBOARDING_KEY, "1");
  }

  document.getElementById("tour-btn").addEventListener("click", () => openTour(0));
  document.getElementById("tour-skip-btn").addEventListener("click", closeTour);
  tourPrev.addEventListener("click", () => {
    if (tourIndex > 0) { tourIndex--; renderTourStep(); }
  });
  tourNext.addEventListener("click", () => {
    if (tourIndex < TOUR_STEPS.length - 1) { tourIndex++; renderTourStep(); }
    else { closeTour(); activateTab("layout"); }
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && !tourOverlay.hidden) closeTour();
  });

  // Portable filename sanitizer mirroring crates/be6-rules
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

  function downloadJson(filename, data) {
    const blob = new Blob([JSON.stringify(data, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = filename;
    a.click();
    URL.revokeObjectURL(url);
  }

  function log(msg) {
    const el = document.getElementById("sync-log");
    el.textContent += `\n${msg}`;
    el.scrollTop = el.scrollHeight;
  }

  // Playlist state
  let playlistItems = [];
  let blockedPathsCount = 0;

  function renderPlaylist() {
    const empty = document.getElementById("pl-empty");
    const tbody = document.querySelector("#pl-table tbody");
    tbody.innerHTML = "";
    empty.style.display = playlistItems.length === 0 ? "block" : "none";
    playlistItems.forEach((item) => {
      const tr = document.createElement("tr");
      tr.innerHTML = `<td>${item.position}</td><td>${item.artist}</td><td>${item.title}</td><td><code>${item.dest_relative_path}</code></td>`;
      tbody.appendChild(tr);
    });
    if (playlistItems.length > 0) markStepDone("playlist");
    renderReview();
  }

  function renderReview() {
    document.getElementById("rev-count").textContent = String(playlistItems.length);
    document.getElementById("rev-pref").textContent = document.getElementById("pl-pref").value;
    document.getElementById("rev-profile").textContent = document.getElementById("pl-profile").value;
    document.getElementById("rev-blocked").textContent = String(blockedPathsCount);
    if (playlistItems.length > 0) markStepDone("review");
  }

  document.getElementById("pl-pref").addEventListener("change", renderReview);
  document.getElementById("pl-profile").addEventListener("change", renderReview);

  // One-click sample playlist for first-time users
  document.getElementById("sample-pl-btn").addEventListener("click", () => {
    const plName = sanitizeFilename(document.getElementById("pl-name").value || "RoadTrip");
    playlistItems = [
      { position: 1, isrc: "USUG11600976", title: "Sample Atmos Track", artist: "Demo Artist", edition: null, duration_secs: 210, expected_sha256: null, dest_relative_path: `Playlists/${plName}/001 - Demo Artist - Sample Atmos Track.m4a` },
      { position: 2, isrc: null, title: "Sample Lossless FLAC", artist: "Demo Artist", edition: null, duration_secs: 245, expected_sha256: null, dest_relative_path: `Playlists/${plName}/002 - Demo Artist - Sample Lossless FLAC.flac` },
      { position: 3, isrc: null, title: "Sample Stereo MP3", artist: "Demo Artist", edition: null, duration_secs: 185, expected_sha256: null, dest_relative_path: `Playlists/${plName}/003 - Demo Artist - Sample Stereo MP3.mp3` }
    ];
    blockedPathsCount = 0;
    renderPlaylist();
    log("Loaded 3 sample placeholder tracks for walkthrough.");
  });

  document.getElementById("pl-file").addEventListener("change", async (e) => {
    const file = e.target.files[0];
    if (!file) return;
    const text = await file.text();
    const plName = sanitizeFilename(document.getElementById("pl-name").value || "RoadTrip");
    playlistItems = [];
    blockedPathsCount = 0;

    if (file.name.toLowerCase().endsWith(".json")) {
      const parsed = JSON.parse(text);
      const src = parsed.items || parsed.entries || [];
      src.forEach((it, idx) => {
        const artist = it.artist || "Unknown Artist";
        const title = it.title || `Track ${idx + 1}`;
        const dest = it.dest_relative_path || `Playlists/${plName}/${String(idx + 1).padStart(3, "0")} - ${sanitizeFilename(artist)} - ${sanitizeFilename(title)}.m4a`;
        if (!validateSafeRelative(dest)) {
          blockedPathsCount++;
          log(`Blocked unsafe path in playlist: ${dest}`);
          return;
        }
        playlistItems.push({
          position: it.position || idx + 1,
          isrc: it.isrc || null,
          title,
          artist,
          edition: it.edition || null,
          duration_secs: it.duration_secs ? Math.round(it.duration_secs) : null,
          expected_sha256: it.expected_sha256 || null,
          dest_relative_path: dest
        });
      });
    } else {
      let lastArtist = "", lastTitle = "", lastDur = null;
      text.split(/\r?\n/).forEach((raw) => {
        const line = raw.trim();
        if (!line) return;
        if (line.startsWith("#EXTINF:")) {
          const rest = line.slice(8);
          const comma = rest.indexOf(",");
          lastDur = comma > 0 ? Math.max(0, Math.round(parseFloat(rest.slice(0, comma)) || 0)) : null;
          const label = comma >= 0 ? rest.slice(comma + 1) : rest;
          const sep = label.indexOf(" - ");
          if (sep > 0) {
            lastArtist = label.slice(0, sep).trim();
            lastTitle = label.slice(sep + 3).trim();
          } else {
            lastArtist = "";
            lastTitle = label.trim();
          }
        } else if (!line.startsWith("#")) {
          const pos = playlistItems.length + 1;
          const artist = lastArtist || "Unknown Artist";
          const title = lastTitle || line.replace(/\.[^.]+$/, "");
          const ext = (line.split(".").pop() || "m4a").toLowerCase();
          const dest = `Playlists/${plName}/${String(pos).padStart(3, "0")} - ${sanitizeFilename(artist)} - ${sanitizeFilename(title)}.${sanitizeFilename(ext)}`;
          playlistItems.push({
            position: pos,
            isrc: null,
            title,
            artist,
            edition: null,
            duration_secs: lastDur,
            expected_sha256: null,
            dest_relative_path: dest
          });
          lastArtist = ""; lastTitle = ""; lastDur = null;
        }
      });
    }
    renderPlaylist();
    log(`Loaded ${playlistItems.length} track(s) from ${file.name}.`);
  });

  // Export portable be6-job.json (never includes credentials, absolute paths, or erase flags)
  function exportPortableJob() {
    const job = {
      schema_version: 1,
      job_id: `web-${Date.now()}`,
      playlist_name: document.getElementById("pl-name").value || "RoadTrip",
      requested_profile: document.getElementById("pl-profile").value,
      preference: document.getElementById("pl-pref").value,
      items: playlistItems
    };
    downloadJson("be6-job.json", job);
    markStepDone("sync");
    log("Exported portable be6-job.json. Run: be6 job import ./be6-job.json");
  }
  document.getElementById("export-job-btn").addEventListener("click", exportPortableJob);
  document.getElementById("rev-export-btn").addEventListener("click", exportPortableJob);

  // Direct folder sync (desktop Chrome/Edge)
  const audioInput = document.getElementById("audio-files");
  let chosenDir = null;

  document.getElementById("sync-folder-btn").addEventListener("click", async () => {
    if (!hasDirPicker) {
      log("This browser lacks File System Access directory writes. Use 'Export be6-job.json' instead.");
      return;
    }
    try {
      const dir = await window.showDirectoryPicker({ mode: "readwrite" });
      if (dir.name.toUpperCase() === "DASHCAM") {
        log("BLOCKED: Refusing to write music to a DASHCAM destination.");
        return;
      }
      chosenDir = dir;
      log(`Selected folder '${dir.name}'. Choose audio files to copy (existing files preserved).`);
      audioInput.click();
    } catch (err) {
      log(`Folder access cancelled or denied: ${err.message}`);
    }
  });

  audioInput.addEventListener("change", async (e) => {
    if (!chosenDir) return;
    const files = Array.from(e.target.files || []);
    for (const file of files) {
      const safeName = sanitizeFilename(file.name);
      try {
        try {
          await chosenDir.getFileHandle(safeName, { create: false });
          log(`SKIP (exists): ${safeName}`);
          continue;
        } catch {}

        const buf = await file.arrayBuffer();
        const srcHash = await sha256Hex(buf);
        const fh = await chosenDir.getFileHandle(safeName, { create: true });
        const writable = await fh.createWritable();
        await writable.write(buf);
        await writable.close();

        const readback = await (await fh.getFile()).arrayBuffer();
        const dstHash = await sha256Hex(readback);
        if (srcHash !== dstHash) {
          log(`FAIL checksum mismatch: ${safeName}`);
        } else {
          markStepDone("sync");
          log(`OK copied & verified: ${safeName} (${srcHash.slice(0, 12)}…)`);
        }
      } catch (err) {
        log(`ERROR copying ${safeName}: ${err.message}`);
      }
    }
    audioInput.value = "";
  });

  async function sha256Hex(buffer) {
    const digest = await crypto.subtle.digest("SHA-256", buffer);
    return Array.from(new Uint8Array(digest)).map((b) => b.toString(16).padStart(2, "0")).join("");
  }

  // Layout preview & proportional visual bar (mirrors crates/be6-rules::preview_dual_layout)
  function renderLayout() {
    const totalGb = parseFloat(document.getElementById("drv-cap").value) || 256;
    const camGb = Math.min(2.0, Math.max(1.5, parseFloat(document.getElementById("cam-gb").value) || 2.0));
    const sector = parseInt(document.getElementById("sector-size").value, 10) || 512;
    const totalBytes = Math.floor(totalGb * 1e9);
    const camBytes = Math.floor(camGb * 1e9);
    const overhead = 16 * 1024 * 1024;
    const musicBytes = Math.max(0, totalBytes - camBytes - overhead);

    // Keep DASHCAM segment visually readable (min 12%) while reflecting relative size.
    const camPct = Math.min(35, Math.max(22, Math.round((camBytes / Math.max(1, totalBytes)) * 100)));
    const camEl = document.getElementById("viz-cam");
    const musicEl = document.getElementById("viz-music");
    camEl.style.width = `${camPct}%`;
    camEl.textContent = `DASHCAM ${(camBytes / 1e9).toFixed(1)} GB exFAT`;
    musicEl.style.width = `${100 - camPct}%`;
    musicEl.textContent = `MUSIC ${(musicBytes / 1e9).toFixed(1)} GB FAT32`;
    const rulerEnd = document.getElementById("ruler-end");
    if (rulerEnd) rulerEnd.textContent = `${totalGb.toFixed(0)} GB`;

    const rows = [
      { order: 1, label: "DASHCAM", size: `${(camBytes / 1e9).toFixed(2)} GB`, fs: "exFAT", cluster: "128 KiB", spc: Math.floor((128 * 1024) / sector) },
      { order: 2, label: "MUSIC", size: `${(musicBytes / 1e9).toFixed(2)} GB`, fs: "FAT32", cluster: "32 KiB", spc: Math.floor((32 * 1024) / sector) }
    ];
    const tbody = document.querySelector("#layout-table tbody");
    tbody.innerHTML = rows
      .map((r) => `<tr><td>${r.order}</td><td><strong>${r.label}</strong></td><td>${r.size}</td><td>${r.fs}</td><td>${r.cluster}</td><td>${r.spc}</td></tr>`)
      .join("");
    markStepDone("layout");
  }
  document.getElementById("calc-layout-btn").addEventListener("click", renderLayout);
  renderLayout();

  // 11-part archive check
  document.getElementById("pack-files").addEventListener("change", (e) => {
    const selected = new Map();
    Array.from(e.target.files || []).forEach((f) => selected.set(f.name, f.size));
    document.getElementById("pack-empty").style.display = selected.size === 0 ? "block" : "none";
    const tbody = document.querySelector("#pack-table tbody");
    tbody.innerHTML = "";
    for (let i = 1; i <= 11; i++) {
      const name = `BE6_Audio.7z.${String(i).padStart(3, "0")}`;
      const expected = i === 11 ? 9.4e9 : 10e9;
      const actual = selected.get(name);
      const status = actual == null ? "missing" : (actual < expected * 0.75 || actual > expected * 1.25 ? "size warning" : "present");
      const tr = document.createElement("tr");
      tr.innerHTML = `<td>${i}</td><td><code>${name}</code></td><td>${(expected / 1e9).toFixed(1)} GB</td><td>${actual != null ? (actual / 1e9).toFixed(2) + " GB" : "—"}</td><td>${status}</td>`;
      tbody.appendChild(tr);
    }
    if (selected.size > 0) markStepDone("pack");
  });

  // BE 6 vehicle compatibility log (localStorage)
  const TST_KEY = "be6_vehicle_tests_v1";
  const loadTests = () => JSON.parse(localStorage.getItem(TST_KEY) || "[]");
  const saveTests = (arr) => localStorage.setItem(TST_KEY, JSON.stringify(arr));

  function renderTests() {
    const rows = loadTests();
    const tbody = document.querySelector("#tst-table tbody");
    tbody.innerHTML = rows
      .map((r) => `<tr><td>${r.firmware}</td><td>${r.code}</td><td>${r.status}</td><td>${r.recorded_at}</td></tr>`)
      .join("");
    if (rows.length > 0) markStepDone("tests");
  }
  document.getElementById("save-tst-btn").addEventListener("click", () => {
    const rows = loadTests();
    rows.unshift({
      vehicle: document.getElementById("tst-veh").value || "BE 6 Launch Edition",
      firmware: document.getElementById("tst-fw").value || "unspecified",
      code: document.getElementById("tst-code").value,
      status: document.getElementById("tst-status").value,
      recorded_at: new Date().toISOString()
    });
    saveTests(rows);
    renderTests();
  });
  document.getElementById("export-tst-btn").addEventListener("click", () => {
    downloadJson("be6-vehicle-tests.json", loadTests());
  });
  renderTests();
  renderPlaylist();

  // Auto-open tutorial on first run (supports ?tab=...&tour=0 deep links)
  const params = new URLSearchParams(window.location.search);
  const deepTab = params.get("tab");
  const deepSample = params.get("sample") === "1";
  const deepTour = params.get("tour");

  if (deepSample) {
    document.getElementById("sample-pl-btn").click();
  }
  if (deepTab && document.getElementById(`tab-${deepTab}`)) {
    activateTab(deepTab);
  }
  if (deepTour === "1") {
    openTour(0);
  } else if (deepTour !== "0" && localStorage.getItem(ONBOARDING_KEY) !== "1") {
    openTour(0);
  }
})();
