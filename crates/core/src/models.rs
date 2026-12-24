//! Core data models for Support Anything.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Selectable graphics backend / translation mode per application or game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GraphicsBackend {
    /// Launch directly using Windows & GPU driver defaults (no translation DLLs).
    #[default]
    Native,
    /// OpenGL via Mesa3D `llvmpipe` CPU software rasterizer (enables GL 4.0–4.6 on legacy GPUs like Intel HD 4000!).
    MesaOpenGlLlvmPipe,
    /// OpenGL via Mesa3D `d3d12` Gallium driver (OpenGL-on-DirectX 12).
    MesaOpenGlD3d12,
    /// OpenGL via Mesa3D `zink` (OpenGL-on-Vulkan).
    MesaOpenGlZink,
    /// Vulkan 1.3+/1.4 via Mesa3D `lvp` (Lavapipe software ICD — zero game-folder changes!).
    MesaVulkanLavapipe,
    /// DirectX 8/9/10/11 -> Vulkan translation via DXVK.
    Dxvk,
    /// DirectX 12 -> Vulkan translation via vkd3d-proton.
    Vkd3dProton,
}

impl GraphicsBackend {
    pub const ALL: &'static [Self] = &[
        Self::Native,
        Self::MesaOpenGlLlvmPipe,
        Self::MesaOpenGlD3d12,
        Self::MesaOpenGlZink,
        Self::MesaVulkanLavapipe,
        Self::Dxvk,
        Self::Vkd3dProton,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Native => "Native (System Default)",
            Self::MesaOpenGlLlvmPipe => "OpenGL 4.x — Mesa LLVMpipe (CPU Fallback)",
            Self::MesaOpenGlD3d12 => "OpenGL 4.x — Mesa GL-on-D3D12",
            Self::MesaOpenGlZink => "OpenGL 4.x — Mesa Zink (GL-on-Vulkan)",
            Self::MesaVulkanLavapipe => "Vulkan 1.3+ — Mesa Lavapipe (CPU ICD)",
            Self::Dxvk => "DirectX 8/9/10/11 -> Vulkan (DXVK)",
            Self::Vkd3dProton => "DirectX 12 -> Vulkan (vkd3d-proton)",
        }
    }

    pub fn short_badge(self) -> &'static str {
        match self {
            Self::Native => "NATIVE",
            Self::MesaOpenGlLlvmPipe => "GL-LLVM",
            Self::MesaOpenGlD3d12 => "GL-DX12",
            Self::MesaOpenGlZink => "GL-ZINK",
            Self::MesaVulkanLavapipe => "VK-LVP",
            Self::Dxvk => "DXVK",
            Self::Vkd3dProton => "VKD3D",
        }
    }

    pub fn required_runtime(self) -> Option<RuntimeId> {
        match self {
            Self::Native => None,
            Self::MesaOpenGlLlvmPipe
            | Self::MesaOpenGlD3d12
            | Self::MesaOpenGlZink
            | Self::MesaVulkanLavapipe => Some(RuntimeId::Mesa3d),
            Self::Dxvk => Some(RuntimeId::Dxvk),
            Self::Vkd3dProton => Some(RuntimeId::Vkd3dProton),
        }
    }

    pub fn deploys_dlls_to_app_dir(self) -> bool {
        matches!(
            self,
            Self::MesaOpenGlLlvmPipe
                | Self::MesaOpenGlD3d12
                | Self::MesaOpenGlZink
                | Self::Dxvk
                | Self::Vkd3dProton
        )
    }

    pub fn supports_gl_override(self) -> bool {
        matches!(
            self,
            Self::MesaOpenGlLlvmPipe | Self::MesaOpenGlD3d12 | Self::MesaOpenGlZink
        )
    }
}

/// Optional target API version override for OpenGL / DirectX / Vulkan hints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GlVersionOverride {
    #[default]
    Auto,
    Gl33,
    Gl40,
    Gl41,
    Gl42,
    Gl43,
    Gl44,
    Gl45,
    Gl46,
}

impl GlVersionOverride {
    pub const ALL: &'static [Self] = &[
        Self::Auto,
        Self::Gl33,
        Self::Gl40,
        Self::Gl41,
        Self::Gl42,
        Self::Gl43,
        Self::Gl44,
        Self::Gl45,
        Self::Gl46,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (Latest Supported)",
            Self::Gl33 => "OpenGL 3.3",
            Self::Gl40 => "OpenGL 4.0",
            Self::Gl41 => "OpenGL 4.1",
            Self::Gl42 => "OpenGL 4.2",
            Self::Gl43 => "OpenGL 4.3",
            Self::Gl44 => "OpenGL 4.4",
            Self::Gl45 => "OpenGL 4.5",
            Self::Gl46 => "OpenGL 4.6",
        }
    }

    pub fn env_pair(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Auto => None,
            Self::Gl33 => Some(("3.3", "330")),
            Self::Gl40 => Some(("4.0", "400")),
            Self::Gl41 => Some(("4.1", "410")),
            Self::Gl42 => Some(("4.2", "420")),
            Self::Gl43 => Some(("4.3", "430")),
            Self::Gl44 => Some(("4.4", "440")),
            Self::Gl45 => Some(("4.5", "450")),
            Self::Gl46 => Some(("4.6", "460")),
        }
    }
}

/// Process CPU priority class override.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PriorityLevel {
    #[default]
    Normal,
    AboveNormal,
    High,
}

impl PriorityLevel {
    pub const ALL: &'static [Self] = &[Self::Normal, Self::AboveNormal, Self::High];

    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal (Safe Default)",
            Self::AboveNormal => "Above Normal (+Responsiveness)",
            Self::High => "High (Max CPU Priority)",
        }
    }
}

/// Official open-source compatibility runtimes managed by `support-anything-runtimes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RuntimeId {
    Mesa3d,
    Dxvk,
    Vkd3dProton,
    VcRedistX64,
}

impl RuntimeId {
    pub const ALL: &'static [Self] = &[
        Self::Mesa3d,
        Self::Dxvk,
        Self::Vkd3dProton,
        Self::VcRedistX64,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Mesa3d => "Mesa3D for Windows (OpenGL 4.6 + Vulkan Lavapipe)",
            Self::Dxvk => "DXVK (DirectX 8/9/10/11 -> Vulkan)",
            Self::Vkd3dProton => "vkd3d-proton (DirectX 12 -> Vulkan)",
            Self::VcRedistX64 => "Visual C++ 2015–2022 Redistributable (x64)",
        }
    }

    pub fn license(self) -> &'static str {
        match self {
            Self::Mesa3d => "MIT (pal1000/mesa-dist-win)",
            Self::Dxvk => "Zlib (doitsujin/dxvk)",
            Self::Vkd3dProton => "LGPL-2.1 (HansKristian-Work/vkd3d-proton)",
            Self::VcRedistX64 => "Microsoft Redistributable (official download)",
        }
    }

    pub fn folder_name(self) -> &'static str {
        match self {
            Self::Mesa3d => "mesa3d",
            Self::Dxvk => "dxvk",
            Self::Vkd3dProton => "vkd3d-proton",
            Self::VcRedistX64 => "vcredist",
        }
    }
}

/// Per-app launch & optimization settings edited in the right-side panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchConfig {
    pub backend: GraphicsBackend,
    pub gl_version: GlVersionOverride,
    pub priority: PriorityLevel,
    /// `0` = auto (all logical threads).
    pub llvmpipe_threads: u32,
    pub enable_shader_cache: bool,
    pub show_dxvk_hud: bool,
    pub disable_fullscreen_opt: bool,
    pub request_high_perf_gpu: bool,
    pub extra_args: String,
    pub extra_env: BTreeMap<String, String>,
    pub working_dir_override: Option<PathBuf>,
}

impl Default for LaunchConfig {
    fn default() -> Self {
        Self {
            backend: GraphicsBackend::Native,
            gl_version: GlVersionOverride::Auto,
            priority: PriorityLevel::Normal,
            llvmpipe_threads: 0,
            enable_shader_cache: true,
            show_dxvk_hud: false,
            disable_fullscreen_opt: false,
            request_high_perf_gpu: true,
            extra_args: String::new(),
            extra_env: BTreeMap::new(),
            working_dir_override: None,
        }
    }
}

/// An executable added to the user's Support Anything library.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub exe_path: PathBuf,
    pub config: LaunchConfig,
    /// Compatibility DLL files deployed by Support Anything (tracked for 1-click Restore).
    #[serde(default)]
    pub deployed_files: Vec<PathBuf>,
    #[serde(default)]
    pub last_launched_unix: Option<u64>,
    #[serde(default)]
    pub launch_count: u64,
    #[serde(default)]
    pub last_exit_code: Option<i32>,
    #[serde(default)]
    pub last_log_path: Option<PathBuf>,
    #[serde(default)]
    pub icon_cache_path: Option<PathBuf>,
    #[serde(default)]
    pub pe_info: Option<PeInfo>,
    #[serde(default)]
    pub last_report: Option<DiagnosticReport>,
}

/// Global user preferences persisted alongside the library.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    /// If true, single left-click launches immediately. Default false (single click selects, double click or PLAY button launches).
    pub single_click_launch: bool,
    pub auto_diagnose_on_add: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            single_click_launch: false,
            auto_diagnose_on_add: true,
        }
    }
}

/// Persisted root library JSON file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Library {
    pub apps: Vec<AppEntry>,
    #[serde(default)]
    pub settings: AppSettings,
    #[serde(default)]
    pub installed_runtime_versions: BTreeMap<RuntimeId, String>,
}

/// Target executable architecture from PE header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PeArch {
    X86,
    X64,
    Arm64,
    Unknown(u16),
}

impl PeArch {
    pub fn label(self) -> &'static str {
        match self {
            Self::X86 => "32-bit (x86)",
            Self::X64 => "64-bit (x64)",
            Self::Arm64 => "ARM64",
            Self::Unknown(_) => "Unknown",
        }
    }
}

/// Parsed metadata & graphics API imports of a Windows `.exe`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PeInfo {
    pub arch: Option<PeArch>,
    pub is_gui: bool,
    pub imports: Vec<String>,
    pub delay_imports: Vec<String>,
    pub uses_opengl: bool,
    pub uses_vulkan: bool,
    pub uses_dx12: bool,
    pub uses_dx11: bool,
    pub uses_dx10: bool,
    pub uses_dx9: bool,
    pub uses_dx8: bool,
    pub uses_vcredist_2015_plus: bool,
    pub uses_vcredist_2013: bool,
    pub uses_vcredist_2012: bool,
    pub uses_vcredist_2010: bool,
    pub anti_cheat_hits: Vec<String>,
    pub parse_warning: Option<String>,
}

impl PeInfo {
    pub fn all_imports(&self) -> impl Iterator<Item = &str> {
        self.imports
            .iter()
            .chain(self.delay_imports.iter())
            .map(String::as_str)
    }

    pub fn detected_apis(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.uses_dx12 {
            out.push("DX12");
        }
        if self.uses_dx11 {
            out.push("DX11");
        }
        if self.uses_dx10 {
            out.push("DX10");
        }
        if self.uses_dx9 {
            out.push("DX9");
        }
        if self.uses_dx8 {
            out.push("DX8");
        }
        if self.uses_vulkan {
            out.push("Vulkan");
        }
        if self.uses_opengl {
            out.push("OpenGL");
        }
        out
    }

    pub fn is_anti_cheat_protected(&self) -> bool {
        !self.anti_cheat_hits.is_empty()
    }
}

/// GPU adapter info probed via DXGI.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GpuInfo {
    pub name: String,
    pub dedicated_vram_mb: u64,
    pub shared_vram_mb: u64,
    pub vendor_id: u32,
    pub device_id: u32,
    pub is_software: bool,
}

/// Real capabilities probed from the current Windows PC.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PcCapabilities {
    pub os_name: String,
    pub os_build: String,
    pub cpu_name: String,
    pub logical_cores: u32,
    pub has_sse42: bool,
    pub has_avx: bool,
    pub has_avx2: bool,
    pub total_ram_mb: u64,
    pub available_ram_mb: u64,
    pub gpus: Vec<GpuInfo>,
    pub opengl_version: Option<String>,
    pub opengl_major_minor: Option<(u32, u32)>,
    pub opengl_renderer: Option<String>,
    pub opengl_vendor: Option<String>,
    pub vulkan_loader_present: bool,
    pub vulkan_api_version: Option<String>,
    pub vulkan_hardware_devices: u32,
    pub dx11_feature_level: Option<String>,
    pub dx12_supported: bool,
    pub vcredist_x64_installed: bool,
    pub vcredist_x86_installed: bool,
    pub vcredist_x64_version: Option<String>,
    pub dotnet_desktop_installed: bool,
}

impl PcCapabilities {
    pub fn primary_gpu_name(&self) -> &str {
        self.gpus
            .iter()
            .find(|g| !g.is_software)
            .or_else(|| self.gpus.first())
            .map_or("Unknown GPU", |g| g.name.as_str())
    }

    pub fn supports_hardware_vulkan(&self) -> bool {
        self.vulkan_loader_present && self.vulkan_hardware_devices > 0
    }

    pub fn supports_opengl_at_least(&self, major: u32, minor: u32) -> bool {
        self.opengl_major_minor
            .is_some_and(|(maj, min)| (maj, min) >= (major, minor))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Severity {
    Ok,
    Info,
    Warning,
    Missing,
    Blocked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticItem {
    pub severity: Severity,
    pub title: String,
    pub detail: String,
    pub fix_hint: Option<String>,
}

/// Complete compatibility report for an [`AppEntry`] on this PC.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DiagnosticReport {
    pub overall: Option<Severity>,
    pub items: Vec<DiagnosticItem>,
    pub missing_dlls: Vec<String>,
    pub recommended_backend: GraphicsBackend,
    pub recommended_gl_version: GlVersionOverride,
    pub needed_runtimes: Vec<RuntimeId>,
    pub anti_cheat_blocked: bool,
}

impl DiagnosticReport {
    pub fn worst_severity(&self) -> Severity {
        self.items
            .iter()
            .map(|i| i.severity)
            .max()
            .unwrap_or(Severity::Ok)
    }

    pub fn badge_label(&self) -> &'static str {
        if self.anti_cheat_blocked {
            return "PROTECTED";
        }
        match self.worst_severity() {
            Severity::Ok | Severity::Info => "READY",
            Severity::Warning => "OPTIMIZE",
            Severity::Missing => "NEEDS FIX",
            Severity::Blocked => "BLOCKED",
        }
    }
}
