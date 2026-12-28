import { execFileSync as exec } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFileSync,
  chmodSync,
  readFileSync,
  readdirSync,
  mkdirSync,
  writeFileSync,
  mkdtempSync,
  statSync,
} from "node:fs";
import { resolve, join } from "node:path";
import { fileURLToPath } from "node:url";
import ffprobe from "@ffprobe-installer/ffprobe";
import seven from "7zip-bin";

process.chdir(fileURLToPath(new URL("..", import.meta.url)));
const platforms = {
  "win32-x64": ["windows-x64", "x86_64-pc-windows-msvc", ["nsis"]],
  "darwin-arm64": ["macos-arm64", "aarch64-apple-darwin", ["dmg"]],
  "linux-x64": ["linux-x64", "x86_64-unknown-linux-gnu", ["appimage", "deb"]],
};
const config = platforms[process.platform + "-" + process.arch];
if (!config) throw Error("Unsupported build host");
const [label, target, formats] = config;
const windows = process.platform === "win32";
const suffix = windows ? ".exe" : "";
const version = JSON.parse(
  readFileSync("desktop/src-tauri/tauri.conf.json"),
).version;
const run = (program, args, cwd = ".") =>
  exec(program, args, { cwd, stdio: "inherit" });
const cargo = (...args) => run("cargo", ["+stable", ...args]);
const mode = process.argv[2];
const destination = resolve("dist");
const release = resolve("target/release");
const bin = resolve("desktop/src-tauri/binaries");
const helper = process.platform === "darwin" ? ["bev-macos-helper"] : [];
if (
  !exec("rustc", ["+stable", "-vV"])
    .toString()
    .includes("host: " + target)
)
  throw Error("Expected Rust host " + target);
run("node", ["--version"]);
cargo("--version");
if (mode === "doctor") {
  run("node", ["node_modules/@tauri-apps/cli/tauri.js", "info"], "desktop");
  process.exit(0);
}
mkdirSync(bin, { recursive: true });
mkdirSync("target", { recursive: true });
// A failed bundle or smoke test must leave the previous downloads intact.
const out = mkdtempSync(resolve("target/packages-"));
const stage = mkdtempSync("target/cli-");
cargo(
  "build",
  "--locked",
  "--release",
  "--bin",
  "bevaudio",
  ...helper.flatMap((name) => ["--bin", name]),
);
const files = {
  bevaudio: join(release, "bevaudio" + suffix),
  "bev-ffprobe": ffprobe.path,
  "bev-7zz": seven.path7za,
};
for (const name of helper) files[name] = join(release, name);
for (const [name, path] of Object.entries(files)) {
  for (const dest of [
    join(stage, name + suffix),
    join(bin, name + "-" + target + suffix),
  ]) {
    copyFileSync(path, dest);
    chmodSync(dest, 0o755);
  }
}
copyFileSync("README.md", join(stage, "README.md"));
if (windows)
  copyFileSync("Start-BEV-Audio.cmd", join(stage, "Start-BEV-Audio.cmd"));
const archive = join(
  out,
  "bev-audio-cli-" +
    version +
    "-" +
    label +
    (windows ? ".zip" : ".tar.gz"),
);
run("tar", [windows ? "-acf" : "-czf", archive, "-C", stage, "."]);
const smoke = mkdtempSync("target/smoke-");
run("tar", ["-xf", archive, "-C", smoke]);
const cli = resolve(smoke, "bevaudio" + suffix);
run(cli, ["--help"]);
const tools = JSON.parse(
  exec(cli, ["--json", "tools"], { env: { ...process.env, PATH: "" } }),
);
if (!tools.ffprobe || !tools.seven_zip)
  throw Error("Bundled tools failed startup");
run(cli, ["--db", resolve(smoke, "test.sqlite"), "library", "list"]);
const overrides = {
  bundle: { externalBin: Object.keys(files).map((name) => "binaries/" + name) },
};
writeFileSync(join(bin, "bundle.json"), JSON.stringify(overrides));
run(
  "node",
  [
    "node_modules/@tauri-apps/cli/tauri.js",
    "build",
    "--config",
    "src-tauri/binaries/bundle.json",
    "--bundles",
    formats.join(","),
    "--",
    "--locked",
  ],
  "desktop",
);
const artifacts = [archive];
for (const format of formats) {
  const folder = join(release, "bundle", format);
  const ext = { nsis: "exe", appimage: "AppImage", deb: "deb", dmg: "dmg" }[
    format
  ];
  const matches = readdirSync(folder).filter(
    (name) =>
      name.toLowerCase().startsWith("bev") &&
      name.includes(version) &&
      name.endsWith("." + ext),
  );
  if (matches.length !== 1) throw Error("Expected one installer in " + folder);
  const dest = join(
    out,
    "BEV-Audio-" +
      version +
      "-" +
      label +
      (windows ? "-setup" : "") +
      "." +
      ext,
  );
  copyFileSync(join(folder, matches[0]), dest);
  artifacts.push(dest);
}
const web = join(out, "bev-audio-web-" + version + ".zip");
if (windows) run("tar", ["-acf", web, "-C", "web", "."]);
else run("zip", ["-qr", web, "."], "web");
artifacts.push(web);
const sums = artifacts.map((path) => {
  if (!statSync(path).size) throw Error("Empty artifact " + path);
  return (
    createHash("sha256").update(readFileSync(path)).digest("hex") +
    "  " +
    path.slice(out.length + 1)
  );
});
writeFileSync(join(out, "SHA256SUMS.txt"), sums.join("\n") + "\n");
mkdirSync(destination, { recursive: true });
for (const path of [...artifacts, join(out, "SHA256SUMS.txt")]) {
  copyFileSync(path, join(destination, path.slice(out.length + 1)));
}
