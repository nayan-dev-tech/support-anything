//! `support-anything` — Ultra-fast pure-Rust Windows compatibility launcher & optimizer.

mod app;
mod theme;

use support_anything_core::{analyze_exe, diagnose_app, launch_app, probe_pc, storage};
use support_anything_runtimes::detect_installed_runtimes;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if let Some(first) = args.first().map(String::as_str) {
        match first {
            "--version" | "-V" => {
                println!("support-anything {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--help" | "-h" => {
                println!(
                    "Support Anything {} — Windows Compatibility & Optimization Launcher (Rust)\n\
                     Usage:\n  \
                       support-anything                  Open desktop gaming UI\n  \
                       support-anything --probe          Print real PC hardware & API capabilities\n  \
                       support-anything --scan <exe>     Analyze executable APIs, DLLs & anti-cheat\n  \
                       support-anything --launch <id>    Launch a library app headlessly (Desktop shortcut)\n  \
                       support-anything --version",
                    env!("CARGO_PKG_VERSION")
                );
                return;
            }
            "--probe" => {
                let pc = probe_pc();
                match serde_json::to_string_pretty(&pc) {
                    Ok(s) => println!("{s}"),
                    Err(e) => eprintln!("JSON error: {e}"),
                }
                return;
            }
            "--scan" => {
                let Some(path_str) = args.get(1) else {
                    eprintln!("Usage: support-anything --scan <path-to-exe>");
                    std::process::exit(2);
                };
                let path = std::path::PathBuf::from(path_str);
                let pc = probe_pc();
                let runtimes = detect_installed_runtimes();
                let pe = analyze_exe(&path);
                let entry = support_anything_core::AppEntry {
                    id: "cli_scan".to_string(),
                    name: path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("App")
                        .to_string(),
                    exe_path: path,
                    config: support_anything_core::LaunchConfig::default(),
                    deployed_files: Vec::new(),
                    last_launched_unix: None,
                    launch_count: 0,
                    last_exit_code: None,
                    last_log_path: None,
                    icon_cache_path: None,
                    pe_info: Some(pe),
                    last_report: None,
                };
                let report = diagnose_app(&entry, &pc, &runtimes);
                println!("=== Scan: {} ===", entry.name);
                if let Some(p) = &entry.pe_info {
                    println!(
                        "Arch: {} | Detected APIs: {:?}",
                        p.arch.map_or("Unknown", |a| a.label()),
                        p.detected_apis()
                    );
                }
                println!(
                    "Status: {} | Recommended Backend: {}",
                    report.badge_label(),
                    report.recommended_backend.label()
                );
                for item in &report.items {
                    println!("  [{:?}] {} — {}", item.severity, item.title, item.detail);
                    if let Some(hint) = &item.fix_hint {
                        println!("         Fix: {hint}");
                    }
                }
                return;
            }
            "--launch" => {
                let Some(id) = args.get(1) else {
                    eprintln!("Usage: support-anything --launch <app-id>");
                    std::process::exit(2);
                };
                let mut lib = storage::load_library();
                let pc = probe_pc();
                let Some(idx) = lib.apps.iter().position(|a| a.id == *id) else {
                    eprintln!("App ID not found in library: {id}");
                    std::process::exit(1);
                };
                match launch_app(&mut lib.apps[idx], &pc) {
                    Ok(out) => {
                        let _ = storage::save_library(&lib);
                        std::mem::drop(out.child);
                    }
                    Err(e) => {
                        eprintln!("Launch failed: {e}");
                        std::process::exit(1);
                    }
                }
                return;
            }
            _ => {}
        }
    }

    let wgpu_setup = eframe::egui_wgpu::WgpuConfiguration {
        wgpu_setup: eframe::egui_wgpu::WgpuSetup::CreateNew(
            eframe::egui_wgpu::WgpuSetupCreateNew {
                instance_descriptor: wgpu::InstanceDescriptor {
                    backends: wgpu::Backends::PRIMARY | wgpu::Backends::GL,
                    ..wgpu::InstanceDescriptor::new_without_display_handle()
                },
                power_preference: wgpu::PowerPreference::LowPower,
                device_descriptor: std::sync::Arc::new(|adapter| wgpu::DeviceDescriptor {
                    label: Some("support_anything_device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                        .using_resolution(adapter.limits()),
                    experimental_features: wgpu::ExperimentalFeatures::disabled(),
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                    trace: wgpu::Trace::Off,
                }),
                ..eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle()
            },
        ),
        ..Default::default()
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Support Anything")
            .with_inner_size([1180.0, 720.0])
            .with_min_inner_size([840.0, 520.0])
            .with_drag_and_drop(true),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: wgpu_setup,
        ..Default::default()
    };

    if let Err(err) = eframe::run_native(
        "Support Anything",
        options,
        Box::new(|cc| Ok(Box::new(app::SupportAnythingApp::new(cc)))),
    ) {
        eprintln!("Failed to launch Support Anything: {err}");
        std::process::exit(1);
    }
}
