<div align="center">

<img src="docs/banner.svg" alt="Support Anything — Pure-Rust Windows Compatibility Launcher & Optimizer" width="100%" />

<br/>

[![CI](https://github.com/nayan-dev-tech/support-anything/actions/workflows/ci.yml/badge.svg)](https://github.com/nayan-dev-tech/support-anything/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/nayan-dev-tech/support-anything?label=Release&color=00E0FF)](https://github.com/nayan-dev-tech/support-anything/releases)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/License-GPL--3.0--or--later-8260FF.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-1.95%2B%20(Edition%202024)-orange?logo=rust)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20(x64)-0078D6?logo=windows)](https://github.com/nayan-dev-tech/support-anything/releases)
[![Safety](https://img.shields.io/badge/System32-Zero%20Edits-1FE08A)](docs/COMPATIBILITY.md)
[![Anti-Cheat](https://img.shields.io/badge/Anti--Cheat-Safe%20Block-FF4E6C)](docs/COMPATIBILITY.md#3-anti-cheat-safety-policy)

[**Download**](https://github.com/nayan-dev-tech/support-anything/releases/latest) · [**Live Proof**](#verified-real-world-proof) · [**Backends**](#graphics-backends--api-translation) · [**Requirements**](#system-requirements) · [**How It Works**](#architecture) · [**Docs**](docs/COMPATIBILITY.md) · [**Compat Reports**](https://github.com/nayan-dev-tech/support-anything/issues/new?template=game_compatibility.yml)

</div>

---

## What Is Support Anything?

**Support Anything** is a fast, open-source, **100% pure-Rust** Windows desktop launcher, missing-requirement scanner, and graphics API translation manager — built specifically to help **low-end and legacy PCs** diagnose and run modern apps & games cleanly.

Instead of hunting down sketchy DLL files online or breaking `C:\Windows\System32`, Support Anything:
- **Scans your PC hardware & APIs in `~146 ms`** (actual WGL OpenGL, D3D11/D3D12 feature levels, real Vulkan physical devices, DXGI VRAM, VC++ runtimes, `.NET`).
- **Analyzes any `.exe` with a pure-Rust, zero-unsafe PE32/PE32+ parser** to detect required APIs, missing DLLs, and anti-cheat markers.
- **Downloads official portable runtimes on demand** directly from upstream GitHub releases (`Mesa3D`, `DXVK`, `vkd3d-proton`) over `rustls` HTTPS with SHA-256 logging — zero bundled third-party binaries, zero `System32` edits.
- **Lets you pick the exact backend per app** from a sleek dark gaming library with real `.exe` icons, right-click shortcuts, `.sa-bak` rollback, and **1-click Auto-Fix**.

---

## Why Support Anything vs. Manual DLL "Fixes"?

| Problem | Random DLL Sites / Manual Tweaks | **Support Anything** |
|---|---|---|
| Safety & Malware Risk | Untrusted DLL mirrors | **Official GitHub / Microsoft releases + SHA-256 log** |
| `System32` / `SysWOW64` Damage | Permanent system overwrite | **Strictly per-app staging + `.sa-bak` backup + 1-click Restore** |
| Anti-Cheat Ban Risk | Blindly injects into online games | **Auto-detects EAC / BattlEye / Vanguard & blocks injection** |
| Knowing What's Actually Missing | Cryptic errors (`0xc000007b`, GL 4.3) | **Plain-English PE + GPU report & 1-click Auto-Fix** |
| Speed & Footprint | Heavy Electron launchers (~300+ MB) | **`16.85 MB` single portable exe · `~70 MB` GUI RAM · `146 ms` probe** |
| Vulkan Apps on Non-Vulkan GPUs | Fails immediately | **Zero-file-copy `VK_ICD_FILENAMES` Lavapipe ICD launch** |

---

## Verified Real-World Proof

Tested live on a **2012-era PC** (`Intel Core i7-3770` · `8 GB RAM` · **`Intel HD Graphics 4000`**, driver `10.18.10.5161` — **no hardware Vulkan, no DX12, OpenGL capped at `4.0`**):

| Capability | Native Hardware Driver | Launched via **Support Anything** |
|---|---|---|
| **OpenGL Version** | `4.0.0 - Build 10.18.10.5161` | **`4.5 (Compatibility Profile) Mesa 26.3.2`** (`llvmpipe LLVM 23.1.7, 256 bits`) |
| **Vulkan Physical Devices** | `0` *(loader only, no HW ICD)* | **`1`** (`Lavapipe Vulkan 1.3.301` — **zero game-folder edits!**) |
| **PC Probe Speed (Warm)** | — | **`146.1 ms`** (DXGI + WGL + DX11 + DX12 + Vulkan + VC++ + `.NET`) |
| **Executable Size** | — | **`16.85 MB`** stripped single portable `.exe` |
| **Idle GUI Memory** | — | **`70.1 MB` RSS** |

> *Honest note: CPU software rendering (`llvmpipe` / `Lavapipe`) enables unsupported apps like **Blender 4.x+** and lightweight Vulkan/OpenGL tools to launch and work cleanly on older GPUs. It does not turn a 2012 integrated GPU into an RTX card for heavy DX12 AAA games.*

---

## Graphics Backends & API Translation

Select the exact backend for any added `.exe` in the side configuration panel:

| Backend | Short Badge | Purpose |
|---|---|---|
| **Native (System Default)** | `NATIVE` | Direct Windows & GPU driver launch (no translation DLLs) |
| **OpenGL 4.x — Mesa LLVMpipe** | `GL-LLVM` | Multi-threaded CPU OpenGL `3.3–4.6` fallback (fixes **Blender 4.x+** on OpenGL 4.0 GPUs!) |
| **OpenGL 4.x — Mesa GL-on-D3D12** | `GL-DX12` | OpenGL translated to DirectX 12 via Mesa Gallium |
| **OpenGL 4.x — Mesa Zink** | `GL-ZINK` | OpenGL translated to Vulkan via Mesa Gallium |
| **Vulkan 1.3+ — Mesa Lavapipe** | `VK-LVP` | Software Vulkan ICD via `VK_ICD_FILENAMES` (**zero DLLs copied into app folder**) |
| **DirectX 8/9/10/11 -> Vulkan** | `DXVK` | Translates DX8–11 games/apps to Vulkan with disk state caching & optional FPS HUD |
| **DirectX 12 -> Vulkan** | `VKD3D` | Translates DX12 titles to Vulkan via `vkd3d-proton` |

Plus per-app tuning: **OpenGL version override (`3.3`–`4.6`)**, **CPU thread count (`LP_NUM_THREADS`)**, **process priority (`Normal` / `Above Normal` / `High`)**, **shader disk cache**, **High-Performance GPU preference**, **Disable Fullscreen Optimizations**, **Extra Launch Args**, and **live launch logs**.

See [**docs/COMPATIBILITY.md**](docs/COMPATIBILITY.md) for deep technical details and anti-cheat rules.

---

## Architecture

```mermaid
flowchart LR
    UI["support-anything-ui\n(Gaming Library · Runtimes · PC Specs)"] --> CORE["support-anything-core\n(PE Analyzer · Probe · Diagnose · Launcher)"]
    UI --> RT["support-anything-runtimes\n(HTTPS rustls · .7z / .tar.gz / .tar.zst)"]
    RT --> CORE
    CORE --> APP["Selected Game / App\n(Isolated env + tracked .sa-bak DLLs)"]
    RT -. "On-demand official downloads" .-> GH["Mesa3D · DXVK · vkd3d-proton · Microsoft VC++"]
```

- **Workspace:** 3 clean, focused crates (`core`, `runtimes`, `ui`) — Edition 2024, `clippy -D warnings`, zero `unwrap_used` in library paths.
- **No external runtime installer needed** — pure-Rust `.7z` (`sevenz-rust2`), `.tar.gz` (`flate2` + `tar`), `.tar.zst` (`ruzstd` + `tar`), and HTTPS TLS (`ureq` + `rustls`).

---

## Key Features at a Glance

- **Big `+` Card & Drag-and-Drop:** Add any Windows `.exe` with one click or drag it straight onto the window.
- **Real `.exe` Icons:** Automatically extracts and caches crisp Windows icons for every library card.
- **Smart Click UX:** Left-click selects and loads the side config panel (enable **1-Click Launch** checkbox if you prefer instant launch on single click); double-click or **`LAUNCH WITH CONFIG`** starts immediately.
- **Right-Click Context Menu:** `Run / Launch` · `Open File Location` · `Create Desktop Shortcut` (`.lnk` running `support-anything.exe --launch <id>` with the game's original icon!) · `View Last Log` · `Restore Original Files` · `Remove from Library`.
- **Zero-False-Positive VC++ Detection:** Checks your real installed version (e.g., `v14.52.x`), uses Microsoft's latest `aka.ms/vc14/vc_redist.x64.exe` permalink, and cleanly reports exit code `1638` (`0x80070666`) when a newer version is already installed.

---

## System Requirements

### Minimum Requirements
- **OS:** Windows 10 or Windows 11 (64-bit)
- **CPU:** Dual-core 64-bit `x86_64` (SSE4.2 / AVX strongly recommended for `llvmpipe`)
- **RAM:** 2 GB free (4–8 GB recommended when running CPU OpenGL/Vulkan apps)
- **GPU:** Any DirectX 11 / OpenGL 3.3+ / Vulkan / basic display adapter
- **Disk:** 50 MB for Support Anything (+ ~300 MB per optional runtime pack you download)

### Recommended Requirements
- **OS:** Windows 11 (64-bit)
- **CPU:** 4+ cores / 8+ threads (boosts `llvmpipe` / `Lavapipe` dramatically!)
- **RAM:** 8–16 GB
- **GPU:** Vulkan 1.2+ / DirectX 12 capable GPU for hardware `DXVK` / `vkd3d-proton` / `Zink`

---

## Quick Start

### Option 1 — Download Portable Release (Recommended)
1. Grab **`support-anything-windows-x86_64.zip`** from [**Releases**](https://github.com/nayan-dev-tech/support-anything/releases/latest) (verify with `SHA256SUMS.txt`!).
2. Extract anywhere and run **`support-anything.exe`** (no installer needed).
3. Open **Runtimes** -> click **Download Latest** for **Mesa3D** (and optionally **DXVK** / **vkd3d-proton**).
4. Open **Library** -> click **`+`** (or drag an `.exe`) -> click **`Auto-Fix & Optimize`** -> **`LAUNCH WITH CONFIG`**.

### Option 2 — Build from Source
Prerequisites: [Rust stable `>= 1.95`](https://rustup.rs/) + Visual Studio Build Tools ("Desktop development with C++").

```powershell
git clone https://github.com/nayan-dev-tech/support-anything.git
cd support-anything

# Launch desktop gaming UI
cargo run --release --bin support-anything

# Run quality checks & tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### CLI Automation Modes

```powershell
# Print full hardware, OpenGL, DirectX, Vulkan & VC++ JSON report
support-anything.exe --probe

# Diagnose any executable (APIs, arch, missing DLLs, anti-cheat, recommended backend)
support-anything.exe --scan "C:\Path\To\App.exe"

# Launch a configured library entry headlessly (used by Desktop .lnk shortcuts)
support-anything.exe --launch <app-id>
```

---

## Roadmap

- [x] **v0.1.0** — Real PC probe, pure-Rust PE32/PE32+ scanner, Anti-Cheat safety block, Mesa3D (`llvmpipe`/`d3d12`/`zink`/Lavapipe) + DXVK + vkd3d-proton + VC++ manager, gaming UI, `.lnk` shortcuts, logs, Windows CI & SHA-256 releases
- [ ] **v0.2.0** — Live **Community Compatibility Database** lookup & auto-presets (Blender 4.x, Godot, Unity, retro DX8/DX9 games, emulators)
- [ ] **v0.3.0** — Background async `probe_pc()` on launch, per-app **runtime version pinning**, custom DLL export check, FPS/RAM session monitor overlay
- [ ] **v0.4.0** — Optional **DX11 / ANGLE** & **dgVoodoo2** (classic Glide/DX1–7) guides/profiles, multi-language UI (English / Bengali / Hindi), game cover art fetch (opt-in)
- [ ] **v1.0.0** — Signed Windows binaries, winget/Scoop manifests, crash-safe auto-updater

---

## Contributing, Compatibility Reports & License

- **Tested an app or game?** Submit a [**Game / App Compatibility Report**](https://github.com/nayan-dev-tech/support-anything/issues/new?template=game_compatibility.yml) to help other low-end PC users!
- Read [CONTRIBUTING.md](CONTRIBUTING.md), [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md), and [SECURITY.md](SECURITY.md).
- Credits & upstream licenses: [THIRD_PARTY.md](THIRD_PARTY.md).
- Licensed under **`GPL-3.0-or-later`** — see [LICENSE](LICENSE).

<div align="center">
  <br/>
  <b>If Support Anything helped run an app or game on your PC, please give the repo a ⭐ Star!</b>
</div>
