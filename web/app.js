// BE 6 USB Music — Update 0.1 PWA client
(() => {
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

  // Tabs
  document.querySelectorAll("nav.tabs button").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll("nav.tabs button").forEach((b) => b.classList.remove("active"));
      document.querySelectorAll(".panel").forEach((p) => p.classList.remove("active"));
      btn.classList.add("active");
      document.getElementById(`tab-${btn.dataset.tab}`).classList.add("active");
    });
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

  function renderPlaylist() {
    const tbody = document.querySelector("#pl-table tbody");
    tbody.innerHTML = "";
    playlistItems.forEach((item) => {
      const tr = document.createElement("tr");
      tr.innerHTML = `<td>${item.position}</td><td>${item.artist}</td><td>${item.title}</td><td><code>${item.dest_relative_path}</code></td>`;
      tbody.appendChild(tr);
    });
  }

  document.getElementById("pl-file").addEventListener("change", async (e) => {
    const file = e.target.files[0];
    if (!file) return;
    const text = await file.text();
    const plName = sanitizeFilename(document.getElementById("pl-name").value || "RoadTrip");
    playlistItems = [];

    if (file.name.toLowerCase().endsWith(".json")) {
      const parsed = JSON.parse(text);
      const src = parsed.items || parsed.entries || [];
      src.forEach((it, idx) => {
        const artist = it.artist || "Unknown Artist";
        const title = it.title || `Track ${idx + 1}`;
        const dest = it.dest_relative_path || `Playlists/${plName}/${String(idx + 1).padStart(3, "0")} - ${sanitizeFilename(artist)} - ${sanitizeFilename(title)}.m4a`;
        if (!validateSafeRelative(dest)) {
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
  document.getElementById("export-job-btn").addEventListener("click", () => {
    const job = {
      schema_version: 1,
      job_id: `web-${Date.now()}`,
      playlist_name: document.getElementById("pl-name").value || "RoadTrip",
      requested_profile: document.getElementById("pl-profile").value,
      preference: document.getElementById("pl-pref").value,
      items: playlistItems
    };
    downloadJson("be6-job.json", job);
    log("Exported portable be6-job.json. Run: be6 job import ./be6-job.json");
  });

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
        // Leave existing files untouched on conflict.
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

        // Readback verify
        const readback = await (await fh.getFile()).arrayBuffer();
        const dstHash = await sha256Hex(readback);
        if (srcHash !== dstHash) {
          log(`FAIL checksum mismatch: ${safeName}`);
        } else {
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

  // Layout preview (mirrors crates/be6-rules::preview_dual_layout)
  function renderLayout() {
    const totalGb = parseFloat(document.getElementById("drv-cap").value) || 256;
    const camGb = Math.min(2.0, Math.max(1.5, parseFloat(document.getElementById("cam-gb").value) || 2.0));
    const sector = parseInt(document.getElementById("sector-size").value, 10) || 512;
    const totalBytes = Math.floor(totalGb * 1e9);
    const camBytes = Math.floor(camGb * 1e9);
    const overhead = 16 * 1024 * 1024;
    const musicBytes = Math.max(0, totalBytes - camBytes - overhead);

    const rows = [
      { order: 1, label: "DASHCAM", size: `${(camBytes / 1e9).toFixed(2)} GB`, fs: "exFAT", cluster: "128 KiB", spc: Math.floor((128 * 1024) / sector) },
      { order: 2, label: "MUSIC", size: `${(musicBytes / 1e9).toFixed(2)} GB`, fs: "FAT32", cluster: "32 KiB", spc: Math.floor((32 * 1024) / sector) }
    ];
    const tbody = document.querySelector("#layout-table tbody");
    tbody.innerHTML = rows
      .map((r) => `<tr><td>${r.order}</td><td><strong>${r.label}</strong></td><td>${r.size}</td><td>${r.fs}</td><td>${r.cluster}</td><td>${r.spc}</td></tr>`)
      .join("");
  }
  document.getElementById("calc-layout-btn").addEventListener("click", renderLayout);
  renderLayout();

  // 11-part archive check
  document.getElementById("pack-files").addEventListener("change", (e) => {
    const selected = new Map();
    Array.from(e.target.files || []).forEach((f) => selected.set(f.name, f.size));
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
})();
