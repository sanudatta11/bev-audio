# BEV Audio — Remaining Tasks Tracker

Generated to track full plan completion across [BE6-USB-Plan.md](./BE6-USB-Plan.md) and **Update 0.1**.

## Completed & Tested Offline
- [x] Shared portable rules crate (`crates/bev-rules`) — cluster math, filename sanitization, relative-path safety, `DASHCAM` block, layout preview, `bev-job.json` schema validation
- [x] Shared native core (`crates/bev-core`) — SQLite store, `fs2` per-device locking, drive planner & geometry verification, strict `ffprobe` E-AC-3 JOC Atmos classifier, 11-part pack checker/reconciler, library scan/search, M3U8/JSON playlists, secret-stripping export, compatibility test staging/recording, temp-copy + SHA-256 readback sync with zero-byte second run, `bevaudio job import`
- [x] Approved asset manifest validator (`bevaudio sources import`) & optional BitTorrent rights-record validator (`bevaudio torrent-check`)
- [x] Privileged disk-helper IPC contract (`crates/bev-core/src/helper.rs`)
- [x] `bevaudio` CLI (`crates/bev-cli`) with `--json`, `--db`, stable exit codes, and typed confirmation on `drive apply`
- [x] Zero-build installable PWA (`web/`) with `showDirectoryPicker` capability detection, `DASHCAM` block, SHA-256 readback verify, `bev-job.json` export, layout preview, 11-part check, and BE 6 test log
- [x] Tauri 2 desktop config scaffold (`desktop/package.json`, `desktop/src-tauri/tauri.conf.json`)
- [x] Full automated CLI E2E test suite (`crates/bev-cli/tests/e2e_cli.rs`) with real `ffmpeg`-generated media files
- [x] PWA static & parity verification script (`tests/pwa_e2e.mjs`)
- [x] `wasm32-unknown-unknown` target installed & `crates/bev-rules` verified compiling cleanly to WASM
- [x] macOS privileged helper binary (`crates/bev-macos-helper`) — stdin JSON validation, `disk0` refusal, dry-run default, `--execute` guarded until code-signed
- [x] Apple Music catalog playlist parser & `CredentialStore` abstraction (`crates/bev-core/src/catalog.rs`)
- [x] Tauri 2 React + TypeScript desktop UI & Rust command bridge scaffold (`desktop/`)

## Pending (Require Signing Certs, Windows Host, Online APIs, or Physical Hardware)
- [ ] Run `cd desktop && npm install` and compile/bundle Tauri 2 desktop app
- [ ] Install `wasm-pack` to emit JS bindings from `crates/bev-rules` into `web/`
- [ ] Code-sign & notarize macOS helper (Apple Developer ID) and Windows 11 UAC helper (EV cert + large-FAT32 formatter)
- [ ] Install `7z` and `mediainfo` locally to test real 11-part archive extraction and dual-tool inspection
- [ ] Wire live OS Keychain / Credential Manager & Apple Music API HTTP client + optional `librqbit` / WebRTC peer consent worker
- [ ] Test on physical 128 GB and 256 GB USB 3.0+ drives across macOS and Windows (Milestones B, E, F)
- [ ] Run parked BE 6 vehicle tests in front center console media port and record Atmos / dashcam results (Milestone A)
