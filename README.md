# ZMK Forge

[![CI](https://github.com/MiningXL/ZMK-Forge/actions/workflows/ci.yml/badge.svg)](https://github.com/MiningXL/ZMK-Forge/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/rust-1.95%2B-orange.svg)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A native, cross-platform desktop GUI for **ZMK Firmware** written in pure Rust (`egui` / `eframe`).
Visually edit keymaps, combos, macros, custom behaviors, and Kconfig **without losing comments or formatting**, compile with **Docker/Podman**, **local `west`**, or **GitHub Actions**, flash with an **auto-detecting UF2 & split-keyboard wizard**, and live-edit firmware via **ZMK Studio (USB Serial & BLE GATT)**.

---

## Features

- **Lossless Visual Keymap Editor (`zmk-core`)**
  - Span-preserving Devicetree (`.keymap`) parser and surgical patcher — keeps your comments, `#include` lines, `#define` layer aliases, indentation, and unrecognized DTS nodes untouched byte-for-byte.
  - Visual interactive keyboard canvas with **rotated keycaps** (including fanned split thumb clusters), inverse-rotated hit testing, pan/zoom/fit-to-view, behavior color coding, hold/tap sub-labels, combo badges, and key-index overlays.
  - Full editors for **Layers**, **Combos** (with interactive *Pick on Canvas*), **Macros**, **Custom Behaviors** (hold-tap, mod-morph, tap-dance), **Kconfig (`.conf`)**, and **Raw DTS** (standalone or side-by-side split view).
  - **"Press Key to Bind"** live keyboard capture, categorized searchable keycode palette, Undo/Redo (`Ctrl+Z` / `Ctrl+Shift+Z`), and static validation diagnostics.
- **Multi-Source Physical Layout Resolver**
  1. Active **ZMK Studio** live device layout
  2. Local `zmk,physical-layout` (`.dtsi` with `&key_physical_attrs`, centi-units & centi-degrees)
  3. Local `info.json`
  4. Built-in presets (**Corne 42/36**, **Ferris Sweep 34**, **Lily58**, **Sofle 58**, **Kyria 50**, **Planck 48**, **60% ANSI**)
  5. Adjustable grid fallback (columns & split center gap)
- **Three Compilation Backends (`zmk-build`)**
  - **Docker / Podman**: Runs `zmkfirmware/zmk-build-arm:stable` with a persistent `west`/Zephyr cache volume (`zmk-forge-west-cache`) for fast incremental rebuilds.
  - **Local `west`**: Uses your existing host Zephyr/ZMK installation.
  - **GitHub Actions**: Auto-detects `gh` CLI auth, `GITHUB_TOKEN`, or a manual PAT; supports optional non-force Git commit/push, live run polling, and automatic `.uf2` artifact extraction directly into the Flasher.
  - Editable `build.yaml` target matrix with a one-click **Enable ZMK Studio** snippet toggle (`studio-rpc-usb-uart` + `-DCONFIG_ZMK_STUDIO=y`).
- **Guided Flashing (`zmk-flash`)**
  - Auto-detects mounted UF2 bootloaders by reading `INFO_UF2.TXT` (model, board ID, bootloader version).
  - **Linux unmounted bootloader helper**: Finds removable FAT partitions via `lsblk -J` and mounts them with `udisksctl` (no `sudo` required).
  - **1200-baud serial touch** to trigger bootloader mode over USB.
  - **Guided split-keyboard sequential wizard** (`settings_reset.uf2` optional → Left Half → Right Half) handling immediate bootloader unmount/reboot gracefully.
  - Detects optional CLI fallback runners (`west flash`, `dfu-util`, `picotool`).
- **ZMK Studio Live RPC (`zmk-studio`)**
  - Supports both **USB Serial (CDC-ACM)** and **Bluetooth LE GATT** (`00000000-0196-6107-c967-c5cfb1c2482a`) using `btleplug` + `zmk-studio-api`.
  - Lock/unlock status indicator, live `set_layer_binding` sync, `save_changes` / `discard_changes` / `reset_settings`, and **Export Live Studio Keymap → Local `.keymap`** (lossless patching!).
  - Includes a built-in **Mock 42-key Corne** device so you can test the entire Studio workflow without hardware plugged in.

---

## Architecture

```mermaid
flowchart TD
    UI["zmk-forge-app<br/>(egui / eframe 0.38)"]
    CORE["zmk-core<br/>(DTS parser/patcher, Kconfig, build.yaml, layouts, keycodes)"]
    BUILD["zmk-build<br/>(Docker/Podman, local west, GitHub Actions, Git)"]
    FLASH["zmk-flash<br/>(UF2 INFO_UF2.TXT, udisksctl, split wizard, 1200bps, CLI)"]
    STUDIO["zmk-studio<br/>(USB Serial + BLE GATT RPC, bridge, mock device)"]

    UI --> CORE
    UI --> BUILD
    UI --> FLASH
    UI --> STUDIO
    BUILD --> CORE
    STUDIO --> CORE
    FLASH --> BUILD
```

| Crate | Responsibility |
| --- | --- |
| `crates/zmk-core` | Lossless Devicetree lexer/CST/patcher, keycode/HID catalog, Kconfig, `build.yaml`, layout resolver, static validator |
| `crates/zmk-build` | Docker/Podman, local `west`, and GitHub Actions build runners + safe Git status/diff/commit/push |
| `crates/zmk-flash` | UF2 scanner (`INFO_UF2.TXT`), Linux `udisksctl` helper, split-keyboard flash wizard, 1200bps touch, CLI runners |
| `crates/zmk-studio` | Non-blocking ZMK Studio RPC worker (USB + BLE GATT via `btleplug`), lossless `.keymap` export bridge, mock keyboard |
| `crates/zmk-forge-app` | Native `egui` / `eframe` desktop GUI workbench (`zmk-forge` binary) |

---

## Prerequisites

- **Rust**: 1.95+ (edition 2024)
- **Linux native libraries** (required for GUI, serial, and Bluetooth):
  - **Debian / Ubuntu**:
    ```bash
    sudo apt install build-essential pkg-config protobuf-compiler \
      libdbus-1-dev libudev-dev libxkbcommon-dev libwayland-dev libx11-dev libgtk-3-dev libgl1-mesa-dev
    ```
  - **Arch Linux**:
    ```bash
    sudo pacman -S base-devel pkgconf protobuf dbus systemd-libs libxkbcommon wayland libx11 gtk3
    ```
  - **Fedora**:
    ```bash
    sudo dnf install gcc pkgconf protobuf-compiler \
      dbus-devel systemd-devel libxkbcommon-devel wayland-devel libX11-devel gtk3-devel mesa-libGL-devel
    ```
- **Optional build/flash tools**:
  - **Docker** or **Podman** (recommended zero-toolchain builds)
  - **west** + Zephyr SDK (for local native builds)
  - **gh** CLI (optional; auto-detected for GitHub Actions builds)
  - **udisks2** (`udisksctl`) for one-click bootloader mounting on minimal Linux window managers
  - Add your user to the `dialout` (Debian/Ubuntu/Fedora) or `uucp` (Arch) group for USB serial access (ZMK Studio & 1200bps touch).

---

## Quick Start

```bash
git clone https://github.com/MiningXL/ZMK-Forge.git
cd zmk-forge

# Launch immediately with the bundled 42-key Corne split sample config
cargo run -p zmk-forge-app -- fixtures/corne-split

# Or open the 61-key ANSI 60% sample (local DTSI + info.json layouts)
cargo run -p zmk-forge-app -- fixtures/ansi-60

# Or open your own zmk-config repository
cargo run -p zmk-forge-app -- /path/to/your/zmk-config
```

For an optimized release binary:

```bash
cargo build --release -p zmk-forge-app
./target/release/zmk-forge
```

### Linux AppImage

Download the latest `ZMK-Forge-<version>-x86_64.AppImage` from [GitHub Releases](https://github.com/MiningXL/ZMK-Forge/releases), then run:

```bash
chmod +x ZMK-Forge-*-x86_64.AppImage
./ZMK-Forge-*-x86_64.AppImage
```

To build the AppImage locally:

```bash
./packaging/linux/build-appimage.sh --download-tools
```

To publish a new GitHub Release automatically via GitHub Actions:

```bash
git tag v0.1.0
git push origin v0.1.0
```

---

## Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+S` | Save all modified files (`.keymap`, `.conf`, `build.yaml`) |
| `Ctrl+Z` | Undo last edit |
| `Ctrl+Shift+Z` | Redo |
| Middle-drag / Right-drag | Pan keyboard canvas |
| Mouse wheel | Zoom keyboard canvas |

---

## Workflows

### Building Firmware
1. Open the **Build & Targets** tab and review/edit your `build.yaml` targets.
2. Optionally enable **Enable ZMK Studio** to inject `studio-rpc-usb-uart` and `-DCONFIG_ZMK_STUDIO=y` automatically.
3. Choose **Docker / Podman**, **Local west**, or **GitHub Actions** and click **Build Selected**.
4. Once complete, click **Send to Flasher →**.

### Flashing
1. Open the **Flash** tab and double-tap reset on your keyboard (or trigger a **1200-baud touch** over USB serial).
2. On Linux without auto-mount, click **Mount (udisksctl)** next to the detected bootloader partition.
3. Follow the **Guided Split-Keyboard Flash Wizard** (optional `settings_reset` → Left Half → Right Half) or flash any individual `.uf2`.

### ZMK Studio Live Editing
1. Open the **Studio Live** tab.
2. Click **Scan USB & BLE Devices** to find your keyboard (or **Connect Mock Keyboard** to try the workflow without hardware).
3. Press `&studio_unlock` on your keyboard to unlock live editing.
4. Edit keys on the visual canvas — changes push live to the keyboard.
5. Click **Save Changes to Flash** on the device, and optionally **Export Live Studio Keymap → Local .keymap** to persist them losslessly into your Git repo.

---

## Development & Testing

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for guidelines.

## License

Licensed under the [MIT License](LICENSE).
