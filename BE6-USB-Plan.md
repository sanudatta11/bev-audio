# BE 6 USB Music • Product and implementation plan

**Goal** Plug in a drive, choose music or paste a playlist, review which versions will play, and leave with a verified, safely ejected USB. The desktop app handles the full workflow without a terminal. The CLI exposes the same operations for repeat syncs.

**Scope** First release targets macOS on Apple silicon and Intel, plus Windows 11 x64. Both platforms ship the desktop UI and CLI with the same BE 6 Launch Edition workflows. No Gaana dependency. Source guide [MAHINDRA-BE6-AUDIO-GUIDE.md](/Users/soumyajit/Documents/mahindra-evs/MAHINDRA-BE6-AUDIO-GUIDE.md). Only that file was present in the folder. Its layout is a user-supplied preset awaiting vehicle testing.

## Guide preset • Dashcam + Music

Recommend a 256 GB USB 3.0+ drive for growth. A nominal 128 GB drive may fit the stated collection. Calculate actual allocated bytes rounded up per file to the cluster size, filesystem overhead, temporary copies and free space before committing.

| Order | Label | Size | Filesystem | Allocation unit |
| --- | --- | --- | --- | --- |
| 1 | DASHCAM | 2 GB default, selectable 1.5–2 GB | exFAT | 128 KiB |
| 2 | MUSIC | All remaining space | FAT32 | 32 KiB |

The guide leaves the partition table unspecified. Try MBR first on a disposable drive. Create aligned partitions and format each with explicit allocation units through the selected platform adapter. Derive sectors per cluster from the actual logical sector size. Read back filesystem geometry, labels, sizes and order. Block sync if the requested geometry cannot be produced. Never silently substitute exFAT for MUSIC. Only the initial erase touches both partitions. Future syncs target MUSIC exclusively.

**Car acceptance** Try the front center console media port specified by the guide. Test both partitions in the same connection, including actual recording, persistence and retrieval through the vehicle's supported controls. Do not assume the dashcam writes to this port or accepts 2 GB. If the car asks to reformat, stop and check which volumes would be erased. If either function fails, offer a music-only drive and keep recording storage separate.

## Pack import • 11 parts

1. Choose a local folder, an authorized connected library folder or an already extracted collection. The guide has no download URLs, checksums or per-song inventory. Show “Connect source” until files are available. Never infer URLs from filenames.
2. Show eleven status rows for BE6_Audio.7z.001 through BE6_Audio.7z.011. Expect approximately 10 GB each for 001–010 and 9.4 GB for 011. Resume interrupted transfers from the connected library on the local computer. Keep all parts together. They exceed the FAT32 single-file limit.
3. Check free space before transfer. Budget roughly 219 GB plus overhead for both archive and extracted collection. Aim for 240 GB free if starting from scratch. Allow external staging away from the target. Compare supplied hashes when available, then test the complete archive starting at .001. An archive integrity test alone cannot authenticate its source.
4. Extract once from .001 into a fresh staging directory. Reject escaping paths, links and excessive expanded sizes. Preserve source files and embedded metadata. Any missing or corrupt part blocks extraction. Retry only identified failures.
5. Reconcile expected counts with the scan. The guide reports 3,235 tracks and about 109.4 GB. Treat rounded sizes as estimates. Show discrepancies and isolate unreadable items. Preserve these two top-level directories on MUSIC without an extra enclosing folder.

| Destination | Expected | Verification |
| --- | --- | --- |
| MUSIC/AM-Atmos/ | 1,009 tracks, ~25.4 GB | M4A with E-AC-3 JOC, nominal 768 kbps |
| MUSIC/AM-Lossless/ | 2,226 tracks, ~83.9 GB | FLAC, 16 or 24 bit, up to 96 kHz |

Index actual tags for genre and artist browsing. Use the guide's six genre groups as optional filters. Its percentage estimates cannot identify individual songs. Additional authorized Atmos files join AM-Atmos after inspection. Retain both original versions when importing the complete pack. Apply quality preferences to custom selections.

## 1. Validate playback before bulk import

Use a spare, already readable drive first. Record car software version, media USB port, disk layout and filesystem. Test while parked at low volume. Use short, clearly numbered audio files.

| Test | What it establishes |
| --- | --- |
| 01 • Known-good stereo MP3 | Drive recognition, indexing and ordinary playback |
| 02 • Stereo AAC in MP4 | Whether the audio-only container is indexed |
| 03 • E-AC-3 JOC in M4A at 768 kbps as specified | Whether the player lists, plays and explicitly identifies Atmos |
| 03b • FLAC at 16/44.1 and 24/96 | Which lossless formats work reliably |
| 04 • Matching non-Atmos surround control, if available | Whether the player distinguishes ordinary surround from Atmos |
| 05 • Numbered folder and relative M3U8 | Ordering, playlist support and behaviour after reconnect |

Source non-musical test signals from [Dolby automotive test content](https://professionalsupport.dolby.com/s/article/App-Development-for-Automotive-Test-Content) where download and testing are permitted. Keep test-only material separate from music. Never bundle restricted vectors. Use user-supplied controls when needed.

Record **missing / visible / playable / Atmos indicated** separately. If a track plays without reliable decoder evidence, mark Atmos unconfirmed. A sound effect, speaker count or always-on Atmos setting is insufficient. Retest one variable at a time. Save results by vehicle and firmware. If USB only plays stereo, keep the Atmos originals on the local computer and sync compatible stereo copies. Offer an explicit experimental mode for unverified formats.

## 2. Self-service desktop experience

1. **Drive** shows external USB devices with model, size, label, current partitions and free space. Default to “Use existing volume”. Offer “Prepare drive” separately with before and after diagrams, data-loss warning and backup option.
2. **Library** scans selected folders, connected cloud libraries and approved download manifests. Show artwork, title, artist, edition, duration, file format and separate badges for catalog availability, actual file and car support. Filters include Atmos files, stereo, needs source and untested.
3. **Playlists** accepts a shared Apple Music playlist URL, local M3U8 or portable JSON. Search by title, artist or album. Select individual tracks or all. Save rules such as “Hindi + Atmos + added this month” where metadata exists. Refresh on demand or on drive connection. Show additions, removals and upgrades before applying.
4. **Review** shows space required, unchanged files, duplicates, stereo substitutions, missing tracks and reasons. Let the user choose Atmos preferred, Atmos only or stereo. Keep unresolved entries visible with “Locate file” and “Open provider”.
5. **Sync** stages media locally, verifies each copy, reports failures with retry actions and offers safe eject. A return visit opens directly on the change list. Never format, delete or replace files on connection.

## 3. USB preparation and recovery

- Offer the guide preset and a separate music-only diagnostic profile. For FAT32 reject individual files of 4 GiB or larger. Never split a music file silently.
- Use a platform-specific disk adapter on macOS and Windows. Exclude internal, startup, backup, virtual and ambiguous devices. Display every affected volume, including hidden ones. Block erasure when source or backup resides on the target.
- Require an explicit whole-drive erase action, typed device challenge and OS authorization where needed. Bind the preview to live device identity, capacity, topology and connection session. Recheck immediately before writing. Refuse stale plans, unplug events or a changed target. Never rely on disk number alone.
- Validate the new map, mount, write/read a small test file and check free space. Formatting cannot be undone. If interrupted, stop, rescan and give recovery instructions without retrying an erase.

## 4. Music acquisition and matching

| Source | Behaviour |
| --- | --- |
| User folders or authorized connected library | Index, inspect and copy accessible standalone files |
| Approved test files or explicitly licensed file downloads | Queue permitted assets with provenance, expected size, checksum when available and intended use |
| Apple Music catalog and public playlists | Resolve IDs, track order and song-level audio variants for India. Show availability separately from file access |
| Subscription-only item | Keep the provider link and seek an accessible matching file. Never extract offline caches |

For each referenced file record source, permission, original name, expected codec, destination, integrity and status. Flag missing or inaccessible items individually. Download into temporary files with retry, bounded concurrency, size limits and validated HTTPS redirects. Reject HTML, corrupt audio and unexpected content. Keep credentials in the OS credential store and out of shared manifests.

**Matching order** Prefer exact recording IDs such as ISRC with edition and duration checks. Otherwise compare normalized artist, title, version and duration. Ask for review when multiple versions match. Never silently substitute live, remix, explicit or clean editions.

**Selection order** Choose a verified, compatible Atmos file first. Otherwise choose the best tested stereo file, preferring lossless FLAC over AAC or MP3, for the same recording. If allowed, create a stereo derivative from an accessible source only when needed. Preserve originals. If neither exists, report a missing source. With Atmos only, skip stereo. An unknown vehicle profile triggers a test prompt.

Inspect with MediaInfo and ffprobe. Require explicit Atmos metadata such as E-AC-3 JOC. Ordinary E-AC-3, 5.1, a filename or an album badge alone cannot qualify. Mark uncertain results for review. Never transcode an Atmos master during Atmos sync.

Share playlist metadata as JSON with ordered IDs, editions, preferred format and optional public catalog links. Exclude audio, private file paths, signed URLs and credentials. Recipients resolve against their own libraries. Snapshot shared lists for offline use. A failed refresh must preserve the last good snapshot.

### 4.1 Optional BitTorrent downloads after search or playlist import

1. **Find recordings.** Search for an artist or song, import a playlist or refresh a saved search. Resolve each recording against the local library and connected sources first. If enabled, query approved publisher feeds for missing tracks or preferred Atmos upgrades. Keep playlist membership and account identifiers local.
2. **Check permission.** Accept only public-domain recordings or releases whose rights holder explicitly permits BitTorrent distribution, including peer uploads. Require a trusted publisher record that binds the release, rights statement, torrent info hash and permitted files. Reject unverified torrents, expired permissions and ambiguous matches. Subscription access and playlist membership confer no redistribution rights.
3. **Review and download.** Show publisher, license link, recording edition, claimed format, size and peer availability. Explain that peers can see the network address and that the client may upload pieces during transfer. Default off. Allow opt-in per trusted feed for automatic queueing after selection or playlist refresh. Support bandwidth caps, pause, resume and cancellation. Stop sharing on completion by default.
4. **Verify locally.** Isolate the unprivileged torrent worker from credentials, elevated tools and USB devices. Accept only approved audio payloads within a bounded staging directory. Reject links, escaping paths, executables and mixed-rights bundles. Verify piece integrity and publisher digests, then inspect the actual codec and recording. Only verified files enter the library.
5. **Handle unavailable tracks.** Show “No approved source”, “No peers” or “Format mismatch” as appropriate. Apply the selected fallback policy or leave the item pending. Never silently downgrade Atmos-only selections. Deduplicate active downloads across playlists.

## 5. Technology stack and architecture

Both interfaces call the same Rust library on the local computer. A user can preview a sync in the desktop app and run it from the CLI using its saved plan ID. The app needs no local web server or hosted backend. Browsing indexed files, preparing a drive and syncing local music work offline.

### 5.1 Proposed technology stack

| Component | Technology | Responsibility |
| --- | --- | --- |
| Desktop app | Tauri 2, React, TypeScript | Drive wizard, searchable library, playlist editor and progress. Typed Tauri commands send requests to Rust. Events carry job updates back to the UI. |
| CLI | Rust, clap, serde_json | Expose the same operations with interactive prompts, stable exit codes and JSON output. |
| Shared core | Rust workspace, Tokio, Serde | Validate requests, resolve recordings, build versioned plans and coordinate cancellable jobs. |
| Catalog and connected libraries | Apple Music API, reqwest, macOS Keychain or Windows Credential Manager | Resolve playlist metadata and audio variants. Separate connectors retrieve authorized files. Store credentials in the OS credential store. |
| Optional BitTorrent | Isolated Rust worker, librqbit candidate subject to licensing and platform tests | Resolve approved publisher releases, enforce transfer limits and stage verified content. |
| Archive and media inspection | 7-Zip, MediaInfo, ffprobe | Test split archives, extract to local staging and inspect codec metadata. Review redistribution licenses before packaging these tools. |
| Local state | SQLite via rusqlite, Application Support or Windows LocalAppData | Store profiles, recordings, playlists, plans, checksums and job checkpoints. Keep large media files in a user-selected staging folder. |
| Drive management | macOS Disk Arbitration and diskutil, Windows Storage Management API | Detect device changes, partition the selected disk and format volumes with explicit allocation units. Verify the resulting geometry. |
| File sync | Rust filesystem APIs, SHA-256 via sha2 | Compare manifests, copy changed files, verify readback and resume interrupted work. |
| Verification | cargo test, Vitest, React Testing Library, disposable USB fixtures | Test matching and safety rules, UI states and real device behaviour. |

### 5.2 Architecture diagram

```mermaid
flowchart TD
    UI["Desktop app · Tauri and React"] --> Core["Shared Rust core"]
    CLI["CLI · clap"] --> Core
    Core --> DB[("SQLite · library and job history")]
    Core --> Media["Library and playlist service"]
    Core --> Sync["Sync planner and copy worker"]
    Core --> Drive["Drive manager"]
    Media --> Catalog["Apple Music metadata"]
    Media --> Import["Local files and authorized libraries"]
    Media --> Rights["Approved publisher and rights check"]
    Rights --> Torrent["Optional BitTorrent worker"]
    Torrent --> Inspect
    Import --> Inspect["7-Zip, MediaInfo and ffprobe"]
    Inspect --> Stage["Verified local files"]
    Stage --> Sync
    Sync -->|"Copy and verify"| Music["MUSIC volume"]
    Drive -->|"Confirmed erase on macOS"| Mac["macOS authorized helper"]
    Drive -->|"Confirmed erase on Windows"| Win["Windows UAC helper"]
    Mac --> Disk["Selected USB drive"]
    Win --> Disk
    Disk --> Cam["DASHCAM volume"]
    Disk --> Music
```

### 5.3 How the components work together

**Import and match.** The library service combines catalog metadata with inspected file records in SQLite. For example, if a playlist lists Atmos but only a local FLAC is available, the review screen shows the FLAC fallback before copying. The copy worker accepts verified file paths only.

**Prepare the drive.** The drive manager previews the layout without elevation. Only a confirmed erase request can invoke the privileged helper. The helper accepts a device identity and validated layout, rechecks the physical target and refuses arbitrary shell commands. It has no role in downloads, archive extraction or routine sync.

**Coordinate the CLI and desktop app.** Both interfaces store plans in the same database and acquire the same per-device operating system lock before writing. If one interface is busy, the other displays job status. Recheck the mounted volume, source hashes and available space before applying a saved plan. Invalidate the plan after repartitioning or a device change.

**Recover from interruption.** Record each verified copy in SQLite. After reconnecting, identify the drive again, reconcile the journal with files on MUSIC and preview the remaining work. Never resume a format automatically.

### 5.4 Platform adapters and portability

| Function | macOS | Windows 11 |
| --- | --- | --- |
| Discover and monitor | Disk Arbitration and diskutil property lists | Storage Management disk, partition and volume objects, plus device notifications |
| Confirm and prepare | Signed helper with OS authorization, diskutil and newfs_exfat / newfs_msdos | Signed UAC-elevated helper with Storage Management APIs and tested large-volume FAT32 support |
| Safe removal | Flush and eject the whole physical device | Flush, release handles and request device ejection. Report busy volumes |
| Distribution | Signed and notarized DMG, universal or separate Intel and Apple silicon builds | Signed x64 installer with WebView2 prerequisite check and CLI PATH option |

Implement a shared Rust DriveBackend interface for discovery, capability checks, planning, preparation, verification and eject. Keep all media processing unprivileged. Bundle matching archive and media tools for each platform. Run the same UI and CLI contract tests on native CI runners.

**Large FAT32 volumes.** Before enabling erase, verify formatter support for the requested size and 32 KiB clusters on that OS build. Qualify a bundled large-volume FAT32 formatter on Windows for configurations where native formatting cannot satisfy the preset. If no qualified formatter is available, block preparation before changing the disk. Release requires successful 128 GB and 256 GB physical-drive tests on both platforms.

**Move a drive between computers.** Identify volumes by verified device and partition properties. Never rely on a drive letter or mount path. Rescan MUSIC and rebuild the local index from relative paths and hashes on first connection to a new computer. Keep plans, secrets and job journals machine-local. Never resume another computer's erase request. Use UTF-8 playlists, portable relative paths, Unicode normalization and case-insensitive collision checks. Escape Windows reserved names and trailing dots or spaces. Preserve unrelated files and ignore OS metadata.

**Windows API references** • [Disk](https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-disk) · [Volume](https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-volume)

### 5.5 CLI workflow

Proposed CLI, with illustrative IDs only

```sh
be6 drives list --json
be6 drive plan --device USB_ID --profile be6-dual
be6 drive apply --plan PLAN_ID
be6 tests stage --device USB_ID
be6 pack check "./BE6_Audio"
be6 pack import "./BE6_Audio" --stage "./Music/BE6"
be6 library scan "./Music"
be6 sources import ./approved-assets.json
be6 search "artist or track" --sources local,catalog,approved-torrents
be6 playlist import "$PLAYLIST_URL" --name RoadTrip
be6 downloads plan RoadTrip --source approved-torrents --prefer atmos --fallback stereo
be6 downloads apply --plan DOWNLOAD_ID
be6 sync plan RoadTrip --device USB_ID --prefer atmos --fallback stereo
be6 sync apply --plan SYNC_ID
be6 verify --device USB_ID
be6 eject --device USB_ID
```

Drive apply requires interactive confirmation even from the CLI. Sync plans cannot invoke disk preparation. Use stable machine-readable errors and equivalent UI remedies.

**Copy strategy** For custom playlists only, use numbered folders under an opt-in Playlists directory until playlist support is proven. Where relative playlists work, store one file per content hash and reference it across lists. Sanitize filenames, handle case collisions and reject path traversal or symlink escapes. Check peak space before copying. Write temporary files, flush, verify SHA-256 by reading back, then rename and journal completion. Resume only on the same verified device. Preserve unrelated files. Keep deletion out of the first release.

## 6. Delivery order and acceptance

| Milestone | Release check |
| --- | --- |
| A • Inputs and compatibility | Connect the archive source and validate all 11 parts. Run the parked test and record the actual USB results |
| B • Drive wizard and CLI | Verify both allocation units. Simulated disks cover wrong target, reconnect, authorization denial and interruption. Validate on a disposable USB |
| C • Library and sync | Mixed stereo, Atmos, corrupt and duplicate fixtures classify correctly. A second sync writes zero unchanged bytes. Unplug and resume passes |
| D • Search and sharing | A mixed playlist preserves order, flags mismatches and shows each fallback reason. Export and reimport leak no secrets |
| E • Desktop release | Fresh macOS and Windows installations complete without a terminal. Test both CLI binaries as well. Verify signed packaging, offline use, safe eject and playback after reconnect |
| F • Cross-platform handoff | Prepare on each OS, sync on the other and reconnect to the first. Confirm zero duplicate copies, intact DASHCAM, Unicode filenames and correct handling of changed drive letters |
| G • Optional BitTorrent | On each OS test search and playlist import with a permitted fixture, missing peers, interrupted transfers, mismatched hashes, invalid rights and attempted path traversal. No peer connection before approval |

**First useful build** Deliver A–C in both interfaces. This provides a working offline USB manager independently of music-service developer credentials. Add online discovery and dynamic playlists in D. Complete cross-platform handoff checks before shipping E. Ship G as an optional feature after its own acceptance checks.

### References

- [Mahindra in-car entertainment](https://www.mahindraelectricsuv.com/blogs/mahindra-esuvs-dolby-entertainment.html) documents integrated Atmos experiences. USB playback remains a hardware test.
- [Dolby automotive test content](https://professionalsupport.dolby.com/s/article/App-Development-for-Automotive-Test-Content) provides test guidance.
- [Apple Music song attributes](https://developer.apple.com/documentation/applemusicapi/songs/attributes-data.dictionary) describe catalog audio variants.

---

## Update 0.1 — Website and installable PWA

**Goal** Open the website on macOS or Windows, build a playlist and copy it to an already formatted MUSIC folder without installing software where the browser permits. Offer installation as a PWA for repeat use. For operations requiring OS access, hand the reviewed job to the desktop app or CLI. Installing the PWA alone does not grant disk privileges.

### What works in each mode

| Workflow | Website or installed PWA | Desktop or CLI handoff |
| --- | --- | --- |
| Search, select and share | Browse local files, search configured catalogs, paste playlist links, refresh smart lists and export JSON or M3U8. Cache snapshots for offline use. | Resolve providers that require native credentials. Refresh unattended jobs. |
| Match audio quality | Apply the same Atmos, lossless and stereo preferences. Inspect selected files in a worker. Mark inconclusive results unknown. | Confirm ambiguous formats with native MediaInfo and ffprobe. |
| Acquire music | Stream authorized downloads where the provider permits browser access. For optional approved torrents, require WebRTC peers, permission checks and opt-in before connecting. | Handle ordinary BitTorrent peers, long transfers and retries under the same source rules. |
| Import the 11-part archive | Check selected filenames, sequence and sizes. Accept already extracted AM-Atmos and AM-Lossless folders. | Test and extract the roughly 109 GB collection locally. Avoid staging the archive in browser storage. |
| Prepare USB | Preview the DASHCAM and MUSIC layout from supplied capacity. Explain which data would be erased. | Discover, repartition, format and verify the actual device after fresh native confirmation. |
| Sync and verify | Where directory writes are supported, select a dedicated music folder on MUSIC, preview changes, stream files and compare readback hashes. Otherwise export a job or download individual files. | Sync the exact root-level guide layout, check free space, lock the device, resume large jobs and safely eject. |
| Test in the BE 6 | Record playback, Atmos indication and dashcam results by firmware. Export the profile. | Prepare the test drive. Playback still requires the car. |

### Architecture and technology

Reuse the React and TypeScript screens with Vite, a web app manifest and a service worker. Serve static assets over HTTPS. Extract portable matching, naming and planning rules from be6-core into a Rust crate compiled for native targets and WebAssembly. Keep SQLite, OS commands and filesystem discovery native. Use IndexedDB for browser metadata and checkpoints, plus Web Workers for incremental hashing and media probes.

```mermaid
flowchart TD
    Web["Website or installed PWA"] --> Rules["Shared planning rules · WASM"]
    Rules --> Review["Review tracks and destination"]
    Review -->|"Folder access granted"| Copy["Browser copy and readback"]
    Copy --> Folder["Selected music folder"]
    Review -->|"Native operation required"| Job["Portable JSON job"]
    Job --> App["Desktop app or be6 CLI"]
    App --> Core["Native be6-core"]
    Core --> Sync["Archive, transfer and sync"]
    Core -->|"Local confirmation"| Drive["macOS or Windows drive helper"]
```

**Browser permissions.** Target desktop Chrome and Edge for direct folder sync. Detect capabilities at runtime, including in Safari and Firefox. Request write access only after a user gesture. If the root is restricted, offer a dedicated subfolder or native handoff. Never infer the physical drive from a folder name. Reject known DASHCAM destinations. Leave existing files untouched on conflicts. Handle revoked access, removal and insufficient space without reporting success.

**Portable handoff.** Export a versioned be6-job.json containing recording IDs, relative destinations, expected hashes where known, quality preferences and a requested profile. Exclude credentials, absolute paths, executable instructions and erase authorization. The proposed command `be6 job import ./be6-job.json` and desktop import both validate the schema, reject path traversal, rematch local files and regenerate a preview. The user selects the physical drive locally. Import never executes a job. Return a portable results report for the PWA to display. No background localhost server is required.

**Offline use and privacy.** Cache the app shell and permitted metadata only. Keep local audio on the device. Never ship provider signing keys to browsers. Use browser-safe authorization where available, otherwise offer native authentication or an optional token service. Keep long browser jobs in the foreground. After reopening, request access again if needed and verify completed files before resuming.

### Delivery and acceptance

1. Ship responsive search, playlist import, quality review and portable jobs. Verify identical results from native and WASM planners on mixed-format fixtures.
2. Add direct folder sync, offline reopening and recovery. Test with disposable drives on macOS and Windows, including skipped duplicates, unplugging, low space and cancelled permissions.
3. Exercise the fallback in browsers without folder writes. Import a job on the other OS, verify the report and confirm that malformed jobs cannot write files or trigger formatting.
4. Test approved WebRTC transfers separately. Show a clear handoff when no compatible peer is available. Confirm the browser never starts a transfer without consent.

**Browser references** • [Directory access and permissions](https://developer.mozilla.org/en-US/docs/Web/API/Window/showDirectoryPicker) · [WebTorrent browser compatibility](https://webtorrent.io/faq)
