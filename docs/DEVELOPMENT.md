# Developer Guide — BEV Audio

This document covers the repository architecture, CLI reference, privileged helper, Tauri 2 desktop application, WebAssembly rules, and testing workflow for contributors. For end-user features and getting started with the client app, see [README.md](../README.md).

---

## Repository Layout

| Path | Description |
| --- | --- |
| `crates/bev-rules` | Pure Rust portable rules crate (cluster math, filename sanitization, path safety, `DASHCAM` block, layout preview, `bev-job.json` schema validation). Compiles to native and `wasm32-unknown-unknown`. |
| `crates/bev-core` | Shared native core: SQLite state (`rusqlite`), `fs2` per-device locking, drive planner & geometry verifier, `ffprobe` strict E-AC-3 JOC Atmos classifier, 11-part pack checker/reconciler, library scan/search, M3U8/JSON playlists, Apple Music catalog JSON parser & `CredentialStore`, approved asset & BitTorrent rights validators, temp-copy + SHA-256 readback sync, and vehicle test log. |
| `crates/bev-cli` | `bevaudio` CLI exposing all workflows with `--json`, `--db`, stable exit codes, and interactive confirmation on `drive apply`. |
| `crates/bev-macos-helper` | Validated privileged macOS disk-helper binary (reads `HelperFormatRequest` JSON on stdin, refuses `disk0`/unsafe targets, dry-run by default, `--execute` guarded until code-signed). |
| `web/` | Zero-build installable PWA (Stitch `BEV Audio` design system): dark/light themes, 10 screens, direct folder sync via File System Access API (Chrome/Edge), `bev-job.json` export fallback (Safari/Firefox), USB layout preview, 11-part archive checker, and model-specific playback test log. |
| `desktop/` | Tauri 2 + React + TypeScript desktop app using the shared command dispatcher and `bev-core`. |
| `tests/pwa_e2e.mjs` | Static, design-token, rule-parity, and live headless Chrome CDP E2E tests for `web/`. |
| `docs/screenshots/` | Rendered desktop, light-mode, and mobile screenshots used in `README.md`. |
| `TASKS.md` | Tracker for completed offline items and remaining external/hardware items. |

---

## Prerequisites

- **Rust** (`cargo`, `rustc`) — tested with Rust 1.99
- **FFmpeg / ffprobe** — required for real media inspection and the CLI E2E test suite
- **Node.js** (v20+) — required for `tests/pwa_e2e.mjs` and the `desktop/` frontend
- **Google Chrome / Chromium** — optional, enables the live headless Chrome CDP portion of `tests/pwa_e2e.mjs`
- **Optional:** `7z` / `7zz` (for extracting the 11-part `BE6_Audio.7z.001`–`.011` archive), `mediainfo`, `wasm-pack`

### Automated setup

Run these commands from the repository root. The preview makes no changes.

```sh
make preview-prereqs
make prereqs
# Open a fresh terminal after setup, then run from the repository root
make release
```

- **Windows x64** uses PowerShell and WinGet. If GNU Make is missing, run `winget install --exact --id GnuWin32.Make` and reopen PowerShell. Alternatively, skip Make and run `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/install-prereqs.ps1`.
- **macOS** needs Homebrew and Apple Command Line Tools. Run `xcode-select --install` if Make is missing.
- **Ubuntu 24.04 / Debian 12+** uses apt. Bootstrap with `sudo apt-get update && sudo apt-get install -y make`. When Node is older than 20, setup installs Node 22 under target/node-tools and prints a PATH command.

Setup installs build tools, stable Rust with the WebAssembly target, FFmpeg/ffprobe, 7-Zip, Node and desktop frontend dependencies. It builds the debug CLI and checks startup. Package managers can request administrator privileges. Windows setup accepts WinGet source and package agreements. Chrome, MediaInfo and wasm-pack remain optional. Run `make doctor` to inspect the toolchain.

Verify detected tools:

```sh
cargo build --bin be6
./target/debug/bevaudio tools
```

---

## Running Tests Locally

```sh
# 1. Rust workspace tests (unit, core integration, real ffmpeg-generated media CLI E2E)
cargo test --offline

# 2. PWA syntax, static manifest/SW, design tokens, rule parity, and live Chrome CDP E2E
node --check web/app.js && node --check web/sw.js && node tests/pwa_e2e.mjs

# 3. Verify portable rules compile for WebAssembly
rustup target add wasm32-unknown-unknown
cargo check --offline --target wasm32-unknown-unknown -p bev-rules
```

The Chrome CDP suite in `tests/pwa_e2e.mjs` starts an ephemeral local HTTP server, launches headless Chrome, verifies zero runtime/console errors, walks through all 10 screens, tests search, sample playlist loading, USB layout math, sync preflight KPIs, playback test persistence, dark/light theme toggling, and checks mobile `390×844` for horizontal overflow.

---

## CLI Reference (`bevaudio`)

### Drives & Partition Planning

Default guide preset (`be6-dual`):
- **Partition 1 (`DASHCAM`)**: 2 GB (1.5–2.0 GB selectable), **exFAT**, 128 KiB clusters
- **Partition 2 (`MUSIC`)**: Remaining space, **FAT32**, 32 KiB clusters

```sh
# List connected external physical USB drives
./target/debug/bevaudio drives list

# Generate a non-destructive preview plan (never formats on preview)
./target/debug/bevaudio drive plan --device disk4 --profile be6-dual

# Apply a saved plan (requires exact typed confirmation challenge)
./target/debug/bevaudio drive apply --plan <PLAN_ID>
```

> Destructive macOS/Windows erase requires a code-signed privileged helper (`bev-macos-helper` on macOS or a UAC Storage Management helper on Windows 11).

### Vehicle Playback Tests

```sh
# Stage checklist and relative M3U8 layout (no restricted Dolby vectors bundled)
./target/debug/bevaudio tests stage --target /Volumes/MUSIC

# Record observed vehicle results by firmware version
./target/debug/bevaudio tests record \
  --vehicle "BE 6 Launch Edition" \
  --firmware "AdrenoX-1.0" \
  --port "front-center-console" \
  --fs "fat32" \
  --code "03" \
  --status atmos-indicated

# View recorded results
./target/debug/bevaudio tests list
```

### 11-Part Audio Pack

```sh
# Check BE6_Audio.7z.001 through .011 presence and sizes
./target/debug/bevaudio pack check ./BE6_Audio

# Test archive integrity and extract to a fresh staging directory (requires 7z)
./target/debug/bevaudio pack import ./BE6_Audio --stage ./Music/BE6

# Reconcile AM-Atmos (1,009 expected) and AM-Lossless (2,226 expected)
./target/debug/bevaudio pack reconcile ./Music/BE6
```

### Library, Playlists, Job Import, Sync & Verify

```sh
# Scan local audio folder with ffprobe (strict E-AC-3 JOC Atmos detection)
./target/debug/bevaudio library scan ./Music/BE6

# Search indexed tracks
./target/debug/bevaudio search "Midnight"

# Import an M3U8 or portable JSON playlist
./target/debug/bevaudio playlist import ./RoadTrip.m3u8 --name RoadTrip

# Check local matches without changing the playlist. Missing entries retain a null matched_track_id.
./target/debug/bevaudio --json playlist resolve RoadTrip --prefer atmos

# Export a portable playlist JSON (strips audio, private paths, and query tokens)
./target/debug/bevaudio playlist export RoadTrip --out ./RoadTrip.portable.json

# Validate/import a portable job exported from the PWA (non-destructive)
./target/debug/bevaudio job import ./bev-job.json --out-report ./report.json

# Plan and apply sync (temp-copy -> sync_all -> SHA-256 readback -> atomic rename)
./target/debug/bevaudio sync plan --playlist RoadTrip --device usb-1 --target /Volumes/MUSIC --prefer atmos
./target/debug/bevaudio sync apply --plan <SYNC_PLAN_ID>

# Verify journaled files by SHA-256 readback and safely eject
./target/debug/bevaudio verify --device usb-1 --target /Volumes/MUSIC
./target/debug/bevaudio eject --device disk4
```

### Approved Sources & Rights Validation

```sh
# Validate an approved-assets.json manifest (HTTPS-only, safe paths, explicit permission)
./target/debug/bevaudio sources import ./approved-assets.json

# Offline rights validation before any BitTorrent peer connection (never connects)
./target/debug/bevaudio torrent-check ./publisher-rights.json
```

---

## macOS Privileged Helper Dry-Run

```sh
cargo build --bin bev-macos-helper
printf '%s' '{"schema_version":1,"plan_id":"drv-1","device_id":"disk4","device_node":"/dev/disk4","device_fingerprint":"abcdef1234567890","logical_sector_size":512,"challenge_text":"ERASE disk4","partitions":[{"order":1,"label":"DASHCAM","size_bytes":2000000000,"filesystem":"exfat","cluster_size_bytes":131072,"sectors_per_cluster":256}]}' \
  | ./target/debug/bev-macos-helper
```

## Tauri 2 Desktop

Use `make dev-web` for the independent PWA. Use `make dev` for Tauri or run the following commands manually.

```sh
cd desktop
npm install
npm run tauri dev
```

---

## Deep Links (PWA)

For debugging, screenshots, and QA, `web/index.html` supports query parameters:

- `?view=discover|library|playlists|downloads|usb|sync|tests|pack|settings` (aliases: `?tab=layout` → `usb`, `?tab=review` → `sync`)
- `?sample=1` — preloads the 5-track sample EV playlist
- `?tour=0|1` — skips or forces the First-Time Setup overlay
- `?theme=dark|light` — forces Carbon-Graphite Dark or Warm Alabaster Light theme

---

## Safety Invariants

- Internal, startup, backup, virtual, and ambiguous devices are always excluded.
- Source/backup paths residing on the target drive block erasure planning.
- `verify_geometry` never allows silent substitution of `exFAT` for `MUSIC`.
- Ordinary E-AC-3 5.1 streams never qualify as Atmos — explicit JOC / Dolby Atmos metadata is required.
- Garbage/corrupt files with `0` channels or `0 Hz` sample rate are flagged as `Corrupt`.
- Sync preserves unrelated files on the drive and performs no deletions in v1.
- Portable `bev-job.json` files reject path traversal, absolute paths, `DASHCAM` targets, and forbidden erase/credential fields.
- Keep `web/` dependency-free (zero-build static PWA) so `python3 -m http.server 8080 --directory web` works offline.

---

## CI & Release Process

Three GitHub Actions workflows live in `.github/workflows/`:

- **`ci.yml`** — Runs on pushes and pull requests to `main`: Rust workspace tests (with `ffmpeg`), `wasm32-unknown-unknown` check on `bev-rules`, Node syntax + headless Chrome CDP E2E (`tests/pwa_e2e.mjs`), and release compile checks on macOS and Windows.
- **`deploy-web.yml`** — Deploys the zero-build `web/` PWA to GitHub Pages whenever `web/**` changes on `main`. *(Note: GitHub Pages on private repos requires GitHub Pro/Team or making the repo public; alternatively, deploy `web/` to Cloudflare Pages.)*
- The manual `release.yml` workflow runs only in a private repository. It builds Windows x64 NSIS, macOS ARM64 DMG, Linux x64 AppImage and Debian installers, plus CLI archives, the web ZIP and SHA256SUMS.txt. Artifacts expire after 14 days. No GitHub release is created.

The app publisher is BEV Audio Contributors (`io.github.sanudatta11.bevaudio`), with `bev.sqlite`, `bev_*` browser storage keys, `bevaudio` executable, and `bev-job.json` format.

### Local testing

- Run `make build-cli`, `make build-ui` or `make build` for host binaries. Use `make test` for the Rust, TypeScript and PWA syntax checks. The media integration tests need FFmpeg on PATH.
- `make package` stages the host CLI, the macOS helper where applicable, ffprobe and 7-Zip. The CLI archive is unpacked and smoke-tested with an empty PATH for tool detection. `make release` runs tests before packaging. `make clean` removes generated output.
- The graphical interface and CLI share the default SQLite library. Use `bevaudio playlist save Trip --track ID1 --track ID2` to replace a queue and `bevaudio playlist delete Trip` to remove it. IDs come from `be6 --json library list`.
- Select a mounted volume from `be6 --json drives list`. Physical IDs are checked against the mounted root at preview and apply. Legacy logical IDs such as `usb-e2e` remain for local folder staging and do not identify hardware. To recover, preview again or reapply the same plan. Hash matches are journaled and conflicts require manual review.
- Windows uses Storage cmdlets and Configuration Manager removal. macOS uses diskutil. Linux needs lsblk, findmnt and UDisks2. No production formatter is enabled.
- Before distribution, validate clean offline installs and startup, bundled tool licensing, signing, notarization, helper authorization, protected-drive exclusions, 128 GB and 256 GB USB geometry, interrupted transfers, readback and safe eject on each host. Never use a disk containing needed data for destructive qualification.

## Contributing Workflow

1. Fork or branch from `main` using a descriptive branch name (e.g., `feat/playlist-drag-sort` or `fix/usb-cluster-label`).
2. Keep changes focused and preserve the safety invariants above.
3. If you change shared safety rules in `crates/bev-rules`, mirror the change in `web/app.js` and `tests/pwa_e2e.mjs`.
4. Run all three checks before opening a pull request:
   - `cargo test --offline`
   - `node --check web/app.js && node --check web/sw.js && node tests/pwa_e2e.mjs`
   - `cargo check --offline --target wasm32-unknown-unknown -p bev-rules`
5. For UI changes, verify both Dark and Light themes plus mobile (`390×844`) layout.
6. See [TASKS.md](../TASKS.md) for open roadmap items (code signing, Windows helper, live Apple Music API client, `wasm-pack` bindings, and parked vehicle hardware tests).
