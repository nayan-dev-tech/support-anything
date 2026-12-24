//! Main premium gaming UI for **Support Anything**.

use crate::theme;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::{SystemTime, UNIX_EPOCH};
use support_anything_core::{
    AppEntry, GlVersionOverride, GraphicsBackend, LaunchConfig, Library, PcCapabilities,
    PriorityLevel, RuntimeId, analyze_exe, create_desktop_shortcut, diagnose_app,
    extract_and_cache_icon, launch_app, open_file_location, probe_pc, restore_original_files,
    storage,
};
use support_anything_runtimes::{
    DownloadProgress, detect_installed_runtimes, download_and_install, uninstall_runtime,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Library,
    Runtimes,
    System,
}

pub struct SupportAnythingApp {
    lib: Library,
    pc: PcCapabilities,
    installed_runtimes: BTreeSet<RuntimeId>,
    selected_id: Option<String>,
    tab: Tab,
    search_query: String,
    status_toast: String,
    icon_textures: HashMap<String, egui::TextureHandle>,
    dl_rx: Option<Receiver<DownloadProgress>>,
    dl_state: Option<DownloadProgress>,
    show_log_modal: Option<(String, String)>,
}

impl SupportAnythingApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply_gaming_theme(&cc.egui_ctx);
        let mut lib = storage::load_library();
        let pc = probe_pc();
        let installed_runtimes = detect_installed_runtimes();

        // Refresh diagnostics against current PC & installed runtimes on startup.
        for app in &mut lib.apps {
            if app.pe_info.is_none() && app.exe_path.exists() {
                app.pe_info = Some(analyze_exe(&app.exe_path));
            }
            app.last_report = Some(diagnose_app(app, &pc, &installed_runtimes));
        }

        let selected_id = lib.apps.first().map(|a| a.id.clone());
        let status_toast = format!(
            "PC scanned: {} · GL {} · {}",
            pc.primary_gpu_name(),
            pc.opengl_major_minor
                .map_or("N/A".to_string(), |(a, b)| format!("{a}.{b}")),
            if pc.supports_hardware_vulkan() {
                "Vulkan Ready"
            } else {
                "No Hardware Vulkan (CPU ICD Available)"
            }
        );

        let mut app = Self {
            lib,
            pc,
            installed_runtimes,
            selected_id,
            tab: Tab::Library,
            search_query: String::new(),
            status_toast,
            icon_textures: HashMap::new(),
            dl_rx: None,
            dl_state: None,
            show_log_modal: None,
        };
        app.preload_icons(&cc.egui_ctx);
        app
    }

    fn preload_icons(&mut self, ctx: &egui::Context) {
        for entry in &mut self.lib.apps {
            if entry.icon_cache_path.is_none() && entry.exe_path.exists() {
                entry.icon_cache_path = extract_and_cache_icon(&entry.exe_path, &entry.id);
            }
            if !self.icon_textures.contains_key(&entry.id)
                && let Some(path) = &entry.icon_cache_path
                && let Ok(img) = image::open(path)
            {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let tex = ctx.load_texture(
                    format!("icon_{}", entry.id),
                    egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()),
                    egui::TextureOptions::LINEAR,
                );
                self.icon_textures.insert(entry.id.clone(), tex);
            }
        }
    }

    fn save(&self) {
        let _ = storage::save_library(&self.lib);
    }

    fn refresh_all_diagnostics(&mut self) {
        self.installed_runtimes = detect_installed_runtimes();
        for app in &mut self.lib.apps {
            app.last_report = Some(diagnose_app(app, &self.pc, &self.installed_runtimes));
        }
        self.save();
    }

    fn add_exe_path(&mut self, exe_path: PathBuf, ctx: &egui::Context) {
        if !exe_path.exists() {
            self.status_toast = format!("File not found: {}", exe_path.display());
            return;
        }
        if let Some(existing) = self.lib.apps.iter().find(|a| {
            a.exe_path
                .to_string_lossy()
                .eq_ignore_ascii_case(&exe_path.to_string_lossy())
        }) {
            self.selected_id = Some(existing.id.clone());
            self.status_toast = format!("Already in library: {}", existing.name);
            return;
        }
        let stem = exe_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("App")
            .to_string();
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let id = format!(
            "{}_{}",
            stem.chars()
                .filter(char::is_ascii_alphanumeric)
                .take(16)
                .collect::<String>()
                .to_ascii_lowercase(),
            now_ms % 1_000_000
        );
        let pe = analyze_exe(&exe_path);
        let icon_cache_path = extract_and_cache_icon(&exe_path, &id);
        let mut entry = AppEntry {
            id: id.clone(),
            name: stem,
            exe_path,
            config: LaunchConfig::default(),
            deployed_files: Vec::new(),
            last_launched_unix: None,
            launch_count: 0,
            last_exit_code: None,
            last_log_path: None,
            icon_cache_path,
            pe_info: Some(pe),
            last_report: None,
        };
        let report = diagnose_app(&entry, &self.pc, &self.installed_runtimes);
        entry.last_report = Some(report.clone());
        let msg = format!("Added '{}' — {}", entry.name, report.badge_label());
        self.lib.apps.push(entry);
        self.selected_id = Some(id);
        self.preload_icons(ctx);
        self.save();
        self.status_toast = msg;
    }

    fn pick_and_add_exe(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Select App or Game (.exe)")
            .add_filter("Windows Executable", &["exe"])
            .pick_file()
        {
            self.add_exe_path(path, ctx);
        }
    }

    fn run_app_by_id(&mut self, id: &str) {
        let Some(idx) = self.lib.apps.iter().position(|a| a.id == id) else {
            return;
        };
        let name = self.lib.apps[idx].name.clone();
        match launch_app(&mut self.lib.apps[idx], &self.pc) {
            Ok(outcome) => {
                self.status_toast = format!(
                    "Launched '{name}' ({}, {} DLL(s) staged) — log: {}",
                    self.lib.apps[idx].config.backend.short_badge(),
                    outcome.deployed_count,
                    outcome.log_path.display()
                );
                // Detach child cleanly so Support Anything never blocks or hangs.
                std::mem::drop(outcome.child);
                self.save();
            }
            Err(e) => {
                self.status_toast = format!("Launch failed for '{name}': {e}");
            }
        }
    }

    fn apply_auto_fix(&mut self, id: &str) {
        let Some(idx) = self.lib.apps.iter().position(|a| a.id == id) else {
            return;
        };
        let report = diagnose_app(&self.lib.apps[idx], &self.pc, &self.installed_runtimes);
        if report.anti_cheat_blocked {
            self.status_toast = "Anti-cheat protected: keeping Native mode safely.".to_string();
            return;
        }
        let app = &mut self.lib.apps[idx];
        app.config.backend = report.recommended_backend;
        app.config.gl_version = report.recommended_gl_version;
        app.config.llvmpipe_threads = self.pc.logical_cores;
        app.config.enable_shader_cache = true;
        app.config.request_high_perf_gpu = true;
        app.config.priority = PriorityLevel::AboveNormal;
        let updated = diagnose_app(app, &self.pc, &self.installed_runtimes);
        let needed_missing = updated
            .needed_runtimes
            .iter()
            .any(|rt| !self.installed_runtimes.contains(rt));
        app.last_report = Some(updated);
        self.save();
        if needed_missing {
            self.status_toast =
                "Auto-Fix configured! Open Runtimes tab to download the missing package."
                    .to_string();
            self.tab = Tab::Runtimes;
        } else {
            self.status_toast = "Auto-Fix & Optimization applied — ready to launch!".to_string();
        }
    }

    fn start_runtime_download(&mut self, id: RuntimeId, ctx: &egui::Context) {
        if self.dl_rx.is_some() {
            self.status_toast = "Another download is already running...".to_string();
            return;
        }
        let (tx, rx) = mpsc::channel();
        let ctx_clone = ctx.clone();
        self.dl_rx = Some(rx);
        self.dl_state = Some(DownloadProgress {
            runtime: id,
            stage: "Starting download...".to_string(),
            downloaded_bytes: 0,
            total_bytes: None,
            done: false,
            version: None,
            error: None,
        });
        std::thread::spawn(move || {
            let res = download_and_install(id, |prog| {
                let _ = tx.send(prog);
                ctx_clone.request_repaint();
            });
            if let Err(err) = res {
                let _ = tx.send(DownloadProgress {
                    runtime: id,
                    stage: "Download failed".to_string(),
                    downloaded_bytes: 0,
                    total_bytes: None,
                    done: true,
                    version: None,
                    error: Some(err.to_string()),
                });
                ctx_clone.request_repaint();
            }
        });
    }

    fn poll_downloads(&mut self) {
        let Some(rx) = &self.dl_rx else {
            return;
        };
        let mut finished = None;
        while let Ok(msg) = rx.try_recv() {
            if msg.done {
                finished = Some(msg.clone());
            }
            self.dl_state = Some(msg);
        }
        if let Some(done) = finished {
            self.dl_rx = None;
            if let Some(err) = done.error {
                self.status_toast = format!("{} failed: {err}", done.runtime.label());
            } else {
                if done.runtime != RuntimeId::VcRedistX64
                    && let Some(ver) = done.version
                {
                    self.lib
                        .installed_runtime_versions
                        .insert(done.runtime, ver);
                }
                self.pc = probe_pc();
                self.refresh_all_diagnostics();
                self.status_toast = done.stage;
            }
        }
    }

    fn draw_header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("SUPPORT ANYTHING")
                    .size(19.0)
                    .strong()
                    .color(theme::ACCENT_CYAN),
            );
            theme::draw_pill(ui, "RUST ENGINE", theme::ACCENT_VIOLET);
            ui.add_space(16.0);

            for (tab, label) in [
                (Tab::Library, "  Library  "),
                (Tab::Runtimes, "  Runtimes  "),
                (Tab::System, "  PC Specs  "),
            ] {
                let active = self.tab == tab;
                let btn = egui::Button::new(egui::RichText::new(label).strong().color(if active {
                    theme::BG_OBSIDIAN
                } else {
                    egui::Color32::WHITE
                }))
                .fill(if active {
                    theme::ACCENT_CYAN
                } else {
                    theme::BG_CARD
                });
                if ui.add(btn).clicked() {
                    self.tab = tab;
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(6.0);
                if ui.button("Re-Scan PC").clicked() {
                    self.pc = probe_pc();
                    self.refresh_all_diagnostics();
                    self.status_toast = "Hardware & compatibility scan updated.".to_string();
                }
                let gl_txt = self
                    .pc
                    .opengl_major_minor
                    .map_or("GL ?".to_string(), |(a, b)| format!("GL {a}.{b}"));
                theme::draw_pill(ui, &gl_txt, theme::ACCENT_CYAN);
                let vk_col = if self.pc.supports_hardware_vulkan() {
                    theme::STATUS_OK
                } else {
                    theme::STATUS_WARN
                };
                theme::draw_pill(
                    ui,
                    if self.pc.supports_hardware_vulkan() {
                        "VK HW"
                    } else {
                        "VK MISSING"
                    },
                    vk_col,
                );
                theme::draw_pill(
                    ui,
                    &format!("{:.1} GB RAM", self.pc.total_ram_mb as f64 / 1024.0),
                    theme::TEXT_MUTED,
                );
            });
        });
    }

    fn draw_library_grid(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.heading("Apps & Games");
            ui.add_space(12.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.search_query)
                    .hint_text("Search library...")
                    .desired_width(200.0),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.checkbox(&mut self.lib.settings.single_click_launch, "1-Click Launch")
                    .on_hover_text("When checked, single left-click immediately launches using the side config. Otherwise click selects and double-click or PLAY launches.");
            });
        });
        ui.add_space(8.0);

        let q = self.search_query.to_ascii_lowercase();
        let ids: Vec<String> = self
            .lib
            .apps
            .iter()
            .filter(|a| q.is_empty() || a.name.to_ascii_lowercase().contains(&q))
            .map(|a| a.id.clone())
            .collect();

        let mut action_launch: Option<String> = None;
        let mut action_remove: Option<String> = None;
        let mut action_restore: Option<String> = None;
        let mut action_shortcut: Option<String> = None;
        let mut action_open_loc: Option<PathBuf> = None;
        let mut action_view_log: Option<(String, PathBuf)> = None;
        let mut action_add = false;

        let card_size = egui::vec2(174.0, 188.0);
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(12.0, 12.0);

                // BIG prominent "+" Add card!
                let (rect, resp) = ui.allocate_exact_size(card_size, egui::Sense::click());
                let fill = if resp.hovered() {
                    theme::BG_CARD_HOVER
                } else {
                    theme::BG_CARD
                };
                let stroke = if resp.hovered() {
                    egui::Stroke::new(2.0, theme::ACCENT_CYAN)
                } else {
                    egui::Stroke::new(1.5, theme::BORDER_SUBTLE)
                };
                ui.painter().rect(
                    rect,
                    egui::CornerRadius::same(14),
                    fill,
                    stroke,
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    rect.center() - egui::vec2(0.0, 14.0),
                    egui::Align2::CENTER_CENTER,
                    "+",
                    egui::FontId::proportional(64.0),
                    theme::ACCENT_CYAN,
                );
                ui.painter().text(
                    rect.center() + egui::vec2(0.0, 36.0),
                    egui::Align2::CENTER_CENTER,
                    "Add Game / App",
                    egui::FontId::proportional(13.5),
                    egui::Color32::WHITE,
                );
                ui.painter().text(
                    rect.center() + egui::vec2(0.0, 56.0),
                    egui::Align2::CENTER_CENTER,
                    "or drag & drop .exe",
                    egui::FontId::proportional(11.0),
                    theme::TEXT_MUTED,
                );
                if resp.clicked() {
                    action_add = true;
                }

                // App / Game Cards
                for id in ids {
                    let Some(entry) = self.lib.apps.iter().find(|a| a.id == id) else {
                        continue;
                    };
                    let selected = self.selected_id.as_deref() == Some(id.as_str());
                    let (rect, resp) = ui.allocate_exact_size(card_size, egui::Sense::click());
                    let fill = if resp.hovered() {
                        theme::BG_CARD_HOVER
                    } else {
                        theme::BG_CARD
                    };
                    let border_col = if selected {
                        theme::ACCENT_CYAN
                    } else if resp.hovered() {
                        theme::ACCENT_VIOLET
                    } else {
                        theme::BORDER_SUBTLE
                    };
                    ui.painter().rect(
                        rect,
                        egui::CornerRadius::same(14),
                        fill,
                        egui::Stroke::new(if selected { 2.0 } else { 1.0 }, border_col),
                        egui::StrokeKind::Inside,
                    );

                    // Real .exe icon or glowing monogram badge
                    let icon_rect = egui::Rect::from_center_size(
                        rect.center_top() + egui::vec2(0.0, 50.0),
                        egui::vec2(58.0, 58.0),
                    );
                    if let Some(tex) = self.icon_textures.get(&entry.id) {
                        ui.painter().image(
                            tex.id(),
                            icon_rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    } else {
                        ui.painter().rect_filled(
                            icon_rect,
                            egui::CornerRadius::same(14),
                            theme::ACCENT_VIOLET,
                        );
                        let letter = entry
                            .name
                            .chars()
                            .next()
                            .map(|c| c.to_ascii_uppercase().to_string())
                            .unwrap_or_else(|| "A".to_string());
                        ui.painter().text(
                            icon_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            letter,
                            egui::FontId::proportional(28.0),
                            egui::Color32::WHITE,
                        );
                    }

                    // App title
                    let short_name: String = if entry.name.chars().count() > 18 {
                        format!("{}...", entry.name.chars().take(16).collect::<String>())
                    } else {
                        entry.name.clone()
                    };
                    ui.painter().text(
                        rect.center_top() + egui::vec2(0.0, 98.0),
                        egui::Align2::CENTER_CENTER,
                        short_name,
                        egui::FontId::proportional(14.0),
                        egui::Color32::WHITE,
                    );

                    // Active backend tag
                    ui.painter().text(
                        rect.center_top() + egui::vec2(0.0, 120.0),
                        egui::Align2::CENTER_CENTER,
                        entry.config.backend.short_badge(),
                        egui::FontId::proportional(11.0),
                        theme::ACCENT_CYAN,
                    );

                    // Health pill
                    let (badge_txt, badge_col) = if let Some(rep) = &entry.last_report {
                        let col = if rep.anti_cheat_blocked {
                            theme::STATUS_BAD
                        } else {
                            theme::severity_color(rep.worst_severity())
                        };
                        (rep.badge_label(), col)
                    } else {
                        ("READY", theme::STATUS_OK)
                    };
                    let pill_rect = egui::Rect::from_center_size(
                        rect.center_bottom() - egui::vec2(0.0, 26.0),
                        egui::vec2(102.0, 22.0),
                    );
                    ui.painter().rect(
                        pill_rect,
                        egui::CornerRadius::same(99),
                        egui::Color32::from_rgba_unmultiplied(
                            badge_col.r(),
                            badge_col.g(),
                            badge_col.b(),
                            35,
                        ),
                        egui::Stroke::new(1.0, badge_col),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        pill_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        badge_txt,
                        egui::FontId::proportional(10.5),
                        badge_col,
                    );

                    // Left-click / Double-click
                    if resp.clicked() {
                        self.selected_id = Some(id.clone());
                        if self.lib.settings.single_click_launch {
                            action_launch = Some(id.clone());
                        }
                    }
                    if resp.double_clicked() {
                        self.selected_id = Some(id.clone());
                        action_launch = Some(id.clone());
                    }

                    // Right-click Context Menu!
                    let exe_copy = entry.exe_path.clone();
                    let log_copy = entry.last_log_path.clone();
                    let name_copy = entry.name.clone();
                    resp.context_menu(|ui| {
                        if ui.button("Run / Launch").clicked() {
                            action_launch = Some(id.clone());
                            ui.close();
                        }
                        if ui.button("Open File Location").clicked() {
                            action_open_loc = Some(exe_copy.clone());
                            ui.close();
                        }
                        if ui.button("Create Desktop Shortcut").clicked() {
                            action_shortcut = Some(id.clone());
                            ui.close();
                        }
                        if let Some(lp) = &log_copy
                            && ui.button("View Last Log").clicked()
                        {
                            action_view_log = Some((name_copy.clone(), lp.clone()));
                            ui.close();
                        }
                        if ui.button("Restore Original Files").clicked() {
                            action_restore = Some(id.clone());
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .button(
                                egui::RichText::new("Remove from Library").color(theme::STATUS_BAD),
                            )
                            .clicked()
                        {
                            action_remove = Some(id.clone());
                            ui.close();
                        }
                    });
                }
            });
        });

        if action_add {
            self.pick_and_add_exe(ctx);
        }
        if let Some(id) = action_launch {
            self.run_app_by_id(&id);
        }
        if let Some(path) = action_open_loc
            && let Err(e) = open_file_location(&path)
        {
            self.status_toast = format!("Could not open folder: {e}");
        }
        if let Some(id) = action_shortcut
            && let Some(entry) = self.lib.apps.iter().find(|a| a.id == id)
            && let Ok(exe) = std::env::current_exe()
        {
            match create_desktop_shortcut(entry, &exe) {
                Ok(p) => self.status_toast = format!("Created shortcut: {}", p.display()),
                Err(e) => self.status_toast = format!("Shortcut failed: {e}"),
            }
        }
        if let Some((name, lp)) = action_view_log {
            let text = std::fs::read_to_string(&lp)
                .unwrap_or_else(|e| format!("Could not read log {}: {e}", lp.display()));
            self.show_log_modal = Some((name, text));
        }
        if let Some(id) = action_restore
            && let Some(idx) = self.lib.apps.iter().position(|a| a.id == id)
        {
            match restore_original_files(&mut self.lib.apps[idx]) {
                Ok(n) => {
                    self.lib.apps[idx].config.backend = GraphicsBackend::Native;
                    self.save();
                    self.status_toast = format!("Restored original files ({n} cleaned up).");
                }
                Err(e) => self.status_toast = format!("Restore error: {e}"),
            }
        }
        if let Some(id) = action_remove
            && let Some(idx) = self.lib.apps.iter().position(|a| a.id == id)
        {
            let mut removed = self.lib.apps.remove(idx);
            let _ = restore_original_files(&mut removed);
            self.icon_textures.remove(&id);
            if self.selected_id.as_deref() == Some(id.as_str()) {
                self.selected_id = self.lib.apps.first().map(|a| a.id.clone());
            }
            self.save();
            self.status_toast = format!("Removed '{}' from library.", removed.name);
        }
    }

    fn draw_config_sidebar(&mut self, ui: &mut egui::Ui) {
        let Some(sel_id) = self.selected_id.clone() else {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new("Select an app or click + to add a game / app.")
                        .color(theme::TEXT_MUTED),
                );
            });
            return;
        };
        let Some(idx) = self.lib.apps.iter().position(|a| a.id == sel_id) else {
            return;
        };

        let mut want_launch = false;
        let mut want_autofix = false;
        let mut want_rescan = false;
        let mut want_shortcut = false;
        let mut want_restore = false;
        let mut want_log = false;
        let mut config_changed = false;

        egui::ScrollArea::vertical().show(ui, |ui| {
            let entry = &mut self.lib.apps[idx];
            ui.horizontal(|ui| {
                if let Some(tex) = self.icon_textures.get(&entry.id) {
                    ui.image(egui::load::SizedTexture::new(
                        tex.id(),
                        egui::vec2(44.0, 44.0),
                    ));
                }
                ui.vertical(|ui| {
                    ui.text_edit_singleline(&mut entry.name);
                    if let Some(pe) = &entry.pe_info {
                        let apis = pe.detected_apis();
                        let api_txt = if apis.is_empty() {
                            "Win32".to_string()
                        } else {
                            apis.join(" · ")
                        };
                        ui.small(
                            egui::RichText::new(format!(
                                "{} | {}",
                                pe.arch.map_or("Unknown", |a| a.label()),
                                api_txt
                            ))
                            .color(theme::TEXT_MUTED),
                        );
                    }
                });
            });

            ui.add_space(10.0);
            let play_btn = egui::Button::new(
                egui::RichText::new("  LAUNCH WITH CONFIG  ")
                    .strong()
                    .size(15.0)
                    .color(theme::BG_OBSIDIAN),
            )
            .fill(theme::ACCENT_CYAN)
            .min_size(egui::vec2(ui.available_width(), 40.0));
            if ui.add(play_btn).clicked() {
                want_launch = true;
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Auto-Fix & Optimize").clicked() {
                    want_autofix = true;
                }
                if ui.button("Re-Scan").clicked() {
                    want_rescan = true;
                }
                if ui.button("Shortcut").clicked() {
                    want_shortcut = true;
                }
            });

            ui.separator();
            ui.strong("Graphics Backend / Translation");
            egui::ComboBox::from_id_salt("backend_combo")
                .width(ui.available_width())
                .selected_text(entry.config.backend.label())
                .show_ui(ui, |ui| {
                    for b in GraphicsBackend::ALL {
                        let changed = ui
                            .selectable_value(&mut entry.config.backend, *b, b.label())
                            .changed();
                        config_changed |= changed;
                    }
                });

            if entry.config.backend.supports_gl_override() {
                ui.add_space(4.0);
                ui.label("OpenGL Version Target:");
                egui::ComboBox::from_id_salt("gl_ver_combo")
                    .width(ui.available_width())
                    .selected_text(entry.config.gl_version.label())
                    .show_ui(ui, |ui| {
                        for gv in GlVersionOverride::ALL {
                            config_changed |= ui
                                .selectable_value(&mut entry.config.gl_version, *gv, gv.label())
                                .changed();
                        }
                    });
                config_changed |= ui
                    .add(
                        egui::Slider::new(
                            &mut entry.config.llvmpipe_threads,
                            0..=self.pc.logical_cores,
                        )
                        .text("CPU Threads (0=Auto)"),
                    )
                    .changed();
            }

            ui.add_space(6.0);
            ui.strong("Performance Optimizations");
            egui::ComboBox::from_id_salt("prio_combo")
                .width(ui.available_width())
                .selected_text(entry.config.priority.label())
                .show_ui(ui, |ui| {
                    for p in PriorityLevel::ALL {
                        config_changed |= ui
                            .selectable_value(&mut entry.config.priority, *p, p.label())
                            .changed();
                    }
                });
            config_changed |= ui
                .checkbox(
                    &mut entry.config.enable_shader_cache,
                    "Enable Shader Disk Cache",
                )
                .changed();
            config_changed |= ui
                .checkbox(
                    &mut entry.config.request_high_perf_gpu,
                    "Request High-Performance GPU",
                )
                .changed();
            config_changed |= ui
                .checkbox(
                    &mut entry.config.disable_fullscreen_opt,
                    "Disable Fullscreen Optimizations",
                )
                .changed();
            if entry.config.backend == GraphicsBackend::Dxvk {
                config_changed |= ui
                    .checkbox(&mut entry.config.show_dxvk_hud, "Show DXVK FPS / API HUD")
                    .changed();
            }

            ui.add_space(4.0);
            ui.label("Extra Launch Args:");
            config_changed |= ui
                .add(
                    egui::TextEdit::singleline(&mut entry.config.extra_args)
                        .hint_text("e.g. -dx11 --factory-startup")
                        .desired_width(ui.available_width()),
                )
                .changed();

            ui.separator();
            ui.strong("Compatibility Diagnostics");
            if let Some(report) = &entry.last_report {
                for item in &report.items {
                    let col = theme::severity_color(item.severity);
                    egui::Frame::NONE
                        .fill(egui::Color32::from_rgba_unmultiplied(
                            col.r(),
                            col.g(),
                            col.b(),
                            20,
                        ))
                        .stroke(egui::Stroke::new(1.0, col))
                        .corner_radius(egui::CornerRadius::same(8))
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(&item.title).color(col).strong());
                            ui.small(&item.detail);
                            if let Some(hint) = &item.fix_hint {
                                ui.small(
                                    egui::RichText::new(format!("Fix: {hint}"))
                                        .color(theme::ACCENT_CYAN),
                                );
                            }
                        });
                    ui.add_space(4.0);
                }
            }

            ui.separator();
            ui.horizontal(|ui| {
                if ui.small_button("Restore Files").clicked() {
                    want_restore = true;
                }
                if entry.last_log_path.is_some() && ui.small_button("View Log").clicked() {
                    want_log = true;
                }
            });
            ui.small(
                egui::RichText::new(entry.exe_path.display().to_string()).color(theme::TEXT_MUTED),
            );
        });

        if config_changed {
            self.lib.apps[idx].last_report = Some(diagnose_app(
                &self.lib.apps[idx],
                &self.pc,
                &self.installed_runtimes,
            ));
            self.save();
        }
        if want_rescan {
            let exe = self.lib.apps[idx].exe_path.clone();
            self.lib.apps[idx].pe_info = Some(analyze_exe(&exe));
            self.lib.apps[idx].last_report = Some(diagnose_app(
                &self.lib.apps[idx],
                &self.pc,
                &self.installed_runtimes,
            ));
            self.save();
            self.status_toast = "Re-scanned executable.".to_string();
        }
        if want_autofix {
            self.apply_auto_fix(&sel_id);
        }
        if want_launch {
            self.run_app_by_id(&sel_id);
        }
        if want_shortcut && let Ok(exe) = std::env::current_exe() {
            match create_desktop_shortcut(&self.lib.apps[idx], &exe) {
                Ok(p) => self.status_toast = format!("Created shortcut: {}", p.display()),
                Err(e) => self.status_toast = format!("Shortcut failed: {e}"),
            }
        }
        if want_restore {
            match restore_original_files(&mut self.lib.apps[idx]) {
                Ok(n) => {
                    self.lib.apps[idx].config.backend = GraphicsBackend::Native;
                    self.save();
                    self.status_toast = format!("Restored original files ({n} removed).");
                }
                Err(e) => self.status_toast = format!("Restore failed: {e}"),
            }
        }
        if want_log && let Some(lp) = &self.lib.apps[idx].last_log_path {
            let text =
                std::fs::read_to_string(lp).unwrap_or_else(|e| format!("Failed to read log: {e}"));
            self.show_log_modal = Some((self.lib.apps[idx].name.clone(), text));
        }
    }

    fn draw_runtimes_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.heading("Official Compatibility Runtimes");
        ui.label(
            egui::RichText::new(
                "Portable open-source translation layers downloaded directly from official GitHub releases with SHA-256 logging. Nothing in Windows System32 is ever overwritten.",
            )
            .color(theme::TEXT_MUTED),
        );
        ui.add_space(10.0);

        if let Some(dl) = &self.dl_state
            && !dl.done
        {
            let frac = dl.total_bytes.filter(|&t| t > 0).map_or(0.0, |t| {
                (dl.downloaded_bytes as f32 / t as f32).clamp(0.0, 1.0)
            });
            ui.add(
                egui::ProgressBar::new(frac)
                    .text(format!(
                        "{} — {:.1} MB{}",
                        dl.stage,
                        dl.downloaded_bytes as f64 / (1024.0 * 1024.0),
                        dl.total_bytes.map_or(String::new(), |t| format!(
                            " / {:.1} MB",
                            t as f64 / (1024.0 * 1024.0)
                        ))
                    ))
                    .animate(true),
            );
            ui.add_space(8.0);
        }

        let mut want_dl: Option<RuntimeId> = None;
        let mut want_rm: Option<RuntimeId> = None;

        for id in RuntimeId::ALL {
            let installed = if *id == RuntimeId::VcRedistX64 {
                self.pc.vcredist_x64_installed
            } else {
                self.installed_runtimes.contains(id)
            };
            egui::Frame::NONE
                .fill(theme::BG_CARD)
                .stroke(egui::Stroke::new(1.0, theme::BORDER_SUBTLE))
                .corner_radius(egui::CornerRadius::same(12))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.strong(id.label());
                            ui.small(egui::RichText::new(id.license()).color(theme::TEXT_MUTED));
                            if *id == RuntimeId::VcRedistX64 {
                                if let Some(ver) = &self.pc.vcredist_x64_version {
                                    ui.small(format!("System version: {ver} (auto-checked)"));
                                }
                            } else if let Some(ver) = self.lib.installed_runtime_versions.get(id) {
                                ui.small(format!("Version: {ver}"));
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if installed {
                                theme::draw_pill(ui, "INSTALLED", theme::STATUS_OK);
                                if *id != RuntimeId::VcRedistX64 && ui.button("Uninstall").clicked()
                                {
                                    want_rm = Some(*id);
                                }
                                if ui.button("Update").clicked() {
                                    want_dl = Some(*id);
                                }
                            } else {
                                theme::draw_pill(ui, "NOT INSTALLED", theme::STATUS_WARN);
                                let busy = self.dl_rx.is_some();
                                if ui
                                    .add_enabled(
                                        !busy,
                                        egui::Button::new("Download Latest")
                                            .fill(theme::ACCENT_CYAN),
                                    )
                                    .clicked()
                                {
                                    want_dl = Some(*id);
                                }
                            }
                        });
                    });
                });
            ui.add_space(8.0);
        }

        if let Some(id) = want_dl {
            self.start_runtime_download(id, ctx);
        }
        if let Some(id) = want_rm {
            let _ = uninstall_runtime(id);
            self.lib.installed_runtime_versions.remove(&id);
            self.refresh_all_diagnostics();
            self.status_toast = format!("Uninstalled {}", id.label());
        }
    }

    fn draw_system_tab(&self, ui: &mut egui::Ui) {
        ui.heading("PC Hardware & Graphics API Capabilities");
        ui.add_space(8.0);
        egui::Grid::new("pc_specs_grid")
            .striped(true)
            .spacing([24.0, 8.0])
            .show(ui, |ui| {
                let row = |ui: &mut egui::Ui, k: &str, v: String| {
                    ui.strong(k);
                    ui.label(v);
                    ui.end_row();
                };
                row(
                    ui,
                    "Operating System",
                    format!("{} (Build {})", self.pc.os_name, self.pc.os_build),
                );
                row(
                    ui,
                    "CPU",
                    format!("{} ({} threads)", self.pc.cpu_name, self.pc.logical_cores),
                );
                row(
                    ui,
                    "CPU SIMD",
                    format!(
                        "SSE4.2={} · AVX={} · AVX2={}",
                        self.pc.has_sse42, self.pc.has_avx, self.pc.has_avx2
                    ),
                );
                row(
                    ui,
                    "RAM",
                    format!(
                        "{:.2} GB total · {:.2} GB free",
                        self.pc.total_ram_mb as f64 / 1024.0,
                        self.pc.available_ram_mb as f64 / 1024.0
                    ),
                );
                for (i, g) in self.pc.gpus.iter().enumerate() {
                    row(
                        ui,
                        &format!("GPU #{i}"),
                        format!(
                            "{} (VRAM: {} MB dedicated, {} MB shared{})",
                            g.name,
                            g.dedicated_vram_mb,
                            g.shared_vram_mb,
                            if g.is_software { ", software" } else { "" }
                        ),
                    );
                }
                row(
                    ui,
                    "OpenGL (WGL Driver)",
                    self.pc
                        .opengl_version
                        .clone()
                        .unwrap_or_else(|| "Unavailable".to_string()),
                );
                row(
                    ui,
                    "DirectX 11 Feature Level",
                    self.pc
                        .dx11_feature_level
                        .clone()
                        .unwrap_or_else(|| "Unavailable".to_string()),
                );
                row(
                    ui,
                    "DirectX 12 (FL 11_0+)",
                    if self.pc.dx12_supported {
                        "Supported".to_string()
                    } else {
                        "Not Supported by GPU/Driver".to_string()
                    },
                );
                row(
                    ui,
                    "Vulkan",
                    format!(
                        "Loader={} · API={} · Hardware Devices={}",
                        self.pc.vulkan_loader_present,
                        self.pc.vulkan_api_version.as_deref().unwrap_or("None"),
                        self.pc.vulkan_hardware_devices
                    ),
                );
                row(
                    ui,
                    "VC++ 2015–2022 x64",
                    if self.pc.vcredist_x64_installed {
                        self.pc
                            .vcredist_x64_version
                            .clone()
                            .unwrap_or_else(|| "Installed".to_string())
                    } else {
                        "Missing".to_string()
                    },
                );
                row(
                    ui,
                    "VC++ 2015–2022 x86",
                    if self.pc.vcredist_x86_installed {
                        "Installed".to_string()
                    } else {
                        "Missing".to_string()
                    },
                );
                row(
                    ui,
                    ".NET Desktop Runtime",
                    if self.pc.dotnet_desktop_installed {
                        "Installed".to_string()
                    } else {
                        "Not Found".to_string()
                    },
                );
            });
    }
}

impl eframe::App for SupportAnythingApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_downloads();

        // Accept drag-and-drop `.exe` files anywhere in the window!
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                })
                .collect()
        });
        for p in dropped {
            self.add_exe_path(p, &ctx);
        }

        egui::Panel::top("header").show(ui, |ui| self.draw_header(ui));
        egui::Panel::bottom("status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.small(egui::RichText::new(&self.status_toast).color(theme::TEXT_MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.small("Right-click any card for Run · Shortcut · Restore · Remove");
                });
            });
        });

        match self.tab {
            Tab::Library => {
                egui::Panel::right("config_panel")
                    .default_size(340.0)
                    .min_size(270.0)
                    .show(ui, |ui| self.draw_config_sidebar(ui));
                egui::CentralPanel::default().show(ui, |ui| self.draw_library_grid(ui, &ctx));
            }
            Tab::Runtimes => {
                egui::CentralPanel::default().show(ui, |ui| self.draw_runtimes_tab(ui, &ctx));
            }
            Tab::System => {
                egui::CentralPanel::default().show(ui, |ui| self.draw_system_tab(ui));
            }
        }

        if let Some((title, log_text)) = self.show_log_modal.clone() {
            let mut open = true;
            egui::Window::new(format!("Launch Log — {title}"))
                .open(&mut open)
                .default_size([700.0, 440.0])
                .show(&ctx, |ui| {
                    egui::ScrollArea::both().show(ui, |ui| {
                        ui.monospace(&log_text);
                    });
                });
            if !open {
                self.show_log_modal = None;
            }
        }
    }
}
