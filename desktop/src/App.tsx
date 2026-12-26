import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

type Tab = "drive" | "library" | "playlists" | "review" | "sync";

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

export default function App() {
  const [tab, setTab] = useState<Tab>("drive");
  const [tools, setTools] = useState<ToolStatus | null>(null);
  const [drives, setDrives] = useState<DriveInfo[]>([]);
  const [status, setStatus] = useState("Ready.");

  useEffect(() => {
    invoke<ToolStatus>("detect_tools").then(setTools).catch((e) => setStatus(String(e)));
    invoke<DriveInfo[]>("list_drives").then(setDrives).catch((e) => setStatus(String(e)));
  }, []);

  return (
    <div style={{ fontFamily: "system-ui, sans-serif", background: "#0c0f14", color: "#eef2f6", minHeight: "100vh", padding: 24 }}>
      <header style={{ display: "flex", justifyContent: "space-between", alignItems: "center", borderBottom: "1px solid #2a3446", paddingBottom: 16 }}>
        <div>
          <h1 style={{ margin: 0, fontSize: 20 }}>BE 6 USB Music</h1>
          <small style={{ color: "#94a3b8" }}>Tauri 2 Desktop App • Shared Rust Core</small>
        </div>
        {tools && (
          <div style={{ fontSize: 12, color: "#94a3b8" }}>
            ffprobe: {tools.ffprobe ? "ok" : "missing"} • 7z: {tools.seven_zip ? "ok" : "missing"} • mediainfo: {tools.mediainfo ? "ok" : "missing"}
          </div>
        )}
      </header>

      <nav style={{ display: "flex", gap: 8, margin: "16px 0" }}>
        {(["drive", "library", "playlists", "review", "sync"] as Tab[]).map((t) => (
          <button
            key={t}
            onClick={() => setTab(t)}
            style={{
              padding: "8px 14px",
              borderRadius: 999,
              border: "1px solid #2a3446",
              background: tab === t ? "#ff3b30" : "#141922",
              color: "#fff",
              cursor: "pointer",
              textTransform: "capitalize",
            }}
          >
            {t}
          </button>
        ))}
      </nav>

      <main style={{ background: "#141922", border: "1px solid #2a3446", borderRadius: 12, padding: 20 }}>
        {tab === "drive" && (
          <section>
            <h2>Connected External USB Drives</h2>
            <p style={{ color: "#94a3b8", fontSize: 13 }}>Default: Use existing volume. Destructive preparation requires preview + typed confirmation.</p>
            <button onClick={() => invoke<DriveInfo[]>("list_drives").then(setDrives)} style={{ padding: "8px 14px", borderRadius: 8, background: "#1c2330", color: "#fff", border: "1px solid #2a3446" }}>
              Refresh Drives
            </button>
            <ul style={{ marginTop: 12 }}>
              {drives.length === 0 ? <li>No external USB drives detected.</li> : drives.map((d) => (
                <li key={d.id}>{d.id} — {d.model} ({(d.total_bytes / 1e9).toFixed(1)} GB)</li>
              ))}
            </ul>
          </section>
        )}
        {tab === "library" && <section><h2>Library</h2><p style={{ color: "#94a3b8" }}>Scan local folders, 11-part packs, and inspect E-AC-3 JOC Atmos vs lossless FLAC files.</p></section>}
        {tab === "playlists" && <section><h2>Playlists</h2><p style={{ color: "#94a3b8" }}>Import M3U8, portable JSON, or PWA be6-job.json handoff files.</p></section>}
        {tab === "review" && <section><h2>Review</h2><p style={{ color: "#94a3b8" }}>Inspect space required, unchanged files, stereo substitutions, and missing sources.</p></section>}
        {tab === "sync" && <section><h2>Sync</h2><p style={{ color: "#94a3b8" }}>Copy with temp-file staging, flush, SHA-256 readback verify, and safe eject.</p></section>}
        <pre style={{ marginTop: 20, padding: 10, background: "#080b0f", borderRadius: 8, fontSize: 12 }}>{status}</pre>
      </main>
    </div>
  );
}
