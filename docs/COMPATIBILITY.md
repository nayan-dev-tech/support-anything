# Technical Compatibility & Translation Guide

This guide explains **exactly** how Support Anything diagnoses executables, translates graphics APIs, protects user accounts from anti-cheat bans, and keeps Windows system directories untouched.

---

## 1. Per-App Isolation (Zero `System32` Modifications)

Traditional online "DLL fix" guides tell users to drop random DLLs into `C:\Windows\System32` or `SysWOW64`. That risks system instability and malware.

Support Anything **never** writes to Windows system directories:
- **Portable runtimes** live exclusively under `%LOCALAPPDATA%\SupportAnything\runtimes\<name>\`.
- **Vulkan Lavapipe** requires **zero** file copies into the target app directory — it uses `VK_ICD_FILENAMES` / `VK_DRIVER_FILES` scoped strictly to the launched child process.
- **OpenGL (Mesa3D), DXVK, and vkd3d-proton** copy only the required architecture-matched DLLs into the target `.exe` folder, backing up any pre-existing file as `*.sa-bak` and recording every deployed path inside `library.json`.
- **Restore Original Files** (right-click context menu or side panel) removes every staged DLL and restores all `.sa-bak` backups cleanly.

---

## 2. How Each Backend Works

| Backend | DLLs / Env Used | When To Use | Hardware Required |
|---|---|---|---|
| **Native** | None | App runs cleanly on your GPU driver | Any |
| **Mesa OpenGL (`llvmpipe`)** | `opengl32.dll`, `libgallium_wgl.dll`, `dxil.dll` + `GALLIUM_DRIVER=llvmpipe`, `LP_NUM_THREADS`, `MESA_GL_VERSION_OVERRIDE`, `MESA_GLSL_VERSION_OVERRIDE` | **Blender 4.x+**, CAD tools, OpenGL 4.3–4.6 apps on legacy GPUs (e.g., Intel HD 4000 / old AMD / VMs) | Any CPU (SSE4.2 / AVX recommended) |
| **Mesa OpenGL (`d3d12`)** | Same Mesa DLLs + `GALLIUM_DRIVER=d3d12` | OpenGL apps on GPUs with solid DX12 drivers but poor native OpenGL drivers | DirectX 12 GPU |
| **Mesa OpenGL (`zink`)** | Same Mesa DLLs + `GALLIUM_DRIVER=zink` | OpenGL apps on GPUs with modern Vulkan drivers | Hardware Vulkan GPU |
| **Mesa Vulkan (`Lavapipe`)** | `VK_ICD_FILENAMES` / `VK_DRIVER_FILES` -> `lvp_icd.x86_64.json` | Lightweight Vulkan 1.3+ apps/tools on PCs with **0 hardware Vulkan devices** | Any CPU (zero app-folder changes!) |
| **DXVK** | `d3d8.dll`, `d3d9.dll`, `d3d10core.dll`, `d3d11.dll`, `dxgi.dll` + `DXVK_STATE_CACHE=1` | DirectX 8–11 games/apps benefiting from Vulkan shader translation & caching | Hardware Vulkan GPU |
| **vkd3d-proton** | `d3d12.dll`, `d3d12core.dll` + `VKD3D_SHADER_CACHE_PATH` | DirectX 12 games/apps running on Vulkan drivers | Hardware Vulkan GPU (with modern extensions) |

---

## 3. Anti-Cheat Safety Policy

Injecting proxy graphics DLLs (`opengl32.dll`, `d3d11.dll`, `dxgi.dll`, `d3d12.dll`) into multiplayer titles protected by kernel or user-mode anti-cheat can trigger account bans.

Support Anything inspects both the PE import tables and the **app's own directory** (explicitly skipping shared OS directories like `C:\Windows` and `System32` to prevent false positives such as `vgkbootstatus.dat`) for known markers:
- `EasyAntiCheat`, `BattlEye`, `Riot Vanguard`, `FACEIT Anti-Cheat`, `XIGNCODE3`, `nProtect GameGuard`, `EQU8`, `HoYoverse Anti-Cheat`, `RICOCHET`.

When detected, the app is badged **`PROTECTED`** and DLL deployment is **hard-blocked** at launch time.

---

## 4. Understanding Real-World Limits (No Fake Promises)

- **OpenGL 4.0 -> 4.5 via `llvmpipe`:** Uses your multi-core CPU (`LP_NUM_THREADS` auto-tuned to logical cores with AVX/SSE SIMD). Great for launching **Blender 4.x**, editors, 2D/light 3D tools, and diagnostic utilities on older GPUs. Frame rate depends on CPU cores and scene complexity.
- **DirectX 12 on non-DX12 GPUs:** Neither `DXVK` nor `vkd3d-proton` can run pure DX12-only AAA games on hardware that lacks both DirectX 12 and Vulkan. Always check if the game supports a `-dx11` / `-gl` launch flag in **Extra Launch Args**.
- **Visual C++ `0x80070666` (exit code `1638`):** Windows returns this whenever a **newer** VC++ v14 runtime is already installed (e.g., `v14.52.x` > `v14.44.x`). Support Anything automatically reads your system version and treats `1638` as *"Already up to date"*.

---

## 5. Logs & Data Paths

| Purpose | Location |
|---|---|
| Library & Settings | `%LOCALAPPDATA%\SupportAnything\library.json` |
| Portable Runtimes | `%LOCALAPPDATA%\SupportAnything\runtimes\` |
| Launch Logs | `%LOCALAPPDATA%\SupportAnything\logs\<id>.log` |
| Shader Caches | `%LOCALAPPDATA%\SupportAnything\cache\<id>\` |
| Extracted `.exe` Icons | `%LOCALAPPDATA%\SupportAnything\icons\<id>.png` |
