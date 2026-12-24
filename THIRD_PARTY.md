# Third-Party Projects & Licenses

Support Anything itself is licensed under **`GPL-3.0-or-later`** (see [LICENSE](LICENSE)).

## Bundled Rust Dependencies (Compiled In)

- **`eframe` / `egui` / `wgpu` / `winit`** — `MIT OR Apache-2.0`
- **`ureq` / `rustls` / `rustls-webpki` / `webpki-roots`** — `MIT OR Apache-2.0` / `ISC` / `MPL-2.0`
- **`serde` / `serde_json` / `thiserror` / `sha2` / `flate2` / `tar` / `image`** — `MIT OR Apache-2.0`
- **`sevenz-rust2`** — `Apache-2.0` (pure-Rust `.7z` extraction)
- **`ruzstd`** — `MIT` (pure-Rust `.zst` decompression)
- **`rfd`** — `MIT` (native Windows file picker dialog)

## Optional External Runtimes (Downloaded On-Demand by Users)

Support Anything does **not** bundle these binaries in the repository or executable. When a user clicks **Download Latest** inside the **Runtimes** tab, they are fetched directly from their official upstream releases:

| Runtime | Official Upstream | License | Purpose |
|---|---|---|---|
| **Mesa3D for Windows** | [`pal1000/mesa-dist-win`](https://github.com/pal1000/mesa-dist-win) | `MIT` (and Mesa driver licenses) | OpenGL 4.x (`llvmpipe` / `d3d12` / `zink`) & Vulkan 1.3+ (`Lavapipe`) |
| **DXVK** | [`doitsujin/dxvk`](https://github.com/doitsujin/dxvk) | `Zlib` | DirectX 8/9/10/11 -> Vulkan translation |
| **vkd3d-proton** | [`HansKristian-Work/vkd3d-proton`](https://github.com/HansKristian-Work/vkd3d-proton) | `LGPL-2.1` | DirectX 12 -> Vulkan translation |
| **VC++ 2015–2022 Redistributable (x64)** | Official Microsoft permalink (`aka.ms/vc14/vc_redist.x64.exe`) | Microsoft Redistributable Terms | Visual C++ runtime DLLs (`VCRUNTIME140.dll`, `MSVCP140.dll`) |

All trademarks belong to their respective owners. Support Anything is not affiliated with Microsoft, Blender Foundation, Mesa3D, DXVK, or Valve.
