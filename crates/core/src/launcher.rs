//! Safe per-app DLL deployment, rollback, environment tuning, process launch,
//! diagnostics log capture, and Windows `.lnk` Desktop Shortcut creator.

use crate::models::{AppEntry, GraphicsBackend, PcCapabilities, PeArch, PriorityLevel, RuntimeId};
use crate::storage;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum LaunchError {
    #[error("executable not found: {0}")]
    ExeNotFound(String),
    #[error("blocked for safety: anti-cheat detected ({0}) — DLL translation disabled")]
    AntiCheatBlocked(String),
    #[error("required runtime not installed: {0} (download it in the Runtimes tab)")]
    RuntimeMissing(String),
    #[error("runtime DLLs missing in folder: {0}")]
    RuntimeFilesMissing(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub struct LaunchOutcome {
    pub child: Child,
    pub log_path: PathBuf,
    pub deployed_count: usize,
    pub env_summary: Vec<(String, String)>,
}

/// Removes any compatibility DLLs previously deployed by Support Anything and restores `.sa-bak` backups.
pub fn restore_original_files(entry: &mut AppEntry) -> Result<usize, std::io::Error> {
    let mut restored = 0usize;
    for path in entry.deployed_files.drain(..) {
        if path.exists() {
            let _ = std::fs::remove_file(&path);
            restored += 1;
        }
        let bak = backup_path_for(&path);
        if bak.exists() {
            std::fs::rename(&bak, &path)?;
        }
    }
    Ok(restored)
}

fn backup_path_for(target: &Path) -> PathBuf {
    let mut name = target
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(".sa-bak");
    target.with_file_name(name)
}

/// Finds a named file recursively (up to depth 4) inside a runtime directory.
fn find_file_matching(root: &Path, target_lower: &str, arch_hint: Option<&str>) -> Option<PathBuf> {
    let mut matches = Vec::new();
    collect_files(root, target_lower, 0, &mut matches);
    if matches.is_empty() {
        return None;
    }
    if let Some(hint) = arch_hint
        && let Some(p) = matches.iter().find(|p| {
            let s = p.to_string_lossy().to_ascii_lowercase();
            s.contains(hint)
        })
    {
        return Some(p.clone());
    }
    matches.into_iter().next()
}

fn collect_files(dir: &Path, target_lower: &str, depth: u32, out: &mut Vec<PathBuf>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_files(&p, target_lower, depth + 1, out);
        } else if let Some(name) = p.file_name().and_then(|n| n.to_str())
            && name.eq_ignore_ascii_case(target_lower)
        {
            out.push(p);
        }
    }
}

fn copy_tracked(
    src: &Path,
    dst_dir: &Path,
    deployed: &mut Vec<PathBuf>,
) -> Result<(), std::io::Error> {
    let Some(file_name) = src.file_name() else {
        return Ok(());
    };
    let dst = dst_dir.join(file_name);
    if dst.exists() && !deployed.contains(&dst) {
        let bak = backup_path_for(&dst);
        if !bak.exists() {
            std::fs::copy(&dst, &bak)?;
        }
    }
    std::fs::copy(src, &dst)?;
    if !deployed.contains(&dst) {
        deployed.push(dst);
    }
    Ok(())
}

/// Launches `entry` with the configured graphics backend, optimizations, and diagnostics log.
pub fn launch_app(entry: &mut AppEntry, pc: &PcCapabilities) -> Result<LaunchOutcome, LaunchError> {
    if !entry.exe_path.exists() {
        return Err(LaunchError::ExeNotFound(
            entry.exe_path.display().to_string(),
        ));
    }

    let anti_cheat = entry
        .pe_info
        .as_ref()
        .is_some_and(|p| p.is_anti_cheat_protected());
    if anti_cheat && entry.config.backend.deploys_dlls_to_app_dir() {
        let names = entry
            .pe_info
            .as_ref()
            .map(|p| p.anti_cheat_hits.join(", "))
            .unwrap_or_default();
        return Err(LaunchError::AntiCheatBlocked(names));
    }

    // Always restore previous translation DLLs cleanly before applying the current selection.
    let _ = restore_original_files(entry);

    let app_dir = entry
        .exe_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let arch_is_x86 = entry
        .pe_info
        .as_ref()
        .is_some_and(|p| p.arch == Some(PeArch::X86));
    let arch_hint = if arch_is_x86 { "x86" } else { "x64" };

    let mut env_vars: BTreeMap<String, String> = BTreeMap::new();
    let app_cache = storage::cache_dir().join(&entry.id);
    let _ = std::fs::create_dir_all(&app_cache);

    let threads = if entry.config.llvmpipe_threads > 0 {
        entry.config.llvmpipe_threads
    } else {
        pc.logical_cores.max(1)
    };

    // Apply selected backend safely.
    match entry.config.backend {
        GraphicsBackend::Native => {}
        GraphicsBackend::MesaOpenGlLlvmPipe
        | GraphicsBackend::MesaOpenGlD3d12
        | GraphicsBackend::MesaOpenGlZink => {
            let rt_root = storage::runtime_dir(RuntimeId::Mesa3d);
            if !rt_root.exists() {
                return Err(LaunchError::RuntimeMissing(
                    RuntimeId::Mesa3d.label().to_string(),
                ));
            }
            let mut copied = 0usize;
            for dll in ["opengl32.dll", "libgallium_wgl.dll", "dxil.dll"] {
                if let Some(src) = find_file_matching(&rt_root, dll, Some(arch_hint)) {
                    copy_tracked(&src, &app_dir, &mut entry.deployed_files)?;
                    copied += 1;
                }
            }
            if copied == 0 {
                return Err(LaunchError::RuntimeFilesMissing(
                    "opengl32.dll not found inside Mesa3D runtime folder".to_string(),
                ));
            }
            let driver = match entry.config.backend {
                GraphicsBackend::MesaOpenGlLlvmPipe => "llvmpipe",
                GraphicsBackend::MesaOpenGlD3d12 => "d3d12",
                GraphicsBackend::MesaOpenGlZink => "zink",
                _ => "llvmpipe",
            };
            env_vars.insert("GALLIUM_DRIVER".to_string(), driver.to_string());
            env_vars.insert("LP_NUM_THREADS".to_string(), threads.to_string());
            if let Some((gl, glsl)) = entry.config.gl_version.env_pair() {
                env_vars.insert("MESA_GL_VERSION_OVERRIDE".to_string(), gl.to_string());
                env_vars.insert("MESA_GLSL_VERSION_OVERRIDE".to_string(), glsl.to_string());
            }
            if entry.config.enable_shader_cache {
                env_vars.insert(
                    "MESA_SHADER_CACHE_DIR".to_string(),
                    app_cache.display().to_string(),
                );
            }
        }
        GraphicsBackend::MesaVulkanLavapipe => {
            let rt_root = storage::runtime_dir(RuntimeId::Mesa3d);
            let icd = find_file_matching(&rt_root, "lvp_icd.x86_64.json", None)
                .or_else(|| find_file_matching(&rt_root, "lvp_icd.json", None));
            let Some(icd_path) = icd else {
                return Err(LaunchError::RuntimeMissing(
                    "Mesa3D Lavapipe ICD (lvp_icd.x86_64.json) not found — download Mesa3D in Runtimes".to_string(),
                ));
            };
            let s = icd_path.display().to_string();
            env_vars.insert("VK_ICD_FILENAMES".to_string(), s.clone());
            env_vars.insert("VK_DRIVER_FILES".to_string(), s);
            env_vars.insert("LP_NUM_THREADS".to_string(), threads.to_string());
        }
        GraphicsBackend::Dxvk => {
            let rt_root = storage::runtime_dir(RuntimeId::Dxvk);
            if !rt_root.exists() {
                return Err(LaunchError::RuntimeMissing(
                    RuntimeId::Dxvk.label().to_string(),
                ));
            }
            let dx_arch = if arch_is_x86 { "x32" } else { "x64" };
            let mut copied = 0usize;
            for dll in [
                "d3d8.dll",
                "d3d9.dll",
                "d3d10core.dll",
                "d3d11.dll",
                "dxgi.dll",
            ] {
                if let Some(src) = find_file_matching(&rt_root, dll, Some(dx_arch)) {
                    copy_tracked(&src, &app_dir, &mut entry.deployed_files)?;
                    copied += 1;
                }
            }
            if copied == 0 {
                return Err(LaunchError::RuntimeFilesMissing(
                    "DXVK DLLs not found inside runtime folder".to_string(),
                ));
            }
            if entry.config.enable_shader_cache {
                env_vars.insert("DXVK_STATE_CACHE".to_string(), "1".to_string());
                env_vars.insert(
                    "DXVK_STATE_CACHE_PATH".to_string(),
                    app_cache.display().to_string(),
                );
            }
            if entry.config.show_dxvk_hud {
                env_vars.insert("DXVK_HUD".to_string(), "fps,devinfo,api".to_string());
            }
        }
        GraphicsBackend::Vkd3dProton => {
            let rt_root = storage::runtime_dir(RuntimeId::Vkd3dProton);
            if !rt_root.exists() {
                return Err(LaunchError::RuntimeMissing(
                    RuntimeId::Vkd3dProton.label().to_string(),
                ));
            }
            let dx_arch = if arch_is_x86 { "x86" } else { "x64" };
            let mut copied = 0usize;
            for dll in ["d3d12.dll", "d3d12core.dll"] {
                if let Some(src) = find_file_matching(&rt_root, dll, Some(dx_arch)) {
                    copy_tracked(&src, &app_dir, &mut entry.deployed_files)?;
                    copied += 1;
                }
            }
            if copied == 0 {
                return Err(LaunchError::RuntimeFilesMissing(
                    "vkd3d-proton DLLs not found inside runtime folder".to_string(),
                ));
            }
            if entry.config.enable_shader_cache {
                env_vars.insert(
                    "VKD3D_SHADER_CACHE_PATH".to_string(),
                    app_cache.display().to_string(),
                );
            }
        }
    }

    // Optional Windows app-compat layers & high-perf GPU preference.
    if entry.config.disable_fullscreen_opt {
        env_vars.insert(
            "__COMPAT_LAYER".to_string(),
            "DISABLEDXMAXIMIZEDWINDOWEDMODE".to_string(),
        );
    }
    #[cfg(windows)]
    if entry.config.request_high_perf_gpu {
        let _ = set_windows_gpu_preference(&entry.exe_path);
    }

    // User custom env vars override defaults cleanly.
    for (k, v) in &entry.config.extra_env {
        if !k.trim().is_empty() {
            env_vars.insert(k.trim().to_string(), v.clone());
        }
    }

    let work_dir = entry.config.working_dir_override.clone().unwrap_or(app_dir);

    let _ = storage::ensure_dirs();
    let log_path = storage::logs_dir().join(format!("{}.log", entry.id));
    let mut log_header = format!(
        "=== Support Anything Launch Log ===\nApp: {}\nExe: {}\nBackend: {}\nDeployed DLLs: {}\nEnv:\n",
        entry.name,
        entry.exe_path.display(),
        entry.config.backend.label(),
        entry.deployed_files.len(),
    );
    for (k, v) in &env_vars {
        log_header.push_str(&format!("  {k}={v}\n"));
    }
    log_header.push_str("=== Output ===\n");
    let _ = std::fs::write(&log_path, &log_header);

    let mut cmd = Command::new(&entry.exe_path);
    cmd.current_dir(&work_dir);
    for (k, v) in &env_vars {
        cmd.env(k, v);
    }
    for arg in split_args(&entry.config.extra_args) {
        cmd.arg(arg);
    }

    if let Ok(log_file) = std::fs::OpenOptions::new().append(true).open(&log_path)
        && let Ok(log_err) = log_file.try_clone()
    {
        cmd.stdout(Stdio::from(log_file));
        cmd.stderr(Stdio::from(log_err));
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let flag = match entry.config.priority {
            PriorityLevel::Normal => 0x0000_0020, // NORMAL_PRIORITY_CLASS
            PriorityLevel::AboveNormal => 0x0000_8000, // ABOVE_NORMAL_PRIORITY_CLASS
            PriorityLevel::High => 0x0000_0080,   // HIGH_PRIORITY_CLASS
        };
        cmd.creation_flags(flag);
    }

    let child = cmd.spawn()?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    entry.last_launched_unix = Some(now);
    entry.launch_count = entry.launch_count.saturating_add(1);
    entry.last_log_path = Some(log_path.clone());

    let deployed_count = entry.deployed_files.len();
    let env_summary = env_vars.into_iter().collect();
    Ok(LaunchOutcome {
        child,
        log_path,
        deployed_count,
        env_summary,
    })
}

/// Opens the folder containing the executable in Windows Explorer.
pub fn open_file_location(exe_path: &Path) -> Result<(), std::io::Error> {
    #[cfg(windows)]
    {
        Command::new("explorer.exe")
            .arg(format!("/select,{}", exe_path.display()))
            .spawn()?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = exe_path;
        Ok(())
    }
}

/// Creates a real Windows Desktop `.lnk` shortcut that launches via `support-anything.exe --launch <id>`
/// while preserving the app/game's original `.exe` icon!
pub fn create_desktop_shortcut(entry: &AppEntry, launcher_exe: &Path) -> Result<PathBuf, String> {
    #[cfg(windows)]
    {
        let profile =
            std::env::var("USERPROFILE").map_err(|_| "USERPROFILE not set".to_string())?;
        let desktop = PathBuf::from(profile).join("Desktop");
        let safe_name: String = entry
            .name
            .chars()
            .filter(|c| !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
            .collect();
        let lnk_path = desktop.join(format!("{} (Support Anything).lnk", safe_name.trim()));
        let esc = |s: &str| s.replace('\'', "''");
        let work_dir = entry
            .exe_path
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let script = format!(
            "$ws = New-Object -ComObject WScript.Shell; \
             $s = $ws.CreateShortcut('{}'); \
             $s.TargetPath = '{}'; \
             $s.Arguments = '--launch {}'; \
             $s.WorkingDirectory = '{}'; \
             $s.IconLocation = '{},0'; \
             $s.Description = 'Launch {} with Support Anything ({})'; \
             $s.Save()",
            esc(&lnk_path.display().to_string()),
            esc(&launcher_exe.display().to_string()),
            esc(&entry.id),
            esc(&work_dir),
            esc(&entry.exe_path.display().to_string()),
            esc(&entry.name),
            esc(entry.config.backend.short_badge()),
        );
        let status = Command::new("powershell.exe")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
            .status()
            .map_err(|e| format!("Failed to create shortcut: {e}"))?;
        if status.success() {
            Ok(lnk_path)
        } else {
            Err("PowerShell shortcut creation returned non-zero status".to_string())
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (entry, launcher_exe);
        Err("Desktop shortcuts are Windows-only".to_string())
    }
}

#[cfg(windows)]
fn set_windows_gpu_preference(exe_path: &Path) -> Result<(), String> {
    let val = format!("{}|GpuPreference=2;", exe_path.display());
    let _ = val;
    let status = Command::new("reg.exe")
        .args([
            "add",
            r"HKCU\Software\Microsoft\DirectX\UserGpuPreferences",
            "/v",
            &exe_path.display().to_string(),
            "/t",
            "REG_SZ",
            "/d",
            "GpuPreference=2;",
            "/f",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("reg.exe exited non-zero".to_string())
    }
}

/// Simple quote-aware CLI argument splitter.
pub fn split_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in raw.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => {
                if !cur.is_empty() {
                    args.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        args.push(cur);
    }
    args
}
