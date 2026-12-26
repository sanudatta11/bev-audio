# Mahindra BE 6 USB Music

A safe, cross-platform toolset for preparing, inspecting, syncing, and verifying USB drives for the **Mahindra BE 6** (16-speaker Harman Kardon / AdrenoX) — built from [BE6-USB-Plan.md](./BE6-USB-Plan.md) (including **Update 0.1**) and [MAHINDRA-BE6-AUDIO-GUIDE.md](./MAHINDRA-BE6-AUDIO-GUIDE.md).

> **Note:** No Gaana dependency. Destructive disk formatting is strictly guarded behind preview, live device-fingerprint validation, typed confirmation, and a separate privileged helper boundary.

---

## Repository Layout

| Path | Description |
| --- | --- |
| `crates/be6-rules` | Pure Rust portable rules crate (cluster math, filename sanitization, path safety, `DASHCAM` block, layout preview, `be6-job.json` schema validation). Compiles to native and `wasm32-unknown-unknown`. |
| `crates/be6-core` | Shared native core: SQLite state (`rusqlite`), `fs2` per-device locking, drive planner & geometry verifier, `ffprobe` strict E-AC-3 JOC Atmos classifier, 11-part pack checker/reconciler, library scan/search, M3U8/JSON playlists, Apple Music catalog JSON parser & `CredentialStore`, approved asset & BitTorrent rights validators, temp-copy + SHA-256 readback sync, and vehicle test log. |
| `crates/be6-cli` | `be6` CLI exposing all workflows with `--json`, `--db`, stable exit codes, and interactive confirmation on `drive apply`. |
| `crates/be6-macos-helper` | Validated privileged macOS disk-helper binary (reads `HelperFormatRequest` JSON on stdin, refuses `disk0`/unsafe targets, dry-run by default, `--execute` guarded until code-signed). |
| `web/` | Zero-build installable PWA (Update 0.1): capability detection, direct folder sync via File System Access API (Chrome/Edge), `be6-job.json` export fallback (Safari/Firefox), layout preview, 11-part filename checker, and BE 6 vehicle test log. |
| `desktop/` | Tauri 2 + React + TypeScript desktop app scaffold wired to `be6-core`. |
| `tests/pwa_e2e.mjs` | Static & parity E2E verification script for the PWA. |
| `TASKS.md` | Tracker for completed offline items and remaining external/hardware items. |

---

## Prerequisites

- **Rust** (`cargo`, `rustc`) — tested with Rust 1.99
- **FFmpeg / ffprobe** — required for real media inspection and the CLI E2E test suite
- **Node.js** — required for `tests/pwa_e2e.mjs` and the `desktop/` frontend
- **Optional:** `7z` / `7zz` (for extracting the 11-part `BE6_Audio.7z.001`–`.011` archive), `mediainfo`, `wasm-pack`

Check what's detected locally:

```sh
cargo build --bin be6
./target/debug/be6 tools
```

---

## Working Steps

### 1. Run All Tests (Unit, Core Integration, Real-Media CLI E2E, PWA)

```sh
# Rust workspace tests (includes real ffmpeg-generated media fixtures)
cargo test

# PWA manifest, service worker, HTML, and JS/Rust rule parity checks
node tests/pwa_e2e.mjs

# Verify portable rules compile for WebAssembly
rustup target add wasm32-unknown-unknown
cargo check --target wasm32-unknown-unknown -p be6-rules
```

### 2. Inspect Drives & Preview a Partition Plan

Default guide preset (`be6-dual`):
- **Partition 1 (`DASHCAM`)**: 2 GB (1.5–2.0 GB selectable), **exFAT**, 128 KiB clusters
- **Partition 2 (`MUSIC`)**: Remaining space, **FAT32**, 32 KiB clusters

```sh
# List connected external physical USB drives
./target/debug/be6 drives list

# Generate a non-destructive preview plan (never formats on preview)
./target/debug/be6 drive plan --device disk4 --profile be6-dual

# Apply a saved plan (requires exact typed confirmation challenge)
./target/debug/be6 drive apply --plan <PLAN_ID>
```

> Destructive macOS/Windows erase requires a code-signed privileged helper (`be6-macos-helper` on macOS or UAC Storage Management helper on Windows 11).

### 3. Stage & Record BE 6 Playback Tests (Before Bulk Import)

```sh
# Stage checklist and relative M3U8 layout (no restricted Dolby vectors bundled)
./target/debug/be6 tests stage --target /Volumes/MUSIC

# Record observed vehicle results by firmware version
./target/debug/be6 tests record \
  --vehicle "BE 6 Launch Edition" \
  --firmware "AdrenoX-1.0" \
  --port "front-center-console" \
  --fs "fat32" \
  --code "03" \
  --status atmos-indicated

# View recorded results
./target/debug/be6 tests list
```

### 4. Check & Import the 11-Part Audio Pack

```sh
# Check BE6_Audio.7z.001 through .011 presence and sizes
./target/debug/be6 pack check ./BE6_Audio

# Test archive integrity and extract to a fresh staging directory (requires 7z)
./target/debug/be6 pack import ./BE6_Audio --stage ./Music/BE6

# Reconcile AM-Atmos (1,009 expected) and AM-Lossless (2,226 expected)
./target/debug/be6 pack reconcile ./Music/BE6
```

### 5. Scan Library, Manage Playlists, Sync & Verify

```sh
# Scan local audio folder with ffprobe (strict E-AC-3 JOC Atmos detection)
./target/debug/be6 library scan ./Music/BE6

# Search indexed tracks
./target/debug/be6 search "Midnight"

# Import an M3U8 or portable JSON playlist
./target/debug/be6 playlist import ./RoadTrip.m3u8 --name RoadTrip

# Export a portable playlist JSON (strips audio, private paths, and query tokens)
./target/debug/be6 playlist export RoadTrip --out ./RoadTrip.portable.json

# Plan and apply sync (temp-copy -> sync_all -> SHA-256 readback -> atomic rename)
./target/debug/be6 sync plan --playlist RoadTrip --device usb-1 --target /Volumes/MUSIC --prefer atmos
./target/debug/be6 sync apply --plan <SYNC_PLAN_ID>

# Re-running sync writes ZERO unchanged bytes
./target/debug/be6 sync plan --playlist RoadTrip --device usb-1 --target /Volumes/MUSIC --prefer atmos

# Verify journaled files by SHA-256 readback and safely eject
./target/debug/be6 verify --device usb-1 --target /Volumes/MUSIC
./target/debug/be6 eject --device disk4
```

### 6. Validate Approved Sources & Optional BitTorrent Rights Records

```sh
# Validate an approved-assets.json manifest (HTTPS-only, safe paths, explicit permission)
./target/debug/be6 sources import ./approved-assets.json

# Offline rights validation before any BitTorrent peer connection (never connects)
./target/debug/be6 torrent-check ./publisher-rights.json
```

### 7. Use the Installable PWA (`web/`)

Serve `web/` over localhost or HTTPS (required for Service Worker and File System Access API):

```sh
python3 -m http.server 8080 --directory web
```

Open `http://localhost:8080`:
- **Desktop Chrome / Edge**: Select a dedicated music folder on `MUSIC` for direct copy with `DASHCAM` rejection, conflict skipping, and Web Crypto SHA-256 readback verification.
- **Safari / Firefox (or native handoff)**: Export a portable `be6-job.json` and validate/preview it locally without executing or formatting:

```sh
./target/debug/be6 job import ./be6-job.json --out-report ./report.json
```

### 8. macOS Privileged Helper Dry-Run Check

```sh
cargo build --bin be6-macos-helper
printf '%s' '{"schema_version":1,"plan_id":"drv-1","device_id":"disk4","device_node":"/dev/disk4","device_fingerprint":"abcdef1234567890","logical_sector_size":512,"challenge_text":"ERASE disk4","partitions":[{"order":1,"label":"DASHCAM","size_bytes":2000000000,"filesystem":"exfat","cluster_size_bytes":131072,"sectors_per_cluster":256}]}' \
  | ./target/debug/be6-macos-helper
```

### 9. Tauri 2 Desktop App Scaffold (`desktop/`)

```sh
cd desktop
npm install
npm run tauri dev
```

---

## UI Flows & First-Run Tutorial

Both the **installable PWA** (`web/`) and the **Tauri 2 desktop app** (`desktop/`) guide new users through the complete BE 6 workflow with zero guesswork:

```mermaid
flowchart LR
    Tour["First-Run Tutorial\n(auto on launch, ? Tutorial to replay)"] --> S1["1. Drive\n& Layout Diagram"]
    S1 --> S2["2. Pack / Library\n(11 parts & codecs)"]
    S2 --> S3["3. Playlist\n(Import or Sample)"]
    S3 --> S4["4. Review\n(Metrics & Safety Gate)"]
    S4 --> S5["5. Sync / Handoff\n(Direct copy or be6-job.json)"]
    S5 --> Tests["BE 6 Vehicle Tests\n(01–05 Matrix)"]
```

- **Automatic First-Run Tour**: Opens automatically on a fresh launch explaining what each screen does and switching tabs behind the modal as you step through (`Back` / `Next` / `Skip` / `Escape` to dismiss).
- **Replay Anytime**: Click **`? Tutorial`** in the top header, or reset the browser flag with `localStorage.removeItem("be6_onboarding_seen_v1")` (desktop: `be6_desktop_onboarding_seen_v1`).
- **Deep Links (PWA)**: Open specific screens directly using `?tab=layout|pack|playlist|review|sync|tests`, `&sample=1`, or `&tour=0|1`.
- **5-Step Numbered Workflow Stepper**:
  1. **Drive** — Visual before/after partition diagram (`DASHCAM` 1.5–2.0 GB exFAT 128 KiB + `MUSIC` remaining FAT32 32 KiB). Preview only in browser; formatting requires confirmation in the desktop app or CLI.
  2. **Pack / Library** — Check `BE6_Audio.7z.001`–`.011` completeness and sizes (or scan local folders natively with `ffprobe`).
  3. **Playlist** — Import `.m3u8` / portable `.json`, pick your quality policy (`atmos-preferred` / `atmos-only` / `stereo`), or click **Load Sample BE 6 Playlist** to try the flow immediately.
  4. **Review** — Inspect queued track count, policy, blocked unsafe `DASHCAM` paths, conflict preservation, and `32 KiB` cluster-aligned estimate before writing anything.
  5. **Sync** — Direct folder copy with SHA-256 readback on desktop Chrome/Edge, or export `be6-job.json` for `be6 job import` on Safari/Firefox.
  - **BE 6 Tests** — Record parked front center console playback results (`missing` / `visible` / `playable` / `atmos-indicated`) by firmware version.

### Screenshots

#### First-Run Guided Tutorial (opens automatically on new launch)
![First-run guided tutorial modal](docs/screenshots/01-first-run-tutorial.png)

#### Step 1 — Drive & Dual-Partition Layout Preview
![Drive and dual-partition layout preview](docs/screenshots/02-drive-layout.png)

#### Step 3 — Playlist & Quality Policy (with Sample Playlist)
![Playlist and quality policy with sample tracks](docs/screenshots/03-playlist-sample.png)

#### Step 4 — Review Changes & Safety Gate
![Review changes and safety checklist](docs/screenshots/04-review-gate.png)

#### Step 5 — Sync or Portable `be6-job.json` Handoff
![Sync and portable job handoff](docs/screenshots/05-sync-handoff.png)

---

## Safety Guarantees

- Internal, startup, backup, virtual, and ambiguous devices are always excluded.
- Source/backup paths residing on the target drive block erasure planning.
- `verify_geometry` never allows silent substitution of `exFAT` for `MUSIC`.
- Ordinary E-AC-3 5.1 streams never qualify as Atmos — explicit JOC / Dolby Atmos metadata is required.
- Garbage/corrupt files with `0` channels or `0 Hz` sample rate are flagged as `Corrupt`.
- Sync preserves unrelated files on the drive and performs no deletions in v1.
- Portable `be6-job.json` files reject path traversal, absolute paths, `DASHCAM` targets, and forbidden erase/credential fields.

---

## Status

See [TASKS.md](./TASKS.md) for the live breakdown of completed offline implementation vs. pending items requiring signing certificates, a Windows 11 host, live Apple Music credentials, `7z`/`mediainfo`, or physical USB + BE 6 vehicle testing.
