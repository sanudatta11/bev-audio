#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
run() {
    printf '> %s\n' "$*"
    if [[ ${1:-} != "" && $preview != yes ]]; then "$@"; fi
}
preview=no
if [[ ${1:-} == --preview ]]; then preview=yes; fi
export PATH="$HOME/.cargo/bin:$PATH"
case "$(uname -s)" in
    Darwin)
        [[ $(uname -m) == arm64 ]] || { echo "Apple Silicon required"; exit 1; }
        if ! xcode-select -p >/dev/null 2>&1; then
            run xcode-select --install
            if [[ $preview == no ]]; then echo "Finish Apple developer tools installation and rerun make prereqs."; exit 1; fi
        fi
        if ! command -v brew >/dev/null && [[ $preview == no ]]; then
            echo "Install Homebrew from https://brew.sh and rerun make prereqs."; exit 1
        fi
        run brew install ffmpeg node sevenzip
        ;;
    Linux)
        [[ $(uname -m) == x86_64 ]] || { echo "Linux x64 required"; exit 1; }
        admin=()
        if (( EUID != 0 )); then admin=(sudo); fi
        if command -v apt-get >/dev/null; then
            run "${admin[@]}" apt-get update
            run "${admin[@]}" apt-get install -y build-essential curl ca-certificates pkg-config ffmpeg p7zip-full libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev libxdo-dev udisks2 patchelf zip
            if ! command -v npm >/dev/null || ! command -v node >/dev/null; then
                run "${admin[@]}" apt-get install -y nodejs npm
            fi
        else
            echo "Linux setup requires Ubuntu 24.04 or Debian 12+ with apt."; exit 1
        fi
        ;;
    *) echo "Unsupported platform: $(uname -s)"; exit 1 ;;
esac
if ! command -v rustup >/dev/null; then
    if [[ $preview == yes ]]; then echo 'Install Rust via https://sh.rustup.rs'; else
        curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal
    fi
fi
run rustup toolchain install stable --profile minimal
run rustup target add wasm32-unknown-unknown --toolchain stable
run cargo +stable build --locked --bin bevaudio
if ! node -e 'process.exit(Number(parseInt(process.versions.node)<20))' 2>/dev/null; then
    run npm install --prefix target/node-tools --no-package-lock node@22
    export PATH="$PWD/target/node-tools/node_modules/.bin:$PATH"
    echo 'For subsequent Node commands run: export PATH="$PWD/target/node-tools/node_modules/.bin:$PATH"'
fi
run npm --prefix desktop ci
run ffmpeg -version
run ffprobe -version
run ./target/debug/bevaudio --help
