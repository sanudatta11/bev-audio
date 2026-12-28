// BEV Audio — Zero-build offline PWA (mirrors crates/bev-rules safety rules)
// Never uploads audio, never stores secrets, never formats drives from the browser.

const STORAGE_KEYS = {
  onboarding: "bev_onboarding_seen_v1",
  theme: "bev_theme_v1",
  tests: "bev_vehicle_tests_v1",
  playlists: "bev_playlists_v1",
  settings: "bev_settings_v1"
};

const VALID_VIEWS = new Set([
  "discover",
  "library",
  "playlists",
  "downloads",
  "usb",
  "sync",
  "tests",
  "pack",
  "settings"
]);

const EXPECTED_PACK_SIZES = [
  1048576000, 1048576000, 1048576000, 1048576000, 1048576000, 1048576000,
  1048576000, 1048576000, 1048576000, 1048576000, 524288000
];

const TEST_SCENARIOS = [
  { code: "01", label: "Stereo MP3 baseline" },
  { code: "02", label: "Stereo AAC in MP4" },
  { code: "03", label: "E-AC-3 JOC Atmos (768 kbps)" },
  { code: "03b", label: "FLAC 16/44.1 & 24/96" },
  { code: "04", label: "Non-Atmos surround control" },
  { code: "05", label: "Numbered folder & M3U8" }
];

const REFERENCE_CATALOG = [
  {
    id: "ref-01",
    index: "01",
    title: "Spatial Horizon (7.1.4)",
    artist: "BEV Audio Reference Suite",
    format: "E-AC-3 JOC",
    kind: "atmos",
    ext: "m4a",
    sizeBytes: 34200000,
    tone: "linear-gradient(135deg, #271a14 0%, #3d2417 55%, #17191A 100%)"
  },
  {
    id: "ref-02",
    index: "02",
    title: "Midnight Expressway",
    artist: "Harman Acoustic Lab",
    format: "E-AC-3 JOC",
    kind: "atmos",
    ext: "m4a",
    sizeBytes: 28900000,
    tone: "linear-gradient(135deg, #1b2229 0%, #2a343d 55%, #14171a 100%)"
  },
  {
    id: "ref-03",
    index: "03",
    title: "Monsoon Glass (24/96)",
    artist: "Kochi Sessions",
    format: "FLAC 24/96",
    kind: "lossless",
    ext: "flac",
    sizeBytes: 49800000,
    tone: "linear-gradient(135deg, #172420 0%, #22382f 55%, #141716 100%)"
  },
  {
    id: "ref-04",
    index: "04",
    title: "Deccan Dusk",
    artist: "Aarav Menon",
    format: "FLAC 16/44.1",
    kind: "lossless",
    ext: "flac",
    sizeBytes: 26400000,
    tone: "linear-gradient(135deg, #262119 0%, #3a3022 55%, #171614 100%)"
  },
  {
    id: "ref-05",
    index: "05",
    title: "5.1 Non-Atmos Control",
    artist: "Channel Verify Lab",
    format: "E-AC-3 5.1",
    kind: "stereo",
    ext: "mp4",
    sizeBytes: 18500000,
    tone: "linear-gradient(135deg, #1f1f24 0%, #2f3038 55%, #151618 100%)"
  },
  {
    id: "ref-06",
    index: "06",
    title: "Coastal Highway Stereo",
    artist: "Sana Kulkarni",
    format: "MP3 320",
    kind: "stereo",
    ext: "mp3",
    sizeBytes: 9400000,
    tone: "linear-gradient(135deg, #1c2224 0%, #273236 55%, #141718 100%)"
  },
  {
    id: "ref-07",
    index: "07",
    title: "Cabin Check — L/C/R",
    artist: "Harman Acoustic Lab",
    format: "E-AC-3 JOC",
    kind: "atmos",
    ext: "m4a",
    sizeBytes: 21300000,
    tone: "linear-gradient(135deg, #2b1d17 0%, #44291c 55%, #191514 100%)"
  },
  {
    id: "ref-08",
    index: "08",
    title: "Quiet Voltage",
    artist: "Nila & The Drift",
    format: "FLAC 24/48",
    kind: "lossless",
    ext: "flac",
    sizeBytes: 38100000,
    tone: "linear-gradient(135deg, #182120 0%, #263331 55%, #141818 100%)"
  }
];

const SAMPLE_PLAYLIST_TRACKS = [
  { artist: "BEV Audio Reference Suite", title: "Spatial Horizon (7.1.4)", ext: "m4a", format: "E-AC-3 JOC", kind: "atmos", ready: false },
  { artist: "Kochi Sessions", title: "Monsoon Glass (24/96)", ext: "flac", format: "FLAC 24/96", kind: "lossless", ready: false },
  { artist: "Harman Acoustic Lab", title: "Midnight Expressway", ext: "m4a", format: "E-AC-3 JOC", kind: "atmos", ready: false },
  { artist: "Channel Verify Lab", title: "5.1 Non-Atmos Control", ext: "mp4", format: "E-AC-3 5.1", kind: "stereo", ready: false },
  { artist: "Sana Kulkarni", title: "Coastal Highway Stereo", ext: "mp3", format: "MP3 320", kind: "stereo", ready: false }
];

// --- Portable rules mirroring crates/bev-rules & catalog URL parser ---
function stripQuery(raw) {
  return String(raw || "").split(/[?#]/)[0];
}

function parseMusicServiceUrl(input) {
  const trimmed = String(input || "").trim();
  if (!trimmed) throw new Error("Paste a Spotify, Apple Music, or Amazon Music playlist link.");

  if (trimmed.startsWith("spotify:playlist:")) {
    const id = stripQuery(trimmed.slice("spotify:playlist:".length)).trim();
    if (!/^[a-zA-Z0-9]+$/.test(id)) throw new Error("Invalid Spotify playlist URI.");
    return {
      provider: "spotify",
      label: "Spotify",
      optional: false,
      playlistId: id,
      canonicalUrl: `https://open.spotify.com/playlist/${id}`
    };
  }

  const clean = stripQuery(trimmed);
  if (!clean.startsWith("https://")) {
    throw new Error("Playlist link must start with https:// (or spotify:playlist:).");
  }
  let url;
  try { url = new URL(clean); } catch { throw new Error("Invalid playlist URL."); }
  const host = url.hostname.toLowerCase();
  const segs = url.pathname.split("/").filter(Boolean);

  if (host === "open.spotify.com") {
    const idx = segs.indexOf("playlist");
    if (idx !== -1 && segs[idx + 1]) {
      return {
        provider: "spotify",
        label: "Spotify",
        optional: false,
        playlistId: segs[idx + 1],
        canonicalUrl: `https://open.spotify.com/playlist/${segs[idx + 1]}`
      };
    }
    throw new Error("Not a valid Spotify playlist URL.");
  }

  if (host === "music.apple.com") {
    const idx = segs.indexOf("playlist");
    if (idx !== -1 && (segs[idx + 2] || segs[idx + 1])) {
      return {
        provider: "apple-music",
        label: "Apple Music",
        optional: false,
        playlistId: segs[idx + 2] || segs[idx + 1],
        canonicalUrl: `https://${host}${url.pathname}`
      };
    }
    throw new Error("Not a valid Apple Music playlist URL.");
  }

  if (host === "music.youtube.com") {
    const rawUrl = new URL(trimmed.split("#")[0]);
    const listId = rawUrl.searchParams.get("list");
    if (rawUrl.pathname === "/playlist" && listId) {
      return {
        provider: "youtube-music",
        label: "YouTube Music",
        optional: false,
        playlistId: listId,
        canonicalUrl: `https://music.youtube.com/playlist?list=${listId}`
      };
    }
    throw new Error("Not a valid YouTube Music playlist URL (expected /playlist?list=...).");
  }

  if (host.startsWith("music.amazon.")) {
    const idx = segs.findIndex((s) => s === "playlists" || s === "user-playlists");
    if (idx !== -1 && segs[idx + 1]) {
      return {
        provider: "amazon-music",
        label: "Amazon Music",
        optional: true,
        playlistId: segs[idx + 1],
        canonicalUrl: `https://${host}${url.pathname}`
      };
    }
    throw new Error("Not a valid Amazon Music playlist URL.");
  }

  throw new Error("Unsupported link. Use Spotify, Apple Music, YouTube Music, or Amazon Music (optional).");
}

function parseCatalogJsonTracks(parsed) {
  // Apple Music API JSON
  const appleTracks = parsed?.data?.[0]?.relationships?.tracks?.data;
  if (Array.isArray(appleTracks)) {
    return {
      source: "apple-music",
      tracks: appleTracks.map((item) => {
        const a = item.attributes || {};
        const av = (a.audioVariants || []).map((x) => String(x).toLowerCase());
        const hasAtmos = av.includes("dolby-atmos") || av.includes("atmos");
        const hasLossless = av.includes("hi-res-lossless") || av.includes("lossless");
        return {
          artist: a.artistName || "Unknown Artist",
          title: a.name || "Untitled",
          ext: hasAtmos ? "m4a" : hasLossless ? "flac" : "m4a",
          format: hasAtmos ? "Atmos" : hasLossless ? "Lossless" : "Stereo",
          kind: hasAtmos ? "atmos" : hasLossless ? "lossless" : "stereo",
          ready: false
        };
      })
    };
  }
  // Spotify Web API JSON
  const spotifyItems = parsed?.tracks?.items || (parsed?.items?.[0]?.track ? parsed.items : null);
  if (Array.isArray(spotifyItems)) {
    return {
      source: "spotify",
      tracks: spotifyItems.map((item) => {
        const t = item.track || item;
        const artist = (t.artists || []).map((a) => a.name).filter(Boolean).join(", ") || "Unknown Artist";
        return {
          artist,
          title: t.name || "Untitled",
          ext: "mp3",
          format: "Spotify",
          kind: "stereo",
          ready: false
        };
      })
    };
  }
  // YouTube Music JSON
  if (parsed?.items?.[0]?.snippet?.title || parsed?.provider === "youtube-music") {
    const items = parsed.items || parsed.tracks || [];
    return {
      source: "youtube-music",
      tracks: items.map((item) => {
        const s = item.snippet || item;
        const rawArtist = s.videoOwnerChannelTitle || s.channelTitle || s.artist || "Unknown Artist";
        return {
          artist: String(rawArtist).replace(/\s*-\s*Topic$/i, ""),
          title: s.title || s.name || "Untitled",
          ext: "m4a",
          format: "YT Music",
          kind: "stereo",
          ready: false
        };
      })
    };
  }
  // Optional Amazon Music JSON
  if (parsed?.provider === "amazon-music" || parsed?.amazon_music) {
    const items = parsed.tracks || parsed.items || [];
    return {
      source: "amazon-music",
      tracks: items.map((t) => {
        const fmt = String(t.audioFormat || t.format || "").toLowerCase();
        const hasAtmos = fmt.includes("atmos") || fmt.includes("360");
        const hasLossless = fmt.includes("ultra") || fmt.includes("hd") || fmt.includes("flac");
        return {
          artist: t.artist || t.artistName || "Unknown Artist",
          title: t.title || t.name || "Untitled",
          ext: hasAtmos ? "m4a" : hasLossless ? "flac" : "mp3",
          format: hasAtmos ? "Atmos" : hasLossless ? "HD/FLAC" : "Amazon",
          kind: hasAtmos ? "atmos" : hasLossless ? "lossless" : "stereo",
          ready: false
        };
      })
    };
  }
  return null;
}

function sanitizeFilename(name) {
  const cleaned = String(name || "")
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

function formatBytes(n) {
  if (n >= 1e9) return `${(n / 1e9).toFixed(2)} GB`;
  if (n >= 1e6) return `${(n / 1e6).toFixed(1)} MB`;
  if (n >= 1e3) return `${(n / 1e3).toFixed(0)} KB`;
  return `${n} B`;
}

function loadJson(key, fallback) {
  try {
    const raw = localStorage.getItem(key);
    return raw ? JSON.parse(raw) : fallback;
  } catch {
    return fallback;
  }
}

function saveJson(key, value) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // ignore storage quota errors
  }
}

function esc(s) {
  return String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

// --- Application State ---
const savedSettings = loadJson(STORAGE_KEYS.settings, {
  preference: "atmos-preferred",
  profile: "be6-dual",
  amazonMusicEnabled: false
});

const savedPlaylists = loadJson(STORAGE_KEYS.playlists, [
  {
    id: "pl-roadtrip",
    name: "RoadTrip",
    preference: savedSettings.preference || "atmos-preferred",
    profile: savedSettings.profile || "be6-dual",
    tracks: []
  }
]);

const state = {
  view: "discover",
  discoverQuery: "",
  discoverScope: "all",
  libraryFilter: "all",
  libraryQuery: "",
  library: [],
  playlists: Array.isArray(savedPlaylists) && savedPlaylists.length
    ? savedPlaylists
    : [{ id: "pl-roadtrip", name: "RoadTrip", preference: "atmos-preferred", profile: "be6-dual", tracks: [] }],
  activePlaylistId: (savedPlaylists && savedPlaylists[0] && savedPlaylists[0].id) || "pl-roadtrip",
  downloads: [],
  downloadsPaused: false,
  usbMode: "dual",
  settings: {
    preference: savedSettings.preference || "atmos-preferred",
    profile: savedSettings.profile || "be6-dual",
    amazonMusicEnabled: Boolean(savedSettings.amazonMusicEnabled)
  },
  vehicleTests: loadJson(STORAGE_KEYS.tests, [])
};

function activePlaylist() {
  let pl = state.playlists.find((p) => p.id === state.activePlaylistId);
  if (!pl) {
    pl = state.playlists[0];
    state.activePlaylistId = pl.id;
  }
  return pl;
}

function persistPlaylists() {
  saveJson(STORAGE_KEYS.playlists, state.playlists);
}

function persistSettings() {
  saveJson(STORAGE_KEYS.settings, state.settings);
}

let toastTimer = null;
function showToast(msg) {
  const el = document.getElementById("toast");
  if (!el) return;
  el.textContent = msg;
  el.hidden = false;
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { el.hidden = true; }, 2600);
}

function logLine(msg) {
  const el = document.getElementById("sync-log");
  if (!el) return;
  el.textContent += `\n${msg}`;
  el.scrollTop = el.scrollHeight;
}

// --- Theme (Dark default + Light toggle) ---
function applyTheme(theme) {
  const next = theme === "light" ? "light" : "dark";
  document.documentElement.setAttribute("data-theme", next);
  try { localStorage.setItem(STORAGE_KEYS.theme, next); } catch {}
  const meta = document.querySelector('meta[name="theme-color"]');
  if (meta) meta.setAttribute("content", next === "light" ? "#F5F3EE" : "#101112");
  document.querySelectorAll("[data-set-theme]").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.setTheme === next);
  });
}

function toggleTheme() {
  const current = document.documentElement.getAttribute("data-theme") || "dark";
  applyTheme(current === "dark" ? "light" : "dark");
}

// --- Navigation ---
function switchView(viewName) {
  const next = VALID_VIEWS.has(viewName) ? viewName : "discover";
  state.view = next;
  document.querySelectorAll(".nav-item[data-view]").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.view === next);
  });
  document.querySelectorAll(".view").forEach((v) => {
    v.classList.toggle("active", v.id === `view-${next}`);
  });
  if (next === "sync") renderSyncSummary();
  if (next === "usb") renderLayout();
  if (next === "tests") renderVehicleTests();
  if (next === "downloads") renderDownloads();
  if (next === "playlists") renderPlaylists();
  if (next === "library") renderLibrary();
  if (next === "discover") renderDiscover();
}

function updateBadges() {
  const libBadge = document.getElementById("badge-library");
  const plBadge = document.getElementById("badge-playlists");
  const dlBadge = document.getElementById("badge-downloads");
  const totalPlTracks = state.playlists.reduce((acc, p) => acc + p.tracks.length, 0);
  if (libBadge) libBadge.textContent = String(state.library.length);
  if (plBadge) plBadge.textContent = String(totalPlTracks);
  if (dlBadge) dlBadge.textContent = String(state.downloads.length);
}

// --- Capability badge & PWA install ---
function detectCapabilities() {
  const badge = document.getElementById("cap-badge");
  const hasDirPicker = "showDirectoryPicker" in window;
  if (badge) {
    if (hasDirPicker) {
      badge.textContent = "Direct folder copy ready";
      badge.className = "pill ok";
    } else {
      badge.textContent = "Job export mode (CLI)";
      badge.className = "pill warn";
    }
  }
}

let deferredInstallPrompt = null;
window.addEventListener("beforeinstallprompt", (e) => {
  e.preventDefault();
  deferredInstallPrompt = e;
  const btn = document.getElementById("install-btn");
  if (btn) btn.hidden = false;
});
document.getElementById("install-btn").addEventListener("click", async () => {
  if (!deferredInstallPrompt) return;
  deferredInstallPrompt.prompt();
  await deferredInstallPrompt.userChoice;
  deferredInstallPrompt = null;
  document.getElementById("install-btn").hidden = true;
});

// --- 01: Discover ---
function formatPillClass(kind) {
  if (kind === "atmos") return "pill atmos";
  if (kind === "lossless") return "pill ok";
  return "pill";
}

function renderDiscover() {
  const grid = document.getElementById("discover-grid");
  const countEl = document.getElementById("discover-count");
  const q = state.discoverQuery.trim().toLowerCase();
  const filtered = REFERENCE_CATALOG.filter((item) => {
    if (state.discoverScope !== "all" && item.kind !== state.discoverScope) return false;
    if (!q) return true;
    return `${item.title} ${item.artist} ${item.format}`.toLowerCase().includes(q);
  });

  if (countEl) countEl.textContent = `${filtered.length} item${filtered.length === 1 ? "" : "s"}`;
  grid.innerHTML = filtered.map((item) => `
    <article class="album-card">
      <div class="sleeve" style="background:${item.tone}; color:#F2F0EB;">
        <div class="album-meta">
          <span class="sleeve-index">${esc(item.index)}</span>
          <span class="${formatPillClass(item.kind)}">${esc(item.format)}</span>
        </div>
        <div class="sleeve-title">${esc(item.title)}</div>
      </div>
      <div class="album-body">
        <div class="album-meta">
          <span class="album-artist">${esc(item.artist)}</span>
          <span class="mono" style="font-size:11px; color:var(--text-muted);">${formatBytes(item.sizeBytes)}</span>
        </div>
        <div class="album-actions">
          <button class="btn primary sm" type="button" data-add-ref="${esc(item.id)}" style="flex:1;">+ Playlist</button>
          <button class="btn sm" type="button" data-queue-ref="${esc(item.id)}">Queue</button>
        </div>
      </div>
    </article>
  `).join("");

  grid.querySelectorAll("[data-add-ref]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const ref = REFERENCE_CATALOG.find((x) => x.id === btn.dataset.addRef);
      if (!ref) return;
      addTrackToPlaylist({
        artist: ref.artist,
        title: ref.title,
        ext: ref.ext,
        format: ref.format,
        kind: ref.kind,
        ready: false
      });
      showToast(`Added "${ref.title}" to ${activePlaylist().name}`);
    });
  });

  grid.querySelectorAll("[data-queue-ref]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const ref = REFERENCE_CATALOG.find((x) => x.id === btn.dataset.queueRef);
      if (!ref) return;
      addToDownloads({
        title: ref.title,
        artist: ref.artist,
        format: ref.format,
        kind: ref.kind,
        status: "Needs local file",
        progress: 0
      });
      showToast(`Queued "${ref.title}" in Downloads`);
    });
  });
}

// --- 02: Library ---
function inferFormatFromExt(ext) {
  const e = ext.toLowerCase();
  if (e === "flac") return { format: "FLAC", kind: "lossless" };
  if (e === "m4a" || e === "mp4") return { format: "M4A / MP4", kind: "atmos" };
  if (e === "mp3") return { format: "MP3", kind: "stereo" };
  if (e === "aac") return { format: "AAC", kind: "stereo" };
  if (e === "wav") return { format: "WAV", kind: "lossless" };
  return { format: e.toUpperCase() || "AUDIO", kind: "stereo" };
}

function renderLibrary() {
  const empty = document.getElementById("lib-empty");
  const wrap = document.getElementById("lib-table-wrap");
  const tbody = document.querySelector("#lib-table tbody");
  const q = state.libraryQuery.trim().toLowerCase();
  const rows = state.library.filter((t) => {
    if (state.libraryFilter !== "all" && t.kind !== state.libraryFilter) return false;
    if (!q) return true;
    return `${t.title} ${t.artist} ${t.format}`.toLowerCase().includes(q);
  });

  empty.hidden = state.library.length > 0;
  wrap.hidden = state.library.length === 0;
  tbody.innerHTML = rows.map((t, idx) => `
    <tr>
      <td>${esc(t.title)}</td>
      <td style="color:var(--text-muted);">${esc(t.artist)}</td>
      <td><span class="${formatPillClass(t.kind)}">${esc(t.format)}</span></td>
      <td class="mono">${t.sizeBytes ? formatBytes(t.sizeBytes) : "—"}</td>
      <td class="mono" style="color:var(--text-muted);">${esc(t.source)}</td>
      <td><button class="btn sm" type="button" data-lib-add="${idx}">+ Playlist</button></td>
    </tr>
  `).join("");

  tbody.querySelectorAll("[data-lib-add]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const t = rows[Number(btn.dataset.libAdd)];
      if (!t) return;
      addTrackToPlaylist({
        artist: t.artist,
        title: t.title,
        ext: t.ext,
        format: t.format,
        kind: t.kind,
        ready: t.source === "Local file"
      });
      showToast(`Added "${t.title}" to ${activePlaylist().name}`);
    });
  });
}

document.getElementById("lib-file-input").addEventListener("change", (ev) => {
  const files = [...ev.target.files];
  let added = 0;
  for (const file of files) {
    const dot = file.name.lastIndexOf(".");
    const base = dot > 0 ? file.name.slice(0, dot) : file.name;
    const ext = dot > 0 ? file.name.slice(dot + 1) : "flac";
    const [artist, title] = base.includes(" - ") ? base.split(" - ", 2) : ["Local Library", base];
    const info = inferFormatFromExt(ext);
    state.library.push({
      title: title.trim(),
      artist: artist.trim(),
      ext: ext.toLowerCase(),
      format: info.format,
      kind: info.kind,
      sizeBytes: file.size,
      source: "Local file"
    });
    added++;
  }
  updateBadges();
  renderLibrary();
  if (added) showToast(`Scanned ${added} local file${added === 1 ? "" : "s"}`);
});

document.getElementById("lib-add-sample-btn").addEventListener("click", () => {
  for (const ref of REFERENCE_CATALOG.slice(0, 5)) {
    if (state.library.some((t) => t.title === ref.title && t.artist === ref.artist)) continue;
    state.library.push({
      title: ref.title,
      artist: ref.artist,
      ext: ref.ext,
      format: ref.format,
      kind: ref.kind,
      sizeBytes: ref.sizeBytes,
      source: "Reference"
    });
  }
  updateBadges();
  renderLibrary();
  showToast("Added reference tracks to Library");
});

document.getElementById("lib-search").addEventListener("input", (ev) => {
  state.libraryQuery = ev.target.value;
  renderLibrary();
});

document.querySelectorAll("[data-lib-filter]").forEach((btn) => {
  btn.addEventListener("click", () => {
    state.libraryFilter = btn.dataset.libFilter;
    document.querySelectorAll("[data-lib-filter]").forEach((b) => b.classList.toggle("active", b === btn));
    renderLibrary();
  });
});

// --- 03: Playlists ---
function addTrackToPlaylist(track) {
  const pl = activePlaylist();
  pl.tracks.push(track);
  persistPlaylists();
  updateBadges();
  renderPlaylists();
  renderSyncSummary();
}

function loadSamplePlaylist() {
  const pl = activePlaylist();
  pl.name = "BEV Audio Atmos Demo";
  pl.tracks = SAMPLE_PLAYLIST_TRACKS.map((t) => ({ ...t }));
  for (const t of pl.tracks) {
    if (!state.library.some((x) => x.title === t.title && x.artist === t.artist)) {
      state.library.push({ ...t, sizeBytes: 24500000, source: "Sample" });
    }
    if (!state.downloads.some((x) => x.title === t.title && x.artist === t.artist)) {
      state.downloads.push({
        title: t.title,
        artist: t.artist,
        format: t.format,
        kind: t.kind,
        status: "Needs local file",
        progress: 0
      });
    }
  }
  persistPlaylists();
  updateBadges();
  renderPlaylists();
  renderDownloads();
  renderLibrary();
  renderSyncSummary();
  showToast("Loaded sample EV playlist (5 tracks)");
}

function renderPlaylists() {
  const listEl = document.getElementById("pl-sidebar-list");
  const pl = activePlaylist();
  document.getElementById("pl-name").value = pl.name;
  document.getElementById("pl-pref").value = pl.preference || state.settings.preference;
  document.getElementById("pl-profile").value = pl.profile || state.settings.profile;

  listEl.innerHTML = state.playlists.map((p) => `
    <button class="pl-item ${p.id === pl.id ? "active" : ""}" type="button" data-select-pl="${esc(p.id)}">
      <div class="pl-item-name">${esc(p.name)}</div>
      <div class="pl-item-meta">${p.tracks.length} track${p.tracks.length === 1 ? "" : "s"} · ${esc(p.preference)}</div>
    </button>
  `).join("");

  listEl.querySelectorAll("[data-select-pl]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.activePlaylistId = btn.dataset.selectPl;
      renderPlaylists();
      renderSyncSummary();
    });
  });

  const empty = document.getElementById("pl-empty");
  const wrap = document.getElementById("pl-table-wrap");
  const tbody = document.querySelector("#pl-table tbody");
  empty.hidden = pl.tracks.length > 0;
  wrap.hidden = pl.tracks.length === 0;

  const safeFolder = sanitizeFilename(pl.name || "Playlist");
  tbody.innerHTML = pl.tracks.map((t, i) => {
    const dest = `Playlists/${safeFolder}/${String(i + 1).padStart(3, "0")} - ${sanitizeFilename(`${t.artist} - ${t.title}.${t.ext || "m4a"}`)}`;
    return `
      <tr>
        <td class="mono">${String(i + 1).padStart(2, "0")}</td>
        <td style="color:var(--text-muted);">${esc(t.artist)}</td>
        <td>${esc(t.title)}</td>
        <td><span class="${formatPillClass(t.kind)}">${esc(t.format || t.ext || "AUDIO")}</span></td>
        <td class="mono" style="font-size:12px;">${esc(dest)}</td>
        <td><button class="btn ghost sm" type="button" data-rm-track="${i}" aria-label="Remove track">✕</button></td>
      </tr>
    `;
  }).join("");

  tbody.querySelectorAll("[data-rm-track]").forEach((btn) => {
    btn.addEventListener("click", () => {
      pl.tracks.splice(Number(btn.dataset.rmTrack), 1);
      persistPlaylists();
      updateBadges();
      renderPlaylists();
      renderSyncSummary();
    });
  });
}

document.getElementById("new-pl-btn").addEventListener("click", () => {
  const idx = state.playlists.length + 1;
  const id = `pl-${Date.now()}`;
  state.playlists.push({
    id,
    name: `Drive Mix ${idx}`,
    preference: state.settings.preference,
    profile: state.settings.profile,
    tracks: []
  });
  state.activePlaylistId = id;
  persistPlaylists();
  renderPlaylists();
  showToast(`Created Drive Mix ${idx}`);
});

document.getElementById("pl-name").addEventListener("input", (ev) => {
  activePlaylist().name = ev.target.value || "Playlist";
  persistPlaylists();
  renderPlaylists();
});

document.getElementById("pl-pref").addEventListener("change", (ev) => {
  activePlaylist().preference = ev.target.value;
  persistPlaylists();
  renderSyncSummary();
});

document.getElementById("pl-profile").addEventListener("change", (ev) => {
  activePlaylist().profile = ev.target.value;
  persistPlaylists();
  renderSyncSummary();
});

document.getElementById("sample-pl-btn").addEventListener("click", loadSamplePlaylist);

document.getElementById("pl-file").addEventListener("change", async (ev) => {
  const file = ev.target.files[0];
  if (!file) return;
  const text = await file.text();
  const pl = activePlaylist();
  if (file.name.endsWith(".json")) {
    const parsed = JSON.parse(text);
    const catalog = parseCatalogJsonTracks(parsed);
    if (catalog) {
      pl.name = parsed.name || file.name.replace(/\.json$/i, "");
      pl.sourceProvider = catalog.source;
      pl.tracks = catalog.tracks;
    } else {
      pl.name = parsed.name || file.name.replace(/\.json$/i, "");
      pl.tracks = (parsed.tracks || []).map((t) => ({
        artist: t.artist || "Unknown",
        title: t.title || "Untitled",
        ext: t.ext || "m4a",
        format: t.format || inferFormatFromExt(t.ext || "m4a").format,
        kind: t.kind || inferFormatFromExt(t.ext || "m4a").kind,
        ready: false
      }));
    }
  } else {
    pl.name = file.name.replace(/\.m3u8?$/i, "");
    pl.tracks = [];
    for (const line of text.split(/\r?\n/)) {
      const s = line.trim();
      if (!s || s.startsWith("#")) continue;
      const base = s.split(/[\\/]/).pop() || s;
      const dot = base.lastIndexOf(".");
      const stem = dot > 0 ? base.slice(0, dot) : base;
      const ext = dot > 0 ? base.slice(dot + 1) : "m4a";
      const [artist, title] = stem.includes(" - ") ? stem.split(" - ", 2) : ["Unknown", stem];
      const info = inferFormatFromExt(ext);
      pl.tracks.push({ artist: artist.trim(), title: title.trim(), ext, format: info.format, kind: info.kind, ready: false });
    }
  }
  persistPlaylists();
  updateBadges();
  renderPlaylists();
  renderSyncSummary();
  showToast(`Imported ${pl.tracks.length} tracks into ${pl.name}`);
});

// --- 04: Downloads ---
function addToDownloads(item) {
  if (state.downloads.some((d) => d.title === item.title && d.artist === item.artist)) return;
  state.downloads.push(item);
  updateBadges();
  renderDownloads();
}

function renderDownloads() {
  const empty = document.getElementById("dl-empty");
  const wrap = document.getElementById("dl-table-wrap");
  const tbody = document.querySelector("#dl-table tbody");

  const readyCount = state.downloads.filter((d) => d.status === "Ready locally").length;
  const needsCount = state.downloads.filter((d) => d.status !== "Ready locally").length;
  document.getElementById("dl-kpi-queued").textContent = String(state.downloads.length);
  document.getElementById("dl-kpi-ready").textContent = String(readyCount);
  document.getElementById("dl-kpi-needs").textContent = String(needsCount);

  empty.hidden = state.downloads.length > 0;
  wrap.hidden = state.downloads.length === 0;

  tbody.innerHTML = state.downloads.map((d, i) => {
    const statusPill = d.status === "Ready locally"
      ? "pill ok"
      : d.status === "Paused"
        ? "pill warn"
        : "pill";
    return `
      <tr>
        <td>
          <div style="font-weight:500;">${esc(d.title)}</div>
          <div style="font-size:12px; color:var(--text-muted);">${esc(d.artist)}</div>
        </td>
        <td><span class="${formatPillClass(d.kind)}">${esc(d.format)}</span></td>
        <td><span class="${statusPill}">${esc(d.status)}</span></td>
        <td style="min-width:130px;">
          <div class="progress-track">
            <div class="progress-fill ${d.status === "Ready locally" ? "ok" : ""}" style="width:${d.progress}%;"></div>
          </div>
        </td>
        <td>
          <button class="btn sm" type="button" data-dl-mark="${i}">${d.status === "Ready locally" ? "Reset" : "Mark ready"}</button>
        </td>
      </tr>
    `;
  }).join("");

  tbody.querySelectorAll("[data-dl-mark]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const d = state.downloads[Number(btn.dataset.dlMark)];
      if (!d) return;
      if (d.status === "Ready locally") {
        d.status = "Needs local file";
        d.progress = 0;
      } else {
        d.status = "Ready locally";
        d.progress = 100;
      }
      renderDownloads();
    });
  });
}

document.getElementById("dl-pause-all-btn").addEventListener("click", (ev) => {
  state.downloadsPaused = !state.downloadsPaused;
  for (const d of state.downloads) {
    if (d.status === "Ready locally") continue;
    d.status = state.downloadsPaused ? "Paused" : "Needs local file";
  }
  ev.target.textContent = state.downloadsPaused ? "Resume all" : "Pause all";
  renderDownloads();
});

document.getElementById("dl-clear-done-btn").addEventListener("click", () => {
  state.downloads = state.downloads.filter((d) => d.status !== "Ready locally");
  updateBadges();
  renderDownloads();
  showToast("Cleared ready items");
});

// --- 05: USB Drive Layout ---
function renderLayout() {
  const capGb = Math.max(8, Number(document.getElementById("drv-cap").value) || 256);
  const camGb = Math.min(2.0, Math.max(1.5, Number(document.getElementById("cam-gb").value) || 2.0));
  const sector = Number(document.getElementById("sector-size").value) || 512;
  const dual = state.usbMode === "dual";
  const musicGb = dual ? Math.max(0, capGb - camGb) : capGb;

  const tbody = document.querySelector("#layout-table tbody");
  const rows = dual
    ? [
        [1, "DASHCAM", `${camGb.toFixed(1)} GB`, "exFAT", "128 KiB", Math.floor((128 * 1024) / sector)],
        [2, "MUSIC", `${musicGb.toFixed(1)} GB`, "FAT32", "32 KiB", Math.floor((32 * 1024) / sector)]
      ]
    : [[1, "MUSIC", `${musicGb.toFixed(1)} GB`, "FAT32", "32 KiB", Math.floor((32 * 1024) / sector)]];

  tbody.innerHTML = rows
    .map((r) => `<tr>${r.map((c, idx) => `<td class="${idx >= 2 ? "mono" : ""}">${esc(c)}</td>`).join("")}</tr>`)
    .join("");

  const camEl = document.getElementById("viz-cam");
  const musicEl = document.getElementById("viz-music");
  const afterEl = document.getElementById("viz-after-label");
  const schemeEl = document.getElementById("viz-scheme-label");
  const rulerEnd = document.getElementById("ruler-end");

  if (dual) {
    const rawPct = (camGb / capGb) * 100;
    const camPct = Math.max(18, Math.min(35, rawPct + 16));
    camEl.hidden = false;
    camEl.style.width = `${camPct.toFixed(1)}%`;
    camEl.textContent = `DASHCAM ${camGb.toFixed(1)} GB exFAT`;
    musicEl.style.width = `${(100 - camPct).toFixed(1)}%`;
    afterEl.textContent = "After (guide preset)";
    schemeEl.textContent = "MBR dual partition";
    document.getElementById("rail-usb-sub").textContent = `${musicGb.toFixed(1)} GB MUSIC · FAT32`;
  } else {
    camEl.hidden = true;
    musicEl.style.width = "100%";
    afterEl.textContent = "After (existing drive)";
    schemeEl.textContent = "Single MUSIC volume";
    document.getElementById("rail-usb-sub").textContent = `${capGb.toFixed(1)} GB MUSIC · FAT32`;
  }
  musicEl.textContent = `MUSIC ${musicGb.toFixed(1)} GB FAT32`;
  rulerEnd.textContent = `${capGb} GB`;
  document.getElementById("rail-usb-label").textContent = `${capGb} GB Preview`;
}

document.getElementById("calc-layout-btn").addEventListener("click", renderLayout);
document.querySelectorAll("[data-usb-mode]").forEach((btn) => {
  btn.addEventListener("click", () => {
    state.usbMode = btn.dataset.usbMode;
    document.querySelectorAll("[data-usb-mode]").forEach((b) => b.classList.toggle("active", b === btn));
    renderLayout();
  });
});

document.querySelectorAll("[data-go-view]").forEach((btn) => {
  btn.addEventListener("click", () => setView(btn.dataset.goView));
});

const usbCheckBtn = document.getElementById("usb-check-btn");
if (usbCheckBtn) {
  usbCheckBtn.addEventListener("click", async () => {
    const resultEl = document.getElementById("usb-check-result");
    const nextBtn = document.getElementById("usb-next-btn");
    if (!("showDirectoryPicker" in window)) {
      resultEl.hidden = false;
      resultEl.innerHTML = "<strong>Browser note:</strong> Direct USB folder check works in Desktop Chrome or Edge. In Safari/Firefox, you can still build playlists and export <code>bev-job.json</code> for the desktop app.";
      nextBtn.hidden = false;
      return;
    }
    try {
      const dirHandle = await window.showDirectoryPicker({ mode: "read" });
      const name = dirHandle.name || "USB Drive";
      if (name.toUpperCase() === "DASHCAM") {
        resultEl.hidden = false;
        resultEl.innerHTML = "<strong>Wrong folder selected (<code>DASHCAM</code>):</strong> Please select the <code>MUSIC</code> partition instead so dashcam recordings stay untouched.";
        nextBtn.hidden = true;
        return;
      }
      let topFolders = 0;
      let audioFiles = 0;
      let hasPlaylists = false;
      let hasDashcam = false;
      for await (const entry of dirHandle.values()) {
        if (entry.kind === "directory") {
          topFolders++;
          const upper = entry.name.toUpperCase();
          if (upper === "PLAYLISTS") hasPlaylists = true;
          if (upper === "DASHCAM") hasDashcam = true;
        } else if (entry.kind === "file" && /\.(flac|m4a|mp3|aac|mp4|wav)$/i.test(entry.name)) {
          audioFiles++;
        }
      }
      const notes = [];
      if (hasDashcam) notes.push("<code>DASHCAM</code> folder detected (protected automatically)");
      if (hasPlaylists) notes.push("<code>Playlists</code> folder ready");
      if (audioFiles > 0) notes.push(`${audioFiles} audio file(s) at root`);
      resultEl.hidden = false;
      resultEl.innerHTML = `<strong>Ready: <code>${escapeHtml(name)}</code></strong> — ${topFolders} folder(s) found${notes.length ? " · " + notes.join(" · ") : ""}. Click <strong>Next: Pick music →</strong> to build or sync your playlists.`;
      nextBtn.hidden = false;
      showToast(`USB drive "${name}" is ready`);
    } catch (err) {
      if (err && err.name === "AbortError") return;
      resultEl.hidden = false;
      resultEl.textContent = `Could not inspect folder: ${err.message || err}`;
    }
  });
}

// --- 06: Sync & Verify ---
function renderSyncSummary() {
  const pl = activePlaylist();
  const safeFolder = sanitizeFilename(pl.name || "Playlist");
  let blocked = 0;
  for (let i = 0; i < pl.tracks.length; i++) {
    const t = pl.tracks[i];
    const rel = `Playlists/${safeFolder}/${String(i + 1).padStart(3, "0")} - ${sanitizeFilename(`${t.artist} - ${t.title}.${t.ext || "m4a"}`)}`;
    if (!validateSafeRelative(rel)) blocked++;
  }
  document.getElementById("rev-count").textContent = String(pl.tracks.length);
  document.getElementById("rev-pref").textContent = pl.preference || state.settings.preference;
  document.getElementById("rev-profile").textContent = (pl.profile || state.settings.profile) === "be6-dual" ? "BE 6 dual partition" : "Music only";
  const blockedEl = document.getElementById("rev-blocked");
  blockedEl.textContent = String(blocked);
  blockedEl.className = blocked === 0 ? "kpi-val ok" : "kpi-val err";
}

function buildPortableJob() {
  const pl = activePlaylist();
  const safeFolder = sanitizeFilename(pl.name || "Playlist");
  const tracks = pl.tracks.map((t, i) => {
    const dest = `Playlists/${safeFolder}/${String(i + 1).padStart(3, "0")} - ${sanitizeFilename(`${t.artist} - ${t.title}.${t.ext || "m4a"}`)}`;
    if (!validateSafeRelative(dest)) throw new Error(`Unsafe relative path rejected: ${dest}`);
    return { artist: t.artist, title: t.title, dest_relative: dest };
  });
  return {
    schema_version: 1,
    playlist_name: pl.name || "Playlist",
    preference: pl.preference || state.settings.preference,
    drive_profile: pl.profile || state.settings.profile,
    tracks
  };
}

function downloadJsonFile(filename, data) {
  const blob = new Blob([JSON.stringify(data, null, 2)], { type: "application/json" });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = filename;
  a.click();
  URL.revokeObjectURL(a.href);
}

document.getElementById("export-job-btn").addEventListener("click", () => {
  try {
    const job = buildPortableJob();
    downloadJsonFile("bev-job.json", job);
    logLine(`Exported bev-job.json (${job.tracks.length} tracks). Run: bevaudio job import ./bev-job.json`);
    showToast("Exported bev-job.json");
  } catch (err) {
    logLine(`ERROR: ${err.message}`);
    showToast(err.message);
  }
});

document.getElementById("sync-folder-btn").addEventListener("click", () => {
  if (!("showDirectoryPicker" in window)) {
    logLine("Direct folder access is not supported in this browser. Export bev-job.json instead.");
    showToast("Use Chrome/Edge for direct copy, or export job file.");
    return;
  }
  document.getElementById("audio-files").click();
});

document.getElementById("audio-files").addEventListener("change", async (ev) => {
  const files = [...ev.target.files];
  if (!files.length) return;
  try {
    const dirHandle = await window.showDirectoryPicker({ mode: "readwrite" });
    if (dirHandle.name.toUpperCase() === "DASHCAM") {
      logLine("BLOCKED: Refusing to write into a folder named DASHCAM.");
      showToast("Blocked DASHCAM folder");
      return;
    }
    const sub = await dirHandle.getDirectoryHandle(sanitizeFilename(activePlaylist().name || "BEV Audio"), { create: true });
    for (const file of files) {
      const safeName = sanitizeFilename(file.name);
      const bytes = new Uint8Array(await file.arrayBuffer());
      const srcHash = await sha256Hex(bytes);
      const outHandle = await sub.getFileHandle(safeName, { create: true });
      const writable = await outHandle.createWritable();
      await writable.write(bytes);
      await writable.close();
      const readback = new Uint8Array(await (await outHandle.getFile()).arrayBuffer());
      const dstHash = await sha256Hex(readback);
      if (srcHash !== dstHash) throw new Error(`SHA-256 mismatch on ${safeName}`);
      logLine(`COPIED + VERIFIED: ${safeName} (${srcHash.slice(0, 12)}…)`);
    }
    showToast(`Copied and verified ${files.length} file${files.length === 1 ? "" : "s"}`);
  } catch (err) {
    logLine(`ERROR: ${err.message}`);
  }
});

async function sha256Hex(bytes) {
  const digest = await crypto.subtle.digest("SHA-256", bytes);
  return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

// --- 07: Playback Tests ---
const vehicleInput = document.getElementById("tst-veh");
const firmwareInput = document.getElementById("tst-fw");
const lastTest = state.vehicleTests[0];
if (lastTest) {
  vehicleInput.value = lastTest.vehicle || "";
  firmwareInput.value = lastTest.firmware === "unknown" ? "" : lastTest.firmware || "";
}
vehicleInput.addEventListener("input", renderVehicleTests);
firmwareInput.addEventListener("input", renderVehicleTests);

function renderVehicleTests() {
  const vehicle = vehicleInput.value.trim().toLowerCase();
  const firmware = firmwareInput.value.trim().toLowerCase() || "unknown";
  const models = new Set(state.vehicleTests.map(r => r.vehicle).filter(Boolean));
  document.getElementById("ev-models").replaceChildren(...Array.from(models, model => new Option(model, model)));
  const tbody = document.querySelector("#tst-table tbody");
  const checklistBody = document.getElementById("tst-checklist-body");
  const summaryPill = document.getElementById("tst-summary-pill");

  const latestByCode = new Map();
  for (const r of state.vehicleTests) {
    if ((r.vehicle || "").trim().toLowerCase() !== vehicle || (r.firmware || "unknown").trim().toLowerCase() !== firmware) continue;
    if (!latestByCode.has(r.code)) latestByCode.set(r.code, r);
  }
  summaryPill.textContent = `${latestByCode.size} / ${TEST_SCENARIOS.length} recorded`;

  checklistBody.innerHTML = TEST_SCENARIOS.map((sc) => {
    const latest = latestByCode.get(sc.code);
    const pillClass = !latest
      ? "pill"
      : latest.status === "atmos-indicated" || latest.status === "playable"
        ? "pill ok"
        : latest.status === "visible"
          ? "pill warn"
          : "pill err";
    return `
      <tr>
        <td class="mono">${esc(sc.code)}</td>
        <td>${esc(sc.label)}</td>
        <td><span class="${pillClass}">${esc(latest ? latest.status : "not tested")}</span></td>
        <td><button class="btn sm" type="button" data-quick-pass="${esc(sc.code)}">Mark playable</button></td>
      </tr>
    `;
  }).join("");

  checklistBody.querySelectorAll("[data-quick-pass]").forEach((btn) => {
    btn.addEventListener("click", () => {
      recordVehicleTest(btn.dataset.quickPass, "playable");
    });
  });

  tbody.innerHTML = state.vehicleTests.map((r) => {
    const pillClass = r.status === "atmos-indicated" || r.status === "playable"
      ? "pill ok"
      : r.status === "visible"
        ? "pill warn"
        : "pill err";
    return `
      <tr>
        <td>${esc(r.vehicle || "Unspecified")}</td>
        <td class="mono">${esc(r.firmware)}</td>
        <td class="mono">${esc(r.code)}</td>
        <td><span class="${pillClass}">${esc(r.status)}</span></td>
        <td class="mono" style="color:var(--text-muted);">${esc(r.recorded_at)}</td>
      </tr>
    `;
  }).join("");
}

function recordVehicleTest(code, status) {
  const firmware = document.getElementById("tst-fw").value.trim() || "unknown";
  const vehicle = vehicleInput.value.trim();
  if (!vehicle) {
    vehicleInput.focus();
    showToast("Enter your EV model before recording a test.");
    return;
  }
  state.vehicleTests.unshift({
    vehicle,
    firmware,
    code,
    status,
    recorded_at: new Date().toISOString().slice(0, 19).replace("T", " ")
  });
  saveJson(STORAGE_KEYS.tests, state.vehicleTests);
  renderVehicleTests();
  showToast(`Recorded ${code}: ${status}`);
}

document.getElementById("save-tst-btn").addEventListener("click", () => {
  recordVehicleTest(
    document.getElementById("tst-code").value,
    document.getElementById("tst-status").value
  );
});

document.getElementById("export-tst-btn").addEventListener("click", () => {
  downloadJsonFile("bev-vehicle-tests.json", state.vehicleTests);
  showToast("Exported bev-vehicle-tests.json");
});

// --- 08: Audio Pack Import ---
document.getElementById("pack-files").addEventListener("change", (ev) => {
  const byName = new Map([...ev.target.files].map((f) => [f.name, f]));
  const tbody = document.querySelector("#pack-table tbody");
  let present = 0;
  let missing = 0;
  let bad = 0;
  let html = "";
  for (let i = 1; i <= 11; i++) {
    const filename = `BE6_Audio.7z.${String(i).padStart(3, "0")}`;
    const expected = EXPECTED_PACK_SIZES[i - 1];
    const file = byName.get(filename);
    let status = "missing";
    let statusClass = "pill warn";
    let actual = "—";
    if (file) {
      actual = formatBytes(file.size);
      if (Math.abs(file.size - expected) <= 500 * 1024 * 1024) {
        status = "present";
        statusClass = "pill ok";
        present++;
      } else {
        status = "size mismatch";
        statusClass = "pill err";
        bad++;
      }
    } else {
      missing++;
    }
    html += `<tr><td class="mono">${i}</td><td class="mono">${filename}</td><td class="mono">${formatBytes(expected)}</td><td class="mono">${actual}</td><td><span class="${statusClass}">${status}</span></td></tr>`;
  }
  document.getElementById("pack-kpi-present").textContent = String(present);
  document.getElementById("pack-kpi-missing").textContent = String(missing);
  document.getElementById("pack-kpi-bad").textContent = String(bad);
  document.getElementById("pack-empty").hidden = true;
  document.getElementById("pack-table-wrap").hidden = false;
  tbody.innerHTML = html;
  showToast(`Checked 11 parts: ${present} present, ${missing} missing`);
});

// --- 09: Settings ---
document.querySelectorAll("[data-set-theme]").forEach((btn) => {
  btn.addEventListener("click", () => {
    applyTheme(btn.dataset.setTheme);
    showToast(`Theme set to ${btn.dataset.setTheme}`);
  });
});

document.getElementById("set-default-pref").value = state.settings.preference;
document.getElementById("set-default-profile").value = state.settings.profile;
document.getElementById("set-amazon-enabled").checked = Boolean(state.settings.amazonMusicEnabled);

document.getElementById("set-amazon-enabled").addEventListener("change", (ev) => {
  state.settings.amazonMusicEnabled = ev.target.checked;
  persistSettings();
  showToast(`Amazon Music (optional) ${ev.target.checked ? "enabled" : "disabled"}`);
});

document.getElementById("pl-url-btn").addEventListener("click", () => {
  const input = document.getElementById("pl-url-input");
  const statusEl = document.getElementById("pl-url-status");
  try {
    const parsed = parseMusicServiceUrl(input.value);
    if (parsed.provider === "amazon-music" && !state.settings.amazonMusicEnabled) {
      state.settings.amazonMusicEnabled = true;
      document.getElementById("set-amazon-enabled").checked = true;
      persistSettings();
    }
    const id = `pl-${Date.now()}`;
    state.playlists.push({
      id,
      name: `${parsed.label} ${parsed.playlistId.slice(0, 8)}`,
      sourceProvider: parsed.provider,
      sourceUrl: parsed.canonicalUrl,
      preference: state.settings.preference,
      profile: state.settings.profile,
      tracks: []
    });
    state.activePlaylistId = id;
    persistPlaylists();
    renderPlaylists();
    input.value = "";
    const optTag = parsed.optional ? " (optional)" : "";
    statusEl.innerHTML = `<span class="pill ok">${esc(parsed.label)}${optTag}</span> Linked cleanly: <code>${esc(parsed.canonicalUrl)}</code>. Import its exported JSON or add matching local files.`;
    showToast(`Linked ${parsed.label} playlist`);
  } catch (err) {
    statusEl.innerHTML = `<span class="pill err">Invalid link</span> ${esc(err.message)}`;
    showToast(err.message);
  }
});

document.getElementById("set-default-pref").addEventListener("change", (ev) => {
  state.settings.preference = ev.target.value;
  persistSettings();
  showToast("Saved default quality policy");
});

document.getElementById("set-default-profile").addEventListener("change", (ev) => {
  state.settings.profile = ev.target.value;
  persistSettings();
  showToast("Saved default drive profile");
});

document.getElementById("export-state-btn").addEventListener("click", () => {
  downloadJsonFile("bev-audio-backup.json", {
    settings: state.settings,
    playlists: state.playlists,
    vehicleTests: state.vehicleTests
  });
  showToast("Exported local backup");
});

document.getElementById("reset-data-btn").addEventListener("click", () => {
  Object.values(STORAGE_KEYS).forEach((k) => {
    try { localStorage.removeItem(k); } catch {}
  });
  state.vehicleTests = [];
  vehicleInput.value = "";
  firmwareInput.value = "";
  state.playlists = [{ id: "pl-roadtrip", name: "RoadTrip", preference: "atmos-preferred", profile: "be6-dual", tracks: [] }];
  state.activePlaylistId = "pl-roadtrip";
  state.downloads = [];
  state.library = [];
  applyTheme("dark");
  updateBadges();
  renderPlaylists();
  renderDownloads();
  renderLibrary();
  renderVehicleTests();
  renderSyncSummary();
  showToast("Reset local browser data");
});

// --- 10: First-Time Setup Overlay ---
const setupOverlay = document.getElementById("setup-overlay");

function openSetup() {
  setupOverlay.hidden = false;
}

function closeSetup(targetView) {
  setupOverlay.hidden = true;
  try { localStorage.setItem(STORAGE_KEYS.onboarding, "1"); } catch {}
  if (targetView) switchView(targetView);
}

document.getElementById("setup-skip-btn").addEventListener("click", () => closeSetup());
document.getElementById("setup-theme-btn").addEventListener("click", toggleTheme);
document.getElementById("theme-toggle-btn").addEventListener("click", toggleTheme);

document.querySelectorAll("[data-setup-go]").forEach((btn) => {
  btn.addEventListener("click", () => closeSetup(btn.dataset.setupGo));
});

document.querySelectorAll("[data-open-setup]").forEach((btn) => {
  btn.addEventListener("click", openSetup);
});

document.querySelectorAll(".nav-item[data-view]").forEach((btn) => {
  btn.addEventListener("click", () => switchView(btn.dataset.view));
});

document.querySelectorAll("[data-go]").forEach((btn) => {
  btn.addEventListener("click", () => switchView(btn.dataset.go));
});

document.querySelectorAll("[data-load-sample]").forEach((btn) => {
  btn.addEventListener("click", () => {
    loadSamplePlaylist();
    switchView("playlists");
  });
});

// Discover search, scope tabs & quality buttons
document.getElementById("discover-search").addEventListener("input", (ev) => {
  state.discoverQuery = ev.target.value;
  renderDiscover();
});

document.querySelectorAll("[data-scope]").forEach((btn) => {
  btn.addEventListener("click", () => {
    state.discoverScope = btn.dataset.scope;
    document.querySelectorAll("[data-scope]").forEach((b) => b.classList.toggle("active", b === btn));
    renderDiscover();
  });
});

document.querySelectorAll("[data-quality]").forEach((btn) => {
  btn.addEventListener("click", () => {
    const q = btn.dataset.quality;
    document.querySelectorAll("[data-quality]").forEach((b) => b.classList.toggle("active", b === btn));
    state.settings.preference = q;
    activePlaylist().preference = q;
    persistSettings();
    persistPlaylists();
    renderSyncSummary();
    showToast(`Quality policy: ${q}`);
  });
});

// Keyboard shortcuts: Esc closes setup overlay, Cmd/Ctrl+K focuses Discover search
document.addEventListener("keydown", (ev) => {
  if (ev.key === "Escape" && !setupOverlay.hidden) {
    closeSetup();
  }
  if ((ev.metaKey || ev.ctrlKey) && ev.key.toLowerCase() === "k") {
    ev.preventDefault();
    switchView("discover");
    document.getElementById("discover-search").focus();
  }
});

// --- Service worker ---
if ("serviceWorker" in navigator) {
  navigator.serviceWorker.register("./sw.js").catch(() => {});
}

// --- Boot & Deep-link params (?view=... / ?tab=..., ?sample=1, ?tour=0|1, ?theme=dark|light) ---
const params = new URLSearchParams(window.location.search);
const savedTheme = (() => {
  try { return localStorage.getItem(STORAGE_KEYS.theme); } catch { return null; }
})();
applyTheme(params.get("theme") || savedTheme || "dark");

detectCapabilities();
renderLayout();
renderDiscover();
renderLibrary();
renderPlaylists();
renderDownloads();
renderVehicleTests();
renderSyncSummary();
updateBadges();

if (params.get("sample") === "1") {
  loadSamplePlaylist();
}

const initialView = params.get("view") || params.get("tab");
if (initialView) {
  switchView(initialView === "layout" ? "usb" : initialView === "review" ? "sync" : initialView);
}

const seenSetup = (() => {
  try { return localStorage.getItem(STORAGE_KEYS.onboarding) === "1"; } catch { return false; }
})();

if (params.get("tour") === "1" || (!seenSetup && params.get("tour") !== "0")) {
  openSetup();
}
