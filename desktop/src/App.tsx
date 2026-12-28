import { useEffect, useState } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";
import "./style.css";

const tabs = [
  "Overview",
  "Library",
  "Playlists",
  "Archives",
  "USB drive",
  "Sync",
  "Vehicle tests",
  "Activity",
  "Settings",
];
type Track = {
  id: string;
  title: string;
  artist: string;
  category: string;
  path: string;
};
type Drive = {
  id: string;
  model: string;
  total_bytes: number;
  volumes: { mount_point: string; label: string }[];
};
type Playlist = {
  name: string;
  entries: { matched_track_id: string | null; title: string }[];
};
type Counts = [number, number];
type CopyAction = {
  index: number;
  kind: string;
  dest_relative_path: string | null;
  reason: string;
  size_bytes: number;
};
function CopyReview({ actions }: { actions: CopyAction[] }) {
  return (
    <div className="review">
      <table>
        <thead>
          <tr>
            <th>Action</th>
            <th>Destination / reason</th>
            <th>Size</th>
          </tr>
        </thead>
        <tbody>
          {actions.map((a) => (
            <tr key={a.index}>
              <td>{a.kind}</td>
              <td>
                {a.dest_relative_path}
                <p>{a.reason}</p>
              </td>
              <td>{(a.size_bytes / 1e6).toFixed(1)} MB</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
const read = <T,>(args: string[], onProgress?: (counts: Counts) => void) => {
  const progress = new Channel<Counts>();
  progress.onmessage = onProgress ?? (() => {});
  return invoke<T>("execute", { args, progress });
};
const details = (value: unknown) => (
  <details>
    <summary>Details</summary>
    <pre>{JSON.stringify(value, null, 2)}</pre>
  </details>
);
export default function App() {
  const [tab, select] = useState(0);
  const [theme, setTheme] = useState(localStorage.theme || "dark");
  const [intro, welcome] = useState(!localStorage.toured);
  const [fields, set] = useState<Record<string, string>>({
    profile: "be6-dual",
    prefer: "atmos",
    vehicle: "",
    port: "USB media port",
    fs: "FAT32",
    status: "playable",
  });
  const [tracks, index] = useState<Track[]>([]);
  const [lists, playlists] = useState<Playlist[]>([]);
  const [queue, order] = useState<Track[]>([]);
  const [devices, drives] = useState<Drive[]>([]);
  const [tools, diagnose] = useState<Record<string, boolean>>({});
  const [history, log] = useState<string[]>(
    JSON.parse(localStorage.activity || "[]"),
  );
  const [busy, working] = useState("");
  const [counts, count] = useState<Counts>([0, 0]);
  const [error, fail] = useState("");
  const [result, show] = useState<unknown>();
  const [plan, review] = useState("");
  useEffect(() => {
    document.documentElement.dataset.theme = localStorage.theme = theme;
  }, [theme]);
  useEffect(() => {
    localStorage.activity = JSON.stringify(history);
  }, [history]);
  async function refresh() {
    index(await read<Track[]>(["library", "list"]));
    await Promise.all([
      read<Playlist[]>(["playlist", "list"]).then(playlists),
      read<Drive[]>(["drives", "list"]).then(drives),
      read<Record<string, boolean>>(["tools"]).then(diagnose),
    ]);
  }
  useEffect(() => {
    refresh().catch((e) => fail(String(e)));
  }, []);
  const go = (n: number) => {
    select(n);
    show(undefined);
    fail("");
    review("");
  };
  const change = (values: Record<string, string>) => {
    set({ ...fields, ...values });
    review("");
    show(undefined);
  };
  const field = (key: string, label: string, choices?: string[]) => {
    const kind = ["folder", "source", "stage", "testFolder"].includes(key)
      ? "folder"
      : ["file", "manifest"].includes(key)
        ? "file"
        : key === "out"
          ? "save"
          : null;
    const props = {
      value: fields[key] || "",
      onChange: (e: { target: { value: string } }) =>
        change({
          [key]: e.target.value,
          ...(key === "device" ? { target: "" } : {}),
        }),
    };
    return (
      <label key={key}>
        {label}
        {choices ? (
          <select {...props}>
            {choices.map((s) => (
              <option key={s} value={s}>
                {key === "profile" && s === "be6-dual"
                  ? "BE 6 dual partition"
                  : key === "profile" && s === "music-only"
                    ? "Music only"
                    : s || "Select…"}
              </option>
            ))}
          </select>
        ) : (
          <span className="path">
            <input {...props} />
            {kind && (
              <button
                type="button"
                onClick={async () => {
                  try {
                    const path = await invoke<string | null>("browse", {
                      kind,
                    });
                    if (path) change({ [key]: path });
                  } catch (e) {
                    fail(String(e));
                  }
                }}
              >
                Browse…
              </button>
            )}
          </span>
        )}
      </label>
    );
  };
  async function run(title: string, args: string[]) {
    if (args.some((a) => !a?.trim())) {
      fail("Fill in the required fields first.");
      return;
    }
    working(title);
    fail("");
    count([0, 0]);
    review("");
    show(undefined);
    let outcome = "Completed";
    try {
      const output = await read<Record<string, unknown>>(args, count);
      show(output);
      if (args[0] === "sync" && args[1] === "plan") {
        if (
          typeof output.available_free_bytes === "number" &&
          output.available_free_bytes < Number(output.allocated_bytes_to_copy)
        )
          fail("Insufficient free space for this plan.");
        else review(String(output.plan_id));
      }
      if (args[0] === "eject") set({ ...fields, device: "", target: "" });
      if (output.failed || output.files_missing || output.files_mismatched)
        outcome = "Check results";
      if (args[0] === "playlist" && args[1] === "resolve") {
        const playlist = output as Playlist;
        const byId = new Map(tracks.map((t) => [t.id, t]));
        const matched = playlist.entries.flatMap((e) =>
          e.matched_track_id ? (byId.get(e.matched_track_id) ?? []) : [],
        );
        if (matched.length) {
          order(matched);
          set({ ...fields, name: playlist.name, playlist: playlist.name });
        }
        if (matched.length !== playlist.entries.length || !matched.length) {
          fail(
            matched.length
              ? `Loaded ${matched.length} of ${playlist.entries.length} tracks. Saving over this playlist will remove unmatched entries.`
              : "No local matches. Your queue is unchanged.",
          );
          outcome = "Check results";
        }
      }
      if (args[0] === "library")
        index(await read<Track[]>(["library", "list"]));
      if (
        args[0] === "playlist" &&
        ["save", "delete", "import"].includes(args[1])
      ) {
        playlists(await read<Playlist[]>(["playlist", "list"]));
        if (args[1] === "delete")
          set({
            ...fields,
            confirm: "",
            playlist: fields.playlist === args[2] ? "" : fields.playlist,
          });
      }
      if (args[0] === "drives") drives(output as unknown as Drive[]);
      if (args[0] === "tools") diagnose(output as Record<string, boolean>);
      if (args[0] === "eject") drives(await read<Drive[]>(["drives", "list"]));
    } catch (e) {
      fail(String(e));
      outcome = "Failed";
    } finally {
      working("");
      log((h) =>
        [
          new Date().toLocaleString() + " · " + title + " · " + outcome,
          ...h,
        ].slice(0, 100),
      );
    }
  }
  const action = (title: string, ...args: string[]) => (
    <button onClick={() => run(title, args)}>{title}</button>
  );
  const f = fields;
  const device = ["--device", f.device];
  const target = [...device, "--target", f.target];
  const search = (f.query || "").toLowerCase();
  const summary = Object.entries(result ?? {}).filter(
    ([, v]) => typeof v !== "object",
  );
  const drive = devices.find((d) => d.id === f.device);
  const destination = (
    <>
      {field("device", "USB device", ["", ...devices.map((d) => d.id)])}
      {drive?.volumes
        .filter((v) => v.mount_point && v.label?.toUpperCase() !== "DASHCAM")
        .map((v) => (
          <button
            key={v.mount_point}
            onClick={() => change({ target: v.mount_point })}
          >
            {v.label} {v.mount_point}
          </button>
        ))}
      {f.target && <p>Selected volume · {f.target}</p>}
      {drive &&
        !drive.volumes.some(
          (v) => v.mount_point && v.label?.toUpperCase() !== "DASHCAM",
        ) && <p>Mount the MUSIC volume and refresh drives.</p>}
    </>
  );
  return (
    <div className="shell">
      <aside>
        <h2>
          BEV <em>Audio</em>
        </h2>
        {tabs.map((t, i) => (
          <button
            key={t}
            aria-current={tab === i}
            disabled={!!busy}
            onClick={() => go(i)}
          >
            {t}
            {i === 2 && queue.length ? " · " + queue.length : ""}
          </button>
        ))}
      </aside>
      <main>
        <small>USB MUSIC / LOCAL WORKSPACE</small>
        <h1>{tabs[tab]}</h1>
        <fieldset disabled={!!busy}>
          {tab === 0 && (
            <>
              {intro && (
                <section>
                  <h2>Build your first drive</h2>
                  <p>
                    Scan a local folder, queue tracks and save a playlist.
                    Connect your MUSIC volume, preview the copy list and verify
                    it before ejecting.
                  </p>
                  <button
                    onClick={() => {
                      localStorage.toured = "1";
                      welcome(false);
                      go(1);
                    }}
                  >
                    Start with Library →
                  </button>
                </section>
              )}
              <div className="stats">
                {[
                  tracks.length + " tracks",
                  lists.length + " playlists",
                  devices.length + " USB drives",
                ].map((text, i) => (
                  <button key={text} onClick={() => go([1, 2, 4][i])}>
                    {text}
                  </button>
                ))}
              </div>
              <h2>Audio formats</h2>
              {Array.from(new Set(tracks.map((t) => t.category))).map((c) => (
                <p key={c}>
                  {c} · {tracks.filter((t) => t.category === c).length}
                </p>
              ))}
              {!tracks.length && (
                <p>Scan your music to see its format breakdown.</p>
              )}
              <h2>Recent activity</h2>
              {history.slice(0, 4).map((h, i) => (
                <p key={i}>{h}</p>
              ))}
            </>
          )}
          {tab === 1 && (
            <>
              {field("folder", "Local audio folder")}
              {action("Scan folder", "library", "scan", f.folder)}
              {field("query", "Search title, artist or format")}
              {tracks
                .filter((t) =>
                  [t.artist, t.title, t.category]
                    .join(" ")
                    .toLowerCase()
                    .includes(search),
                )
                .map((t) => (
                  <article key={t.id}>
                    <div>
                      <b>{t.title}</b>
                      <p>
                        {t.artist} · {t.category}
                      </p>
                      {details(t)}
                    </div>
                    <button onClick={() => order([...queue, t])}>
                      + Queue
                    </button>
                  </article>
                ))}
            </>
          )}
          {tab === 2 && (
            <>
              {field("name", "Playlist name")}
              {queue.map((t, i) => (
                <article key={i}>
                  {i + 1}. {t.title}
                  <div>
                    <button
                      disabled={!i}
                      onClick={() => {
                        const q = queue.slice();
                        q.splice(i, 1);
                        q.splice(i - 1, 0, t);
                        order(q);
                      }}
                    >
                      Move up
                    </button>
                    <button
                      onClick={() => order(queue.filter((_, j) => j !== i))}
                    >
                      Remove
                    </button>
                  </div>
                </article>
              ))}
              {!!queue.length &&
                action(
                  "Save or replace playlist",
                  "playlist",
                  "save",
                  f.name,
                  ...queue.flatMap((t) => ["--track", t.id]),
                )}
              <button onClick={() => go(1)}>Add tracks</button>
              <button onClick={() => order([])}>Clear queue</button>
              {lists.map((l) => (
                <article key={l.name}>
                  <div>
                    {l.name} · {l.entries.length}
                    {details(l.entries)}
                  </div>
                  {action(
                    "Load matched tracks",
                    "playlist",
                    "resolve",
                    l.name,
                    "--prefer",
                    f.prefer,
                  )}
                </article>
              ))}
              {field("file", "Import file (JSON or M3U8)")}
              {action(
                "Import or replace",
                "playlist",
                "import",
                f.file,
                "--name",
                f.name,
              )}
              {action("Preview PWA job", "job", "import", f.file)}
              {field("out", "Export JSON path")}
              {action(
                "Export playlist",
                "playlist",
                "export",
                f.name,
                "--out",
                f.out,
              )}
              {field("url", "Catalog playlist URL")}
              {action("Parse URL", "playlist", "parse-url", f.url)}
              {field("confirm", "Type the playlist name to delete")}
              {f.name &&
                f.confirm === f.name &&
                action("Delete playlist", "playlist", "delete", f.name)}
            </>
          )}
          {tab === 3 && (
            <>
              {field("source", "Folder containing all 11 archive parts")}
              {action("Check parts", "pack", "check", f.source)}
              {field("stage", "Local extraction folder")}
              {action(
                "Test and extract",
                "pack",
                "import",
                f.source,
                "--stage",
                f.stage,
              )}
              {action("Reconcile collection", "pack", "reconcile", f.stage)}
            </>
          )}
          {tab === 4 && (
            <>
              {action("Refresh drives", "drives", "list")}
              {devices.map((d) => (
                <article key={d.id}>
                  {d.id} · {d.model} · {(d.total_bytes / 1e9).toFixed(1)} GB
                  <button onClick={() => change({ device: d.id, target: "" })}>
                    Select
                  </button>
                </article>
              ))}
              {destination}
              <button onClick={() => go(5)}>Use existing volume →</button>
              {field("profile", "Layout preview", ["be6-dual", "music-only"])}
              {f.profile === "be6-dual" &&
                field("dash", "DASHCAM size in bytes (default 2 GB)", [
                  "",
                  "1500000000",
                  "1750000000",
                  "2000000000",
                ])}
              <section>
                MBR ·{" "}
                {f.profile === "be6-dual"
                  ? "DASHCAM " +
                    Number(f.dash || 2000000000) / 1e9 +
                    " GB exFAT (128 KiB) + "
                  : ""}
                MUSIC FAT32 (32 KiB)
                <p>
                  Check your model’s USB requirements. The dual layout is a BE 6
                  preset. Formatting is locked pending hardware validation.
                </p>
                {action(
                  "Validate layout",
                  "drive",
                  "plan",
                  ...device,
                  "--profile",
                  f.profile,
                  ...(f.profile === "be6-dual" && f.dash
                    ? ["--dashcam-bytes", f.dash]
                    : []),
                )}
              </section>
            </>
          )}
          {tab === 5 && (
            <>
              {destination}
              {field("playlist", "Playlist (leave blank for entire library)", [
                "",
                ...lists.map((l) => l.name),
              ])}
              {field("prefer", "Quality", ["atmos", "atmos-only", "stereo"])}
              <p>
                After an interruption, preview again to check existing files and
                continue. Conflicting files are preserved.
              </p>
              {action(
                "Preview sync",
                "sync",
                "plan",
                ...target,
                "--prefer",
                f.prefer,
                ...(f.playlist ? ["--playlist", f.playlist] : []),
              )}
              {action("Verify SHA-256", "verify", ...target)}
              {action("Eject", "eject", ...device)}
            </>
          )}
          {tab === 6 && (
            <>
              <p>
                Test while parked. Record one result per vehicle, file and
                firmware version.
              </p>
              {field("testFolder", "Test layout folder")}
              {action(
                "Stage tests",
                "tests",
                "stage",
                "--target",
                f.testFolder,
              )}
              {["vehicle", "firmware", "port", "fs", "code"].map((k) =>
                field(
                  k,
                  k === "vehicle"
                    ? "Mahindra EV model and variant"
                    : k === "fs"
                      ? "Filesystem"
                      : k,
                ),
              )}
              {field("status", "Playback", [
                "untested",
                "missing",
                "visible",
                "playable",
                "atmos-indicated",
              ])}
              {field("notes", "Notes")}
              {action(
                "Record result",
                "tests",
                "record",
                ...[
                  "vehicle",
                  "firmware",
                  "port",
                  "fs",
                  "code",
                  "status",
                  "notes",
                ]
                  .filter((k) => k !== "notes" || f.notes)
                  .flatMap((k) => ["--" + k, f[k]]),
              )}
              {f.vehicle?.trim() &&
                action(
                  "View this vehicle",
                  "tests",
                  "list",
                  "--vehicle",
                  f.vehicle.trim(),
                )}
              {action("View all results", "tests", "list")}
            </>
          )}
          {tab === 7 && (
            <>
              {history.map((h, i) => (
                <p key={i}>{h}</p>
              ))}
              <button onClick={() => log([])}>Clear desktop history</button>
            </>
          )}
          {tab === 8 && (
            <>
              <button
                onClick={() => setTheme(theme === "dark" ? "light" : "dark")}
              >
                Use {theme === "dark" ? "light" : "dark"} theme
              </button>
              <button
                onClick={() => {
                  welcome(true);
                  go(0);
                }}
              >
                Show introduction
              </button>
              <h2>Local tools</h2>
              {Object.entries(tools).map(([k, v]) => (
                <p key={k}>
                  {k} · {v ? "available" : "unavailable"}
                </p>
              ))}
              {action("Check dependencies", "tools")}
              {field("manifest", "Local manifest path")}
              {action("Validate sources", "sources", "import", f.manifest)}
              {action("Check publisher rights", "torrent-check", f.manifest)}
            </>
          )}
          {result !== undefined && (
            <section>
              <h2>Result</h2>
              {summary.map(([k, v]) => (
                <p key={k}>
                  {k.replaceAll("_", " ")} · {String(v)}
                </p>
              ))}
              {plan && (
                <CopyReview
                  actions={(result as { actions: CopyAction[] }).actions}
                />
              )}
              {Array.isArray(result) ? (
                <pre>{JSON.stringify(result, null, 2)}</pre>
              ) : (
                details(result)
              )}
              {plan &&
                action(
                  "Copy and verify to " + f.target,
                  "sync",
                  "apply",
                  "--plan",
                  plan,
                )}
            </section>
          )}
        </fieldset>
        {busy && (
          <p role="status">
            {busy}{" "}
            <progress
              value={counts[1] ? counts[0] : undefined}
              max={counts[1] || 1}
            />
          </p>
        )}
        {error && <p role="alert">{error}</p>}
      </main>
    </div>
  );
}
