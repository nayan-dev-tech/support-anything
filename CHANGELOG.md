# Changelog

All notable changes to **Support Anything** are documented in this file.

## [0.1.0] — 2026-12-24

### Added
- **Fast native Windows PC probe (`--probe`)** detecting OS, CPU/SIMD (`SSE4.2`, `AVX`, `AVX2`), RAM, DXGI GPUs/VRAM, real WGL OpenGL version/renderer, DirectX 11 feature level & DX12 support, real Vulkan loader + physical device count, Visual C++ Redistributables (`x64`/`x86`), and `.NET Desktop Runtime` (~146 ms warm).
- **Pure-Rust PE32/PE32+ analyzer (`--scan`)** inspecting imports, delay-load imports, architecture (`x86`/`x64`/`ARM64`), graphics APIs (`DX8–12`, `Vulkan`, `OpenGL`), missing DLLs (API-set aware), and **anti-cheat safety detection**.
- **Smart diagnostics & 1-click Auto-Fix** including Blender 4.x+ OpenGL 4.3+ detection on legacy GPUs (e.g., Intel HD Graphics 4000).
- **Per-app safe launcher & optimizer** supporting Native, Mesa3D (`llvmpipe`, `d3d12`, `zink`), Vulkan `Lavapipe` (`VK_ICD_FILENAMES`), `DXVK`, and `vkd3d-proton` with `.sa-bak` backup, **1-click Restore Original**, OpenGL `3.3–4.6` override, CPU threads slider, priority class, shader disk cache, High-Perf GPU preference, diagnostic logs, and real Windows Desktop `.lnk` shortcuts (`--launch <id>`).
- **On-demand Official Runtime Manager** using `ureq` + `rustls` + pure-Rust `.7z` / `.tar.gz` / `.tar.zst` extraction and SHA-256 logging.
- **Premium dark gaming UI** with big `+` card, drag-and-drop `.exe`, real Windows icon extraction/caching, right-click context menu, 1-Click Launch toggle, Runtimes tab, and PC Specs tab.

### Fixed
- Restricted anti-cheat sibling directory scanning away from shared OS roots (`C:\Windows`, `System32`) to eliminate false positives on PCs with Riot Vanguard installed.
- Switched VC++ download link to Microsoft's latest `aka.ms/vc14/vc_redist.x64.exe`, displayed the real system VC++ version, and handled exit code `1638` (`0x80070666`) gracefully.
- Replaced missing Unicode arrow glyph (`→`) with crisp ASCII `->` for default `egui` fonts.
