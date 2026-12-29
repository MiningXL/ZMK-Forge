# Contributing to ZMK Forge

Thank you for your interest in contributing to **ZMK Forge**!

## Workspace Overview

ZMK Forge is organized as a 5-crate Rust workspace:

- `crates/zmk-core`: Lossless span-preserving Devicetree (`.keymap`) lexer/parser/patcher, Kconfig (`.conf`) editor, `build.yaml` parser, multi-source physical layout resolver (Studio, DTSI, `info.json`, presets, grid fallback), keycode/behavior catalog, and static validator.
- `crates/zmk-build`: Multi-backend firmware compiler supporting Docker/Podman, local native `west`, and GitHub Actions (with safe Git status/diff/commit/push helpers).
- `crates/zmk-flash`: UF2 bootloader detection (`INFO_UF2.TXT` + Linux `udisksctl` mount helper), sequential split-keyboard flash wizard, 1200-baud serial touch, and CLI runner fallbacks (`west flash`, `dfu-util`, `picotool`).
- `crates/zmk-studio`: Non-blocking ZMK Studio RPC worker supporting USB CDC-ACM serial, Bluetooth LE GATT, lossless `.keymap` export bridge, and an in-memory mock keyboard device.
- `crates/zmk-forge-app`: Native `egui` / `eframe` desktop GUI application.

## Development Setup

### Linux System Dependencies

- Debian / Ubuntu:
  ```bash
  sudo apt install build-essential pkg-config protobuf-compiler \
    libdbus-1-dev libudev-dev libxkbcommon-dev libwayland-dev libx11-dev libgtk-3-dev
  ```
- Arch Linux:
  ```bash
  sudo pacman -S base-devel pkgconf protobuf dbus systemd-libs libxkbcommon wayland libx11 gtk3
  ```
- Fedora:
  ```bash
  sudo dnf install gcc pkgconf protobuf-compiler \
    dbus-devel systemd-devel libxkbcommon-devel wayland-devel libX11-devel gtk3-devel
  ```

## Running Checks

Before opening a pull request, please run:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Guidelines

- Preserve comments, `#include`s, `#define`s, and formatting in user `.keymap` and `.conf` files whenever modifying `zmk-core`.
- Keep all blocking or async I/O off the `egui` UI thread via worker threads and channels.
- Add unit tests for new parsing, patching, layout, build-command, flash-parsing, or RPC bridge behavior.
