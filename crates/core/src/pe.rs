//! Pure-Rust, zero-unsafe, bounds-checked PE32/PE32+ import & anti-cheat analyzer.

use crate::models::{PeArch, PeInfo};
use std::collections::BTreeSet;
use std::path::Path;

const MAX_PE_READ_BYTES: u64 = 128 * 1024 * 1024;
const MAX_IMPORTS: usize = 512;

#[derive(Clone, Copy)]
struct Section {
    virtual_size: u32,
    virtual_address: u32,
    raw_size: u32,
    raw_ptr: u32,
}

/// Analyzes a Windows `.exe` file and its surrounding directory for anti-cheat & API hints.
pub fn analyze_exe(exe_path: &Path) -> PeInfo {
    let mut info = PeInfo::default();
    let meta = match std::fs::metadata(exe_path) {
        Ok(m) => m,
        Err(e) => {
            info.parse_warning = Some(format!("Cannot stat file: {e}"));
            return info;
        }
    };
    if meta.len() > MAX_PE_READ_BYTES {
        // Large packed games: read only first 4 MiB for headers/import tables.
        info.parse_warning = Some("Large executable (>128 MB); header-only scan".to_string());
    }

    let bytes = match read_prefix(exe_path, MAX_PE_READ_BYTES.min(meta.len())) {
        Ok(b) => b,
        Err(e) => {
            info.parse_warning = Some(format!("Cannot read executable: {e}"));
            return info;
        }
    };

    parse_pe_bytes(&bytes, &mut info);
    scan_anti_cheat(exe_path, &mut info);
    classify_apis(&mut info);
    info
}

fn read_prefix(path: &Path, limit: u64) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let file = std::fs::File::open(path)?;
    let mut buf = Vec::with_capacity(limit.min(8 * 1024 * 1024) as usize);
    file.take(limit).read_to_end(&mut buf)?;
    Ok(buf)
}

fn read_u16(bytes: &[u8], off: usize) -> Option<u16> {
    let slice = bytes.get(off..off + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], off: usize) -> Option<u32> {
    let slice = bytes.get(off..off + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_cstr(bytes: &[u8], off: usize) -> Option<String> {
    let rest = bytes.get(off..)?;
    let end = rest.iter().take(260).position(|&b| b == 0)?;
    let s = std::str::from_utf8(&rest[..end]).ok()?;
    if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

fn rva_to_offset(sections: &[Section], rva: u32) -> Option<usize> {
    for s in sections {
        let span = s.virtual_size.max(s.raw_size);
        if rva >= s.virtual_address && rva < s.virtual_address.saturating_add(span) {
            let delta = rva - s.virtual_address;
            if delta < s.raw_size {
                return Some(s.raw_ptr.saturating_add(delta) as usize);
            }
        }
    }
    None
}

fn parse_pe_bytes(bytes: &[u8], info: &mut PeInfo) {
    if bytes.len() < 0x40 || bytes.get(0..2) != Some(b"MZ") {
        info.parse_warning = Some("Not a valid Windows PE (MZ header missing)".to_string());
        return;
    }
    let Some(pe_off) = read_u32(bytes, 0x3C).map(|v| v as usize) else {
        info.parse_warning = Some("Truncated DOS header".to_string());
        return;
    };
    if bytes.get(pe_off..pe_off + 4) != Some(b"PE\0\0") {
        info.parse_warning = Some("Missing PE signature".to_string());
        return;
    }

    let coff = pe_off + 4;
    let Some(machine) = read_u16(bytes, coff) else {
        return;
    };
    info.arch = Some(match machine {
        0x014c => PeArch::X86,
        0x8664 => PeArch::X64,
        0xAA64 => PeArch::Arm64,
        other => PeArch::Unknown(other),
    });

    let Some(num_sections) = read_u16(bytes, coff + 2).map(|v| v as usize) else {
        return;
    };
    let Some(opt_size) = read_u16(bytes, coff + 16).map(|v| v as usize) else {
        return;
    };
    let opt = coff + 20;
    let Some(opt_magic) = read_u16(bytes, opt) else {
        return;
    };

    let (subsystem_off, dd_count_off, dd_start_off) = match opt_magic {
        0x010B => (opt + 68, opt + 92, opt + 96),   // PE32
        0x020B => (opt + 68, opt + 108, opt + 112), // PE32+
        _ => {
            info.parse_warning = Some(format!("Unknown optional header magic: 0x{opt_magic:04X}"));
            return;
        }
    };

    if let Some(subsys) = read_u16(bytes, subsystem_off) {
        info.is_gui = subsys == 2;
    }

    let sec_start = opt.saturating_add(opt_size);
    let mut sections = Vec::with_capacity(num_sections.min(96));
    for i in 0..num_sections.min(96) {
        let base = sec_start.saturating_add(i * 40);
        let (Some(vs), Some(va), Some(rs), Some(rp)) = (
            read_u32(bytes, base + 8),
            read_u32(bytes, base + 12),
            read_u32(bytes, base + 16),
            read_u32(bytes, base + 20),
        ) else {
            break;
        };
        sections.push(Section {
            virtual_size: vs,
            virtual_address: va,
            raw_size: rs,
            raw_ptr: rp,
        });
    }

    let dd_count = read_u32(bytes, dd_count_off).unwrap_or(0) as usize;
    let mut imports = BTreeSet::new();
    let mut delay_imports = BTreeSet::new();

    // Standard Import Table (index 1).
    if dd_count > 1
        && let Some(imp_rva) = read_u32(bytes, dd_start_off + 8)
        && imp_rva != 0
        && let Some(imp_off) = rva_to_offset(&sections, imp_rva)
    {
        for i in 0..MAX_IMPORTS {
            let desc = imp_off.saturating_add(i * 20);
            let Some(name_rva) = read_u32(bytes, desc + 12) else {
                break;
            };
            let first_thunk = read_u32(bytes, desc + 16).unwrap_or(0);
            if name_rva == 0 && first_thunk == 0 {
                break;
            }
            if let Some(name_off) = rva_to_offset(&sections, name_rva)
                && let Some(dll) = read_cstr(bytes, name_off)
            {
                imports.insert(dll);
            }
        }
    }

    // Delay-Load Import Table (index 13).
    if dd_count > 13
        && let Some(delay_rva) = read_u32(bytes, dd_start_off + 13 * 8)
        && delay_rva != 0
        && let Some(delay_off) = rva_to_offset(&sections, delay_rva)
    {
        for i in 0..MAX_IMPORTS {
            let desc = delay_off.saturating_add(i * 32);
            let Some(attrs) = read_u32(bytes, desc) else {
                break;
            };
            let Some(name_rva) = read_u32(bytes, desc + 4) else {
                break;
            };
            if attrs == 0 && name_rva == 0 {
                break;
            }
            if let Some(name_off) = rva_to_offset(&sections, name_rva)
                && let Some(dll) = read_cstr(bytes, name_off)
            {
                delay_imports.insert(dll);
            }
        }
    }

    info.imports = imports.into_iter().collect();
    info.delay_imports = delay_imports.into_iter().collect();
}

fn classify_apis(info: &mut PeInfo) {
    let all: Vec<String> = info.all_imports().map(str::to_ascii_lowercase).collect();
    for dll in &all {
        if dll == "opengl32.dll" || dll == "libgallium_wgl.dll" || dll == "glu32.dll" {
            info.uses_opengl = true;
        } else if dll == "vulkan-1.dll" {
            info.uses_vulkan = true;
        } else if dll == "d3d12.dll" || dll == "d3d12core.dll" {
            info.uses_dx12 = true;
        } else if dll == "d3d11.dll" || dll.starts_with("d3dx11_") {
            info.uses_dx11 = true;
        } else if dll == "d3d10.dll" || dll == "d3d10_1.dll" || dll.starts_with("d3dx10_") {
            info.uses_dx10 = true;
        } else if dll == "d3d9.dll" || dll.starts_with("d3dx9_") {
            info.uses_dx9 = true;
        } else if dll == "d3d8.dll" {
            info.uses_dx8 = true;
        } else if dll.starts_with("vcruntime140") || dll.starts_with("msvcp140") {
            info.uses_vcredist_2015_plus = true;
        } else if dll.starts_with("msvcr120") || dll.starts_with("msvcp120") {
            info.uses_vcredist_2013 = true;
        } else if dll.starts_with("msvcr110") || dll.starts_with("msvcp110") {
            info.uses_vcredist_2012 = true;
        } else if dll.starts_with("msvcr100") || dll.starts_with("msvcp100") {
            info.uses_vcredist_2010 = true;
        }
    }
}

fn scan_anti_cheat(exe_path: &Path, info: &mut PeInfo) {
    let mut hits = BTreeSet::new();
    let markers: &[(&str, &str)] = &[
        ("easyanticheat", "EasyAntiCheat"),
        ("battleye", "BattlEye"),
        ("beservice", "BattlEye"),
        ("beclient", "BattlEye"),
        ("vgk.sys", "Riot Vanguard"),
        ("vgtray.exe", "Riot Vanguard"),
        ("vgc.exe", "Riot Vanguard"),
        ("riot vanguard", "Riot Vanguard"),
        ("faceitclient", "FACEIT Anti-Cheat"),
        ("xigncode", "XIGNCODE3"),
        ("nprotect", "nProtect GameGuard"),
        ("gameguard", "nProtect GameGuard"),
        ("equ8", "EQU8"),
        ("mhyprot", "HoYoverse Anti-Cheat"),
        ("ricochet", "RICOCHET"),
    ];

    let exe_name = exe_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    for (needle, label) in markers {
        if exe_name.contains(needle) {
            hits.insert((*label).to_string());
        }
    }

    for dll in info.all_imports() {
        let lower = dll.to_ascii_lowercase();
        for (needle, label) in markers {
            if lower.contains(needle) {
                hits.insert((*label).to_string());
            }
        }
    }

    // Check top-level entries in the app's own folder (skip OS/shared root dirs to avoid false positives
    // such as `C:\Windows\vgkbootstatus.dat` flagging `notepad.exe` or `dxdiag.exe`).
    let is_shared_dir = |d: &Path| {
        let lower = d.to_string_lossy().to_ascii_lowercase();
        let trimmed = lower.trim_end_matches(['\\', '/']);
        trimmed.len() <= 2
            || trimmed.ends_with(r"\windows")
            || trimmed.ends_with(r"\windows\system32")
            || trimmed.ends_with(r"\windows\syswow64")
            || trimmed.ends_with(r"\program files")
            || trimmed.ends_with(r"\program files (x86)")
            || trimmed.ends_with(r"\downloads")
            || trimmed.ends_with(r"\desktop")
    };

    let mut dirs_to_check = Vec::new();
    if let Some(dir) = exe_path.parent()
        && !is_shared_dir(dir)
    {
        dirs_to_check.push(dir.to_path_buf());
        if let Some(p1) = dir.parent()
            && !is_shared_dir(p1)
        {
            dirs_to_check.push(p1.to_path_buf());
        }
    }
    for dir in dirs_to_check {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten().take(256) {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            for (needle, label) in markers {
                if name.contains(needle) {
                    hits.insert((*label).to_string());
                }
            }
        }
    }

    info.anti_cheat_hits = hits.into_iter().collect();
}
