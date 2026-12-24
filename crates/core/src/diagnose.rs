//! Smart compatibility diagnostics & 1-click Auto-Fix recommendation engine.

use crate::models::{
    AppEntry, DiagnosticItem, DiagnosticReport, GlVersionOverride, GraphicsBackend, PcCapabilities,
    PeArch, PeInfo, RuntimeId, Severity,
};
use std::collections::BTreeSet;
use std::path::Path;

/// Evaluates an executable against this PC's real hardware/runtime capabilities.
pub fn diagnose_app(
    entry: &AppEntry,
    pc: &PcCapabilities,
    installed_runtimes: &BTreeSet<RuntimeId>,
) -> DiagnosticReport {
    let pe = entry.pe_info.clone().unwrap_or_default();
    let mut items = Vec::new();
    let mut needed_runtimes = BTreeSet::new();
    let mut recommended_backend = GraphicsBackend::Native;
    let mut recommended_gl_version = GlVersionOverride::Auto;

    if !entry.exe_path.exists() {
        items.push(DiagnosticItem {
            severity: Severity::Blocked,
            title: "Executable Not Found".to_string(),
            detail: format!("File does not exist at: {}", entry.exe_path.display()),
            fix_hint: Some("Verify the path or remove and re-add the app.".to_string()),
        });
        let mut report = DiagnosticReport {
            overall: Some(Severity::Blocked),
            items,
            missing_dlls: Vec::new(),
            recommended_backend,
            recommended_gl_version,
            needed_runtimes: Vec::new(),
            anti_cheat_blocked: false,
        };
        report.overall = Some(report.worst_severity());
        return report;
    }

    // 1. Anti-Cheat Safety Check (NEVER inject DLLs into protected multiplayer games!).
    let anti_cheat_blocked = pe.is_anti_cheat_protected();
    if anti_cheat_blocked {
        items.push(DiagnosticItem {
            severity: Severity::Blocked,
            title: format!(
                "Anti-Cheat Detected ({})",
                pe.anti_cheat_hits.join(", ")
            ),
            detail: "Automatic DLL translation (Mesa3D / DXVK / vkd3d) is safely BLOCKED for this app so your account cannot be flagged or banned.".to_string(),
            fix_hint: Some("Use Native mode only (process priority / GPU preference / official drivers still work safely).".to_string()),
        });
    }

    // 2. Check missing imported DLLs.
    let missing_dlls = find_missing_dlls(&entry.exe_path, &pe);
    if !missing_dlls.is_empty() {
        let joined = missing_dlls.join(", ");
        let needs_vc = missing_dlls.iter().any(|d| {
            let l = d.to_ascii_lowercase();
            l.starts_with("vcruntime140") || l.starts_with("msvcp140")
        });
        if needs_vc {
            needed_runtimes.insert(RuntimeId::VcRedistX64);
        }
        items.push(DiagnosticItem {
            severity: Severity::Missing,
            title: format!("Missing {} Required DLL(s)", missing_dlls.len()),
            detail: format!("Not found in app folder or Windows system folders: {joined}"),
            fix_hint: if needs_vc {
                Some(
                    "Install Visual C++ 2015–2022 Redistributable from the Runtimes tab."
                        .to_string(),
                )
            } else {
                Some("Repair/reinstall the app or install the missing runtime library.".to_string())
            },
        });
    }

    // 3. VC++ Redistributable check.
    if pe.uses_vcredist_2015_plus {
        let is_x86 = pe.arch == Some(PeArch::X86);
        let ok = if is_x86 {
            pc.vcredist_x86_installed
        } else {
            pc.vcredist_x64_installed
        };
        if !ok {
            needed_runtimes.insert(RuntimeId::VcRedistX64);
            items.push(DiagnosticItem {
                severity: Severity::Missing,
                title: "Visual C++ 2015–2022 Runtime Missing".to_string(),
                detail: "This app depends on VCRUNTIME140 / MSVCP140 libraries.".to_string(),
                fix_hint: Some(
                    "Download & run the official VC++ Redistributable in the Runtimes tab."
                        .to_string(),
                ),
            });
        }
    }

    // 4. Blender 4.x / 5.x OpenGL 4.3+ smart check (classic i7 3rd gen / Intel HD 4000 issue!).
    let exe_lower = entry
        .exe_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let path_lower = entry.exe_path.to_string_lossy().to_ascii_lowercase();
    let is_blender =
        exe_lower == "blender.exe" || entry.name.to_ascii_lowercase().contains("blender");
    let is_blender_legacy = path_lower.contains("blender 2.")
        || path_lower.contains("blender 3.")
        || entry.name.contains("2.")
        || entry.name.contains("3.");
    let is_blender_4_plus = is_blender && !is_blender_legacy;
    if is_blender_4_plus && !pc.supports_opengl_at_least(4, 3) && !anti_cheat_blocked {
        let gl_desc = pc.opengl_version.as_deref().unwrap_or("Unknown / < 4.3");
        needed_runtimes.insert(RuntimeId::Mesa3d);
        recommended_backend = GraphicsBackend::MesaOpenGlLlvmPipe;
        recommended_gl_version = GlVersionOverride::Gl45;
        items.push(DiagnosticItem {
            severity: Severity::Missing,
            title: "Blender 4.x Requires OpenGL 4.3+ (GPU reports older)".to_string(),
            detail: format!(
                "Your GPU driver reports OpenGL '{gl_desc}'. Blender 4.x+ fails to launch on OpenGL 4.0 GPUs like Intel HD 4000."
            ),
            fix_hint: Some(
                "Click Auto-Fix & Optimize to use Mesa3D OpenGL 4.5 (llvmpipe) multi-threaded fallback (Blender will launch cleanly!)."
                    .to_string(),
            ),
        });
    } else if pe.uses_opengl && !pc.supports_opengl_at_least(4, 3) && !anti_cheat_blocked {
        let gl_desc = pc.opengl_version.as_deref().unwrap_or("Unknown");
        needed_runtimes.insert(RuntimeId::Mesa3d);
        recommended_backend = GraphicsBackend::MesaOpenGlLlvmPipe;
        recommended_gl_version = GlVersionOverride::Gl45;
        items.push(DiagnosticItem {
            severity: Severity::Warning,
            title: "OpenGL Below 4.3 Detected".to_string(),
            detail: format!(
                "App uses OpenGL; this GPU reports '{gl_desc}'. Newer OpenGL 4.3–4.6 apps may fail with shader or context errors."
            ),
            fix_hint: Some(
                "Switch backend to Mesa3D OpenGL 4.x (llvmpipe) if the app fails to start."
                    .to_string(),
            ),
        });
    }

    // 5. Vulkan hardware check.
    if pe.uses_vulkan && !pc.supports_hardware_vulkan() && !anti_cheat_blocked {
        needed_runtimes.insert(RuntimeId::Mesa3d);
        recommended_backend = GraphicsBackend::MesaVulkanLavapipe;
        items.push(DiagnosticItem {
            severity: Severity::Missing,
            title: "No Hardware Vulkan GPU Detected".to_string(),
            detail: if pc.vulkan_loader_present {
                "vulkan-1.dll exists, but 0 hardware Vulkan devices were found (driver/GPU does not support Vulkan)."
                    .to_string()
            } else {
                "vulkan-1.dll and Vulkan GPU driver are missing.".to_string()
            },
            fix_hint: Some(
                "Use Mesa Vulkan Lavapipe (CPU ICD) for lightweight apps/tools without modifying game files."
                    .to_string(),
            ),
        });
    } else if (pe.uses_dx11 || pe.uses_dx10 || pe.uses_dx9 || pe.uses_dx8)
        && pc.supports_hardware_vulkan()
        && !anti_cheat_blocked
    {
        items.push(DiagnosticItem {
            severity: Severity::Info,
            title: "DXVK Acceleration Available".to_string(),
            detail: "Your GPU supports Vulkan — DXVK can translate DirectX 8–11 to Vulkan for smoother shader compilation on some titles.".to_string(),
            fix_hint: Some("Optional: download DXVK in the Runtimes tab and test per game.".to_string()),
        });
    }

    // 6. DirectX 12 check.
    if pe.uses_dx12 && !pc.dx12_supported && !anti_cheat_blocked {
        items.push(DiagnosticItem {
            severity: Severity::Missing,
            title: "Hardware DirectX 12 Not Supported".to_string(),
            detail: "Your GPU/driver does not expose DirectX 12 Feature Level 11_0+. Pure DX12-only AAA games require a DX12-capable GPU (vkd3d-proton also requires hardware Vulkan).".to_string(),
            fix_hint: Some("Check if the game offers a DirectX 11 or OpenGL launch flag (e.g., -dx11) in Extra Args.".to_string()),
        });
    }

    // 7. Warn if selected backend requires a runtime not yet downloaded.
    if let Some(rt) = entry.config.backend.required_runtime()
        && !installed_runtimes.contains(&rt)
    {
        needed_runtimes.insert(rt);
        items.push(DiagnosticItem {
            severity: Severity::Missing,
            title: format!("{} Not Downloaded", rt.label()),
            detail: "Your selected backend needs this official portable runtime package."
                .to_string(),
            fix_hint: Some("Open the Runtimes tab and click Download & Install.".to_string()),
        });
    }

    // 8. All-good check.
    if items.is_empty() {
        let apis = pe.detected_apis();
        let api_str = if apis.is_empty() {
            "Standard Win32 app".to_string()
        } else {
            format!("Detected APIs: {}", apis.join(", "))
        };
        items.push(DiagnosticItem {
            severity: Severity::Ok,
            title: "Ready to Launch".to_string(),
            detail: format!("No missing DLLs or blocking GPU API gaps detected. {api_str}"),
            fix_hint: None,
        });
    }

    // Low-RAM heads-up for memory-constrained PCs.
    if pc.total_ram_mb > 0 && pc.total_ram_mb <= 4500 {
        items.push(DiagnosticItem {
            severity: Severity::Warning,
            title: format!("Low System RAM ({} MB)", pc.total_ram_mb),
            detail: "Close background browsers/apps before launching heavy 3D apps or games."
                .to_string(),
            fix_hint: None,
        });
    }

    let mut report = DiagnosticReport {
        overall: None,
        items,
        missing_dlls,
        recommended_backend,
        recommended_gl_version,
        needed_runtimes: needed_runtimes.into_iter().collect(),
        anti_cheat_blocked,
    };
    report.overall = Some(report.worst_severity());
    report
}

/// Checks whether imported DLLs exist in the app folder, `System32` (x64), or `SysWOW64` (x86).
/// Ignores Windows virtual API sets (`api-ms-win-*`, `ext-ms-*`).
pub fn find_missing_dlls(exe_path: &Path, pe: &PeInfo) -> Vec<String> {
    let app_dir = exe_path.parent();
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".to_string());
    let sys_dir = match pe.arch {
        Some(PeArch::X86) => Path::new(&windir).join("SysWOW64"),
        _ => Path::new(&windir).join("System32"),
    };

    let mut missing = Vec::new();
    for dll in &pe.imports {
        let lower = dll.to_ascii_lowercase();
        if lower.starts_with("api-ms-win-") || lower.starts_with("ext-ms-") {
            continue;
        }
        let in_app = app_dir.is_some_and(|d| d.join(dll).exists());
        let in_sys = sys_dir.join(dll).exists();
        if !in_app && !in_sys {
            missing.push(dll.clone());
        }
    }
    missing
}
