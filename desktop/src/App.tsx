import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

type Tab = "drive" | "library" | "playlists" | "review" | "sync" | "tests";

interface ToolStatus {
  ffprobe: boolean;
  mediainfo: boolean;
  seven_zip: boolean;
  diskutil: boolean;
}

interface DriveInfo {
  id: string;
  model: string;
  total_bytes: number;
  is_external: boolean;
}

const ONBOARDING_KEY = "be6_desktop_onboarding_seen_v1";

const TOUR_STEPS: { tab: Tab; title: string; body: string }[] = [
  {
    tab: "drive",
    title: "Welcome to BE 6 USB Music",
    body: "This quick tour explains what each step does. Your audio stays local, and nothing is ever formatted without preview and typed confirmation.",
  },
  {
    tab: "drive",
    title: "1. Drive & Layout",
    body: "Select an external USB drive. Default is 'Use existing volume'. Preview the DASHCAM (exFAT, 128 KiB) + MUSIC (FAT32, 32 KiB) layout before preparing.",
  },
  {
    tab: "library",
    title: "2. Library & 11-Part Pack",
    body: "Scan local folders or check BE6_Audio.7z.001–.011. Strict ffprobe inspection confirms E-AC-3 JOC Atmos vs lossless FLAC vs stereo.",
  },
  {
    tab: "playlists",
    title: "3. Playlists & Quality Policy",
    body: "Import M3U8, portable JSON, or PWA be6-job.json handoff files and choose Atmos preferred, Atmos only, or Stereo.",
  },
  {
    tab: "review",
    title: "4. Review Before Writing",
    body: "Check cluster-aligned space required, skipped unchanged files, stereo substitutions, and missing tracks before syncing.",
  },
  {
    tab: "sync",
    title: "5. Sync & Vehicle Tests",
    body: "Files are copied to a temp file, flushed, verified with SHA-256 readback, renamed atomically, and safely ejected. Log parked BE 6 results under Tests.",
  },
];

const STEP_META: { id: Tab; num: string; label: string }[] = [
  { id: "drive", num: "1", label: "Drive" },
  { id: "library", num: "2", label: "Library" },
  { id: "playlists", num: "3", label: "Playlists" },
  { id: "review", num: "4", label: "Review" },
  { id: "sync", num: "5", label: "Sync" },
  { id: "tests", num: "✓", label: "Tests" },
];

const WHAT_TEXT: Record<Tab, string> = {
  drive: "Choose an external USB drive or preview the DASHCAM + MUSIC dual-partition layout. Destructive formatting always requires typed confirmation.",
  library: "Scan local folders and validate the 11-part pack. Only explicit E-AC-3 JOC metadata qualifies as Atmos.",
  playlists: "Import M3U8, portable JSON, or be6-job.json files from the PWA and set your quality policy.",
  review: "Verify space required, unchanged skips, stereo substitutions, and blocked DASHCAM paths before any write.",
  sync: "Stage media locally, verify SHA-256 readback, preserve unrelated files, and safely eject.",
  tests: "Record parked front center console playback results (missing / visible / playable / atmos-indicated) by firmware version.",
};

export default function App() {
  const [tab, setTab] = useState<Tab>("drive");
  const [tools, setTools] = useState<ToolStatus | null>(null);
  const [drives, setDrives] = useState<DriveInfo[]>([]);
  const [status, setStatus] = useState("Ready.");
  const [tourOpen, setTourOpen] = useState(false);
  const [tourIndex, setTourIndex] = useState(0);

  useEffect(() => {
    invoke<ToolStatus>("detect_tools").then(setTools).catch((e) => setStatus(String(e)));
    invoke<DriveInfo[]>("list_drives").then(setDrives).catch((e) => setStatus(String(e)));
    if (localStorage.getItem(ONBOARDING_KEY) !== "1") {
      setTourOpen(true);
    }
  }, []);

  const openTour = () => {
    setTourIndex(0);
    setTab(TOUR_STEPS[0].tab);
    setTourOpen(true);
  };

  const closeTour = () => {
    setTourOpen(false);
    localStorage.setItem(ONBOARDING_KEY, "1");
  };

  const goTour = (idx: number) => {
    setTourIndex(idx);
    setTab(TOUR_STEPS[idx].tab);
  };

  const currentTour = TOUR_STEPS[tourIndex];

  return (
    <div style={{ fontFamily: "system-ui, sans-serif", background: "#0c0f14", color: "#eef2f6", minHeight: "100vh", padding: 24 }}>
      <header style={{ display: "flex", justifyContent: "space-between", alignItems: "center", borderBottom: "1px solid #2a3446", paddingBottom: 16, gap: 12, flexWrap: "wrap" }}>
        <div>
          <h1 style={{ margin: 0, fontSize: 20 }}>BE 6 USB Music</h1>
          <small style={{ color: "#94a3b8" }}>Tauri 2 Desktop App • Shared Rust Core</small>
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
          {tools && (
            <div style={{ fontSize: 12, color: "#94a3b8" }}>
              ffprobe: {tools.ffprobe ? "ok" : "missing"} • 7z: {tools.seven_zip ? "ok" : "missing"} • mediainfo: {tools.mediainfo ? "ok" : "missing"}
            </div>
          )}
          <button onClick={openTour} style={{ padding: "6px 12px", borderRadius: 8, background: "#1c2330", color: "#fff", border: "1px solid #2a3446", cursor: "pointer" }}>
            ? Tutorial
          </button>
        </div>
      </header>

      <nav style={{ display: "flex", gap: 8, margin: "16px 0", flexWrap: "wrap" }}>
        {STEP_META.map((s) => (
          <button
            key={s.id}
            onClick={() => setTab(s.id)}
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: 8,
              padding: "8px 14px",
              borderRadius: 999,
              border: "1px solid #2a3446",
              background: tab === s.id ? "#ff3b30" : "#141922",
              color: "#fff",
              cursor: "pointer",
            }}
          >
            <span style={{ display: "inline-flex", alignItems: "center", justifyContent: "center", width: 20, height: 20, borderRadius: "50%", background: "rgba(255,255,255,0.18)", fontSize: 12 }}>
              {s.num}
            </span>
            {s.label}
          </button>
        ))}
      </nav>

      <main style={{ background: "#141922", border: "1px solid #2a3446", borderRadius: 12, padding: 20 }}>
        <div style={{ background: "rgba(59,130,246,0.1)", border: "1px solid rgba(59,130,246,0.35)", borderRadius: 10, padding: "10px 14px", fontSize: 13, color: "#dbeafe", marginBottom: 16 }}>
          <strong>What this step does:</strong> {WHAT_TEXT[tab]}
        </div>

        {tab === "drive" && (
          <section>
            <h2>1. Connected External USB Drives</h2>
            <div style={{ display: "flex", height: 34, borderRadius: 8, overflow: "hidden", border: "1px solid #2a3446", margin: "12px 0 16px" }}>
              <div style={{ width: "16%", minWidth: 115, display: "flex", alignItems: "center", justifyContent: "center", fontSize: 12, fontWeight: 600, background: "rgba(245,158,11,0.25)", color: "#fde68a", borderRight: "2px solid #0c0f14" }}>
                DASHCAM • 2 GB
              </div>
              <div style={{ flex: 1, display: "flex", alignItems: "center", justifyContent: "center", fontSize: 12, fontWeight: 600, background: "rgba(34,197,94,0.22)", color: "#bbf7d0" }}>
                MUSIC • FAT32 (32 KiB clusters)
              </div>
            </div>
            <button onClick={() => invoke<DriveInfo[]>("list_drives").then(setDrives)} style={{ padding: "8px 14px", borderRadius: 8, background: "#1c2330", color: "#fff", border: "1px solid #2a3446", cursor: "pointer" }}>
              Refresh Drives
            </button>
            <ul style={{ marginTop: 12 }}>
              {drives.length === 0 ? <li>No external USB drives detected. Plug in a USB drive or continue with Library.</li> : drives.map((d) => (
                <li key={d.id}>{d.id} — {d.model} ({(d.total_bytes / 1e9).toFixed(1)} GB)</li>
              ))}
            </ul>
            <div style={{ marginTop: 16, textAlign: "right" }}>
              <button onClick={() => setTab("library")} style={{ padding: "8px 16px", borderRadius: 8, background: "#ff3b30", color: "#fff", border: "none", cursor: "pointer", fontWeight: 600 }}>
                Next: Library →
              </button>
            </div>
          </section>
        )}

        {tab === "library" && (
          <section>
            <h2>2. Library &amp; 11-Part Pack</h2>
            <p style={{ color: "#94a3b8" }}>Scan local folders, validate BE6_Audio.7z.001–.011, and inspect E-AC-3 JOC Atmos vs lossless FLAC files.</p>
            <button onClick={() => setTab("playlists")} style={{ padding: "8px 16px", borderRadius: 8, background: "#ff3b30", color: "#fff", border: "none", cursor: "pointer", fontWeight: 600 }}>
              Next: Playlists →
            </button>
          </section>
        )}

        {tab === "playlists" && (
          <section>
            <h2>3. Playlists &amp; Quality Policy</h2>
            <p style={{ color: "#94a3b8" }}>Import M3U8, portable JSON, or PWA be6-job.json handoff files.</p>
            <button onClick={() => setTab("review")} style={{ padding: "8px 16px", borderRadius: 8, background: "#ff3b30", color: "#fff", border: "none", cursor: "pointer", fontWeight: 600 }}>
              Next: Review →
            </button>
          </section>
        )}

        {tab === "review" && (
          <section>
            <h2>4. Review Changes</h2>
            <p style={{ color: "#94a3b8" }}>Inspect space required (32 KiB cluster-aligned), unchanged skips, stereo substitutions, and missing sources before writing.</p>
            <button onClick={() => setTab("sync")} style={{ padding: "8px 16px", borderRadius: 8, background: "#ff3b30", color: "#fff", border: "none", cursor: "pointer", fontWeight: 600 }}>
              Proceed to Sync →
            </button>
          </section>
        )}

        {tab === "sync" && (
          <section>
            <h2>5. Sync &amp; Safe Eject</h2>
            <p style={{ color: "#94a3b8" }}>Copy with temp-file staging, flush, SHA-256 readback verify, preserve unrelated files, and safely eject.</p>
            <button onClick={() => setTab("tests")} style={{ padding: "8px 16px", borderRadius: 8, background: "#1c2330", color: "#fff", border: "1px solid #2a3446", cursor: "pointer" }}>
              Next: BE 6 Tests →
            </button>
          </section>
        )}

        {tab === "tests" && (
          <section>
            <h2>BE 6 Vehicle Compatibility Log</h2>
            <p style={{ color: "#94a3b8" }}>Test items 01–05 while parked in the front center console media port and record status by firmware version.</p>
          </section>
        )}

        <pre style={{ marginTop: 20, padding: 10, background: "#080b0f", borderRadius: 8, fontSize: 12 }}>{status}</pre>
      </main>

      {tourOpen && (
        <div role="dialog" aria-modal="true" style={{ position: "fixed", inset: 0, background: "rgba(5,8,12,0.72)", display: "flex", alignItems: "center", justifyContent: "center", padding: 20, zIndex: 1000 }}>
          <div style={{ width: "100%", maxWidth: 480, background: "#141922", border: "1px solid #2a3446", borderRadius: 16, padding: 22 }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 12 }}>
              <span style={{ fontSize: 12, color: "#22c55e" }}>Step {tourIndex + 1} of {TOUR_STEPS.length}</span>
              <button onClick={closeTour} style={{ background: "transparent", border: "none", color: "#94a3b8", textDecoration: "underline", cursor: "pointer" }}>Skip tour</button>
            </div>
            <h3 style={{ margin: "0 0 8px", fontSize: 20 }}>{currentTour.title}</h3>
            <p style={{ margin: "0 0 18px", color: "#cbd5e1", fontSize: 14, lineHeight: 1.55 }}>{currentTour.body}</p>
            <div style={{ display: "flex", justifyContent: "space-between" }}>
              <button disabled={tourIndex === 0} onClick={() => goTour(tourIndex - 1)} style={{ padding: "8px 14px", borderRadius: 8, background: "#1c2330", color: "#fff", border: "1px solid #2a3446", cursor: "pointer" }}>
                ← Back
              </button>
              <button onClick={() => (tourIndex < TOUR_STEPS.length - 1 ? goTour(tourIndex + 1) : closeTour())} style={{ padding: "8px 16px", borderRadius: 8, background: "#ff3b30", color: "#fff", border: "none", cursor: "pointer", fontWeight: 600 }}>
                {tourIndex === TOUR_STEPS.length - 1 ? "Finish ✓" : "Next →"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
