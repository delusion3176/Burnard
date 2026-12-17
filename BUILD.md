# Building Burnard (for developers)

Burnard is a pure Rust desktop app built with `eframe/egui`. No webview, no Node toolchain.

## Prerequisites

- **Rust (stable)**: install via https://rustup.rs
- A working C toolchain for your platform

### Linux (Debian/Ubuntu)
```bash
sudo apt-get update
sudo apt-get install -y build-essential pkg-config \
  libgtk-3-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libxkbcommon-dev libssl-dev
```

### Linux (Fedora)
```bash
sudo dnf install gcc pkg-config gtk3-devel \
  libxcb-devel libxkbcommon-devel openssl-devel
```

### macOS
- Xcode Command Line Tools: `xcode-select --install`

### Windows
- Visual Studio Build Tools (C++ workload) or MSVC toolchain via rustup

## Run locally

```bash
cargo run
```

### Safe UI testing (no real disk writes)
```bash
cargo run -- --dry-run
```
Dry-run mode simulates drive detection/writing/verification and never touches real devices.

## Build a release binary

```bash
cargo build --release
```
The binary will be at:
- Linux/macOS: `target/release/burnard`
- Windows: `target/release/burnard.exe`

## Packaging

### Linux AppImage
Requires `appimagetool` (or `linuxdeploy`) in `PATH`.
```bash
./packaging/make-appimage.sh 0.1.0
# produces: ./Burnard-x86_64.AppImage
```

### Windows portable EXE
```powershell
cargo build --release
# produces: target\release\burnard.exe
# rename/copy to Burnard-x86_64.exe for release
```
The Windows build embeds an app icon (when `assets/burnard.ico` exists) and a UAC manifest requesting administrator access (needed for raw USB writing).

### macOS .app + .dmg
Run on macOS:
```bash
./packaging/make-dmg.sh 0.1.0
# produces: ./Burnard-macOS.dmg containing Burnard.app
```
The script builds the binary, assembles `Burnard.app` (`Contents/MacOS/burnard`, `Contents/Info.plist`, `Contents/Resources/icon.icns`) and packages it with `hdiutil`.

> Note: The release artifacts are not code-signed/notarized by default. On macOS you may need to right-click the app and choose **Open** the first time.

## How releases are built

Pushing a tag like `v0.1.0` triggers `.github/workflows/release.yml`, which builds and publishes:
- `Burnard-x86_64.AppImage` (Linux)
- `Burnard-x86_64.exe` (Windows)
- `Burnard-macOS.dmg` (macOS)

## Project layout

- `src/main.rs` — entry point, window setup, CLI args
- `src/app.rs` — UI state machine, 3-step wizard, progress view
- `src/theme.rs` — 4 themes + persistence
- `src/drive.rs` — removable drive detection + safety filtering
- `src/burner.rs` — background chunked writer, progress, verification
- `src/platform/` — OS-specific elevation/unmount/raw device access
- `packaging/` — desktop/app bundle packaging files
- `assets/` — icons

## Notes on safety
Burnard only lists removable drives and filters out system/root disks by default. It also re-checks the target before writing. Always double-check the selected drive name and size before confirming.
