# BEV Audio

Prepare USB music for Mahindra electric vehicles using the desktop app, CLI or offline web app. Your music stays on your device.

Playback formats and USB layouts vary by model, trim and firmware. The dual-partition preset is specific to the BE 6. Record playback tests for your own vehicle before copying a full library.

Run it directly in your browser, install it as a standalone app (PWA), or pair it with the companion CLI/desktop app when you need native sync or `ffprobe` inspection.

> **Your music stays on your device.** Audio files are never uploaded, credentials are never stored in exported jobs, and the browser app never erases or formats a USB drive.

---

## Features

- **10 guided screens with Dark & Light themes** — Switch between Night Drive carbon-graphite dark mode and warm alabaster light mode from the sidebar or Settings.
- **First-Time Setup welcome screen** — Guides new drivers to connect a USB drive, import an audio pack, or explore the reference library without connecting hardware.
- **Discover (`⌘K` search)** — Filter a curated EV reference catalog across Dolby Atmos (E-AC-3 JOC), Lossless FLAC, and Stereo controls, then queue tracks or add them straight to a playlist.
- **Music Library** — Scan local `.flac`, `.m4a`, `.mp3`, `.aac`, `.mp4`, and `.wav` files directly in the browser without uploading them.
- **Playlists & quality policy** — Create playlists, paste **Spotify**, **Apple Music**, **YouTube Music**, or **Amazon Music (optional)** playlist links, import `.m3u8` / exported `.json` files (tracking tokens stripped locally), choose a quality policy (`Atmos preferred`, `Atmos only`, or `Stereo`), and preview safe FAT32 destination paths on `MUSIC`.
- **Downloads queue** — Track which queued songs are ready locally and which still need matching files on disk, with Pause/Resume controls and a strict E-AC-3 JOC verification note.
- **USB Drive layout preview** — Interactive before/after MBR partition diagram for simultaneous dashcam recording (`DASHCAM` 1.5–2.0 GB exFAT, 128 KiB clusters) and music playback (`MUSIC` remaining FAT32, 32 KiB clusters).
- **Sync & Verify** — Pre-flight safety checks, direct folder copy with **SHA-256 readback verification** on desktop Chrome/Edge, or clean `bev-job.json` handoff for Safari/Firefox and the CLI.
- **Playback Test log** — Quick parked-vehicle checklist (`01`–`05` test scenarios) saved locally by firmware version with one-click JSON export.
- **Audio Pack Import** — Checks all 11 split archive parts (`BE6_Audio.7z.001`–`.011`) for missing or truncated files before you extract locally.
- **Offline-ready PWA** — Zero external runtime dependencies; caches only the app shell so it launches cleanly offline.

---

## Screenshots

These screenshots show the earlier BE 6 branding.

| First-Time Setup | Discover (Dark) |
| --- | --- |
| ![First-Time Setup](docs/screenshots/01-first-time-setup.png) | ![Discover Dark](docs/screenshots/02-discover.png) |

| Playlists | USB Drive Layout |
| --- | --- |
| ![Playlists](docs/screenshots/03-playlists.png) | ![USB Drive](docs/screenshots/04-usb-drive.png) |

| Sync & Verify | Discover (Light) |
| --- | --- |
| ![Sync & Verify](docs/screenshots/05-sync-verify.png) | ![Discover Light](docs/screenshots/06-discover-light.png) |

<p align="center">
  <img src="docs/screenshots/07-mobile-discover.png" alt="Mobile Discover view (390x844)" width="280">
</p>

---

## How to Get Started

### Downloads & Live Website

Testing builds target Windows 11 x64, macOS Apple Silicon and Linux x64. Run `make prereqs` and `make dev` for the desktop app or `make release` for local packages in `dist/`. The installer and CLI archive include ffprobe and 7-Zip. Formatting is disabled on every platform pending hardware qualification.

On Windows, extract the ZIP and double-click **Start-BEV-Audio.cmd** to open a command prompt. For v0.1.0, open PowerShell in the extracted folder and run **.\bevaudio.exe --help**. The executable exits after each command.

Windows uses Get-Disk to discover physical USB disks. Select a mounted music volume and preview the sync before copying. Native eject is experimental. If Windows declines the request, close open files and use Safely Remove Hardware.

- **Live web app (GitHub Pages):** `https://sanudatta11.github.io/bev-audio/` *(when Pages is enabled for this repo)*

### 1. Launch the app locally

Serve the `web/` folder over `localhost` (required for Service Worker installation and direct USB folder sync):

```sh
python3 -m http.server 8080 --directory web
```

Then open **`http://localhost:8080`** in your browser.

### 2. Optional: Install as a desktop or mobile app

In Chrome, Edge, or supported browsers, click the **Install** icon in the top-left rail (or your browser's address bar) to install **BEV Audio** as a standalone window.

### Browser support

| Capability | Chrome / Edge (Desktop) | Safari / Firefox |
| --- | --- | --- |
| All 10 screens, layout preview & pack check | Supported | Supported |
| Offline PWA install | Supported | Supported |
| Direct copy to `MUSIC` folder + SHA-256 verify | **Supported** | Export `bev-job.json` |
| Partitioning / erasing a blank USB drive | Disabled pending validation | Disabled pending validation |

---

## How to Use

```mermaid
flowchart LR
    Setup["First-Time Setup"] --> Discover["Discover / Library"]
    Discover --> Playlist["Playlists"]
    Playlist --> USB["USB Drive Preview"]
    USB --> Sync["Sync & Verify"]
    Sync --> Test["Playback Test"]
```

1. **Choose your starting point** — On first launch, the **First-Time Setup** screen lets you jump to **Connect a USB drive**, **Import my music**, or **Explore the library**. Press `Esc` anytime to skip, or click the **BEV Audio** brand logo to reopen it later.
2. **Browse or scan music** — Use **Discover** to filter reference entries (`Atmos`, `FLAC`, `Stereo`) or open **Library** to scan local audio files from your computer.
3. **Build a playlist** — Open **Playlists**, import an `.m3u8`/`.json` playlist (or click **Load sample playlist**), pick your quality policy and drive profile, and verify the generated `Playlists/<Name>/...` paths.
4. **Preview your USB layout** — In **USB Drive**, choose **Custom dual layout** (keeps `DASHCAM` exFAT alongside FAT32 `MUSIC`) or **Use existing drive** and review the cluster size math.
5. **Sync or export** — In **Sync & Verify**:
   - Check that **Blocked unsafe paths** is `0`.
   - Click **Start sync** (Chrome/Edge) to copy files straight into a dedicated folder on `MUSIC` with SHA-256 readback verification, **or**
   - Click **Export sync job (PWA)** to download `bev-job.json` and run `bevaudio job import ./bev-job.json` with the CLI.
6. **Verify in the car** — Park your EV, connect the drive to its USB media port, and record which scenarios (`01`–`05`) play or display Dolby Atmos in **Playback Test**. Export results as JSON anytime.
7. **Check a split audio pack (optional)** — If you have `BE6_Audio.7z.001`–`.011`, select all parts in **Audio Pack Import** to catch missing or truncated files before extracting locally.

---

## Safety Guarantees

- **Non-destructive in browser:** Previewing layouts or syncing playlists never erases or formats a drive.
- **Dashcam protection:** Any destination path inside `DASHCAM/` or containing `..` is automatically blocked.
- **Existing files preserved:** Conflicting filenames are skipped instead of overwritten or deleted.
- **No silent exFAT substitution:** The `MUSIC` partition stays **FAT32** (32 KiB clusters) for BE 6 head-unit compatibility.
- **Clean job exports:** `bev-job.json` excludes credentials, absolute file paths, and erase authorization.

---

## How to Start Contributing

Contributions are welcome! Here is the fastest way to get up and running:

1. **Clone the repository:**
   ```sh
   git clone https://github.com/sanudatta11/bev-audio.git
   cd bev-audio
   ```
2. **Make your changes** (for the web app, edit `web/index.html`, `web/styles.css`, and `web/app.js` — no build step required).
3. **Run the local test suite** before opening a PR:
   ```sh
   # Web app checks + headless Chrome CDP E2E across all 10 screens
   node --check web/app.js && node --check web/sw.js && node tests/pwa_e2e.mjs

   # Rust core, rules, and real-media CLI tests (requires Rust + ffmpeg)
   cargo test --offline
   ```
4. **Open a pull request** from a feature branch describing what changed and confirming Dark, Light, and mobile (`390×844`) views look clean if you touched UI.

For architecture details, the full **`bevaudio` CLI** reference, the **Tauri 2 desktop application**, **WebAssembly rules**, and safety invariants, read the **[Developer Guide (docs/DEVELOPMENT.md)](docs/DEVELOPMENT.md)**. See **[TASKS.md](TASKS.md)** for open roadmap items.
