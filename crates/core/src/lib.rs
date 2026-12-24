//! `support-anything-core`: PE binary analyzer, Windows PC capability probe,
//! compatibility diagnostics, anti-cheat protection, safe DLL deployer, and launcher.

pub mod diagnose;
pub mod icon;
pub mod launcher;
pub mod models;
pub mod pe;
pub mod probe;
pub mod storage;

pub use diagnose::{diagnose_app, find_missing_dlls};
pub use icon::extract_and_cache_icon;
pub use launcher::{
    LaunchError, LaunchOutcome, create_desktop_shortcut, launch_app, open_file_location,
    restore_original_files, split_args,
};
pub use models::{
    AppEntry, AppSettings, DiagnosticItem, DiagnosticReport, GlVersionOverride, GpuInfo,
    GraphicsBackend, LaunchConfig, Library, PcCapabilities, PeArch, PeInfo, PriorityLevel,
    RuntimeId, Severity,
};
pub use pe::analyze_exe;
pub use probe::{parse_gl_major_minor, probe_pc};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    #[test]
    fn gl_version_parser_handles_intel_strings() {
        assert_eq!(
            parse_gl_major_minor("4.0.0 - Build 10.18.10.5161"),
            Some((4, 0))
        );
        assert_eq!(parse_gl_major_minor("4.6.0 NVIDIA 560.94"), Some((4, 6)));
        assert_eq!(parse_gl_major_minor("invalid"), None);
    }

    #[test]
    fn blender_4_on_hd4000_recommends_mesa_llvmpipe() {
        let fake_exe = std::env::temp_dir().join("Blender 4.2_test_fake.exe");
        let _ = std::fs::write(&fake_exe, b"MZ");
        let entry = AppEntry {
            id: "test-blender".to_string(),
            name: "Blender 4.2".to_string(),
            exe_path: fake_exe.clone(),
            config: LaunchConfig::default(),
            deployed_files: Vec::new(),
            last_launched_unix: None,
            launch_count: 0,
            last_exit_code: None,
            last_log_path: None,
            icon_cache_path: None,
            pe_info: Some(PeInfo {
                arch: Some(PeArch::X64),
                uses_opengl: true,
                ..Default::default()
            }),
            last_report: None,
        };
        let pc = PcCapabilities {
            opengl_version: Some("4.0.0 - Build 10.18.10.5161".to_string()),
            opengl_major_minor: Some((4, 0)),
            vcredist_x64_installed: true,
            ..Default::default()
        };
        let report = diagnose_app(&entry, &pc, &BTreeSet::new());
        let _ = std::fs::remove_file(&fake_exe);
        assert_eq!(
            report.recommended_backend,
            GraphicsBackend::MesaOpenGlLlvmPipe
        );
        assert_eq!(report.recommended_gl_version, GlVersionOverride::Gl45);
        assert!(report.needed_runtimes.contains(&RuntimeId::Mesa3d));
        assert!(!report.anti_cheat_blocked);
    }

    #[test]
    fn missing_exe_reports_blocked_cleanly() {
        let entry = AppEntry {
            id: "missing".to_string(),
            name: "Missing App".to_string(),
            exe_path: PathBuf::from(r"C:\DefinitelyDoesNotExist\nope.exe"),
            config: LaunchConfig::default(),
            deployed_files: Vec::new(),
            last_launched_unix: None,
            launch_count: 0,
            last_exit_code: None,
            last_log_path: None,
            icon_cache_path: None,
            pe_info: None,
            last_report: None,
        };
        let report = diagnose_app(&entry, &PcCapabilities::default(), &BTreeSet::new());
        assert_eq!(report.badge_label(), "BLOCKED");
    }

    #[test]
    fn anti_cheat_blocks_dll_injection() {
        let fake_exe = std::env::temp_dir().join("ac_test_fake.exe");
        let _ = std::fs::write(&fake_exe, b"MZ");
        let entry = AppEntry {
            id: "ac-game".to_string(),
            name: "Competitive Game".to_string(),
            exe_path: fake_exe.clone(),
            config: LaunchConfig::default(),
            deployed_files: Vec::new(),
            last_launched_unix: None,
            launch_count: 0,
            last_exit_code: None,
            last_log_path: None,
            icon_cache_path: None,
            pe_info: Some(PeInfo {
                arch: Some(PeArch::X64),
                uses_dx11: true,
                anti_cheat_hits: vec!["EasyAntiCheat".to_string()],
                ..Default::default()
            }),
            last_report: None,
        };
        let pc = PcCapabilities::default();
        let report = diagnose_app(&entry, &pc, &BTreeSet::new());
        let _ = std::fs::remove_file(&fake_exe);
        assert!(report.anti_cheat_blocked);
        assert_eq!(report.badge_label(), "PROTECTED");
        assert_eq!(report.recommended_backend, GraphicsBackend::Native);
    }

    #[test]
    fn split_args_handles_quotes() {
        assert_eq!(
            split_args(r#"-dx11 --name "My Game" -windowed"#),
            vec!["-dx11", "--name", "My Game", "-windowed"]
        );
    }

    #[test]
    fn library_storage_roundtrip() {
        let tmp = std::env::temp_dir().join("support_anything_lib_test.json");
        let mut lib = Library::default();
        lib.apps.push(AppEntry {
            id: "a1".to_string(),
            name: "Demo".to_string(),
            exe_path: PathBuf::from(r"C:\Demo\demo.exe"),
            config: LaunchConfig::default(),
            deployed_files: Vec::new(),
            last_launched_unix: None,
            launch_count: 2,
            last_exit_code: Some(0),
            last_log_path: None,
            icon_cache_path: None,
            pe_info: None,
            last_report: None,
        });
        storage::save_library_to(&lib, &tmp).expect("save ok");
        let loaded = storage::load_library_from(&tmp);
        assert_eq!(loaded.apps.len(), 1);
        assert_eq!(loaded.apps[0].name, "Demo");
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn real_system_probe_runs_without_panicking() {
        let pc = probe_pc();
        assert!(pc.logical_cores >= 1);
        assert!(pc.total_ram_mb > 0);
    }
}
