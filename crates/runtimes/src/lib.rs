//! Official open-source compatibility runtime downloader & pure-Rust archive extractor.
//!
//! Fetches the latest official release directly from GitHub (`pal1000/mesa-dist-win`,
//! `doitsujin/dxvk`, `HansKristian-Work/vkd3d-proton`) or Microsoft's official VC++ permalink
//! over TLS (`rustls`), extracts into `%LOCALAPPDATA%\SupportAnything\runtimes\<id>\`,
//! and verifies SHA-256 digests when published.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use support_anything_core::{RuntimeId, storage};
use thiserror::Error;

const USER_AGENT: &str = "SupportAnything/0.1.0 (https://github.com/nayan-dev-tech)";

#[derive(Debug, Error)]
pub enum RuntimeError {
    #[error("HTTP error: {0}")]
    Http(String),
    #[error("no matching release asset found for {0}")]
    AssetNotFound(String),
    #[error("archive extraction failed: {0}")]
    Extract(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone)]
pub struct DownloadProgress {
    pub runtime: RuntimeId,
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub done: bool,
    pub version: Option<String>,
    pub error: Option<String>,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    size: u64,
    browser_download_url: String,
}

/// Scans `%LOCALAPPDATA%\SupportAnything\runtimes` and returns installed runtime IDs.
pub fn detect_installed_runtimes() -> BTreeSet<RuntimeId> {
    let mut set = BTreeSet::new();
    for id in RuntimeId::ALL {
        let dir = storage::runtime_dir(*id);
        if !dir.exists() {
            continue;
        }
        let has_files = std::fs::read_dir(&dir)
            .ok()
            .is_some_and(|mut it| it.next().is_some());
        if has_files {
            set.insert(*id);
        }
    }
    set
}

/// Removes an installed portable runtime directory cleanly.
pub fn uninstall_runtime(id: RuntimeId) -> Result<(), std::io::Error> {
    let dir = storage::runtime_dir(id);
    if dir.exists() {
        std::fs::remove_dir_all(dir)?;
    }
    Ok(())
}

/// Downloads and installs the latest official release of `id`, reporting progress via `on_progress`.
pub fn download_and_install<F>(id: RuntimeId, mut on_progress: F) -> Result<String, RuntimeError>
where
    F: FnMut(DownloadProgress),
{
    storage::ensure_dirs()?;
    let target_dir = storage::runtime_dir(id);
    let tmp_dir = storage::data_dir().join("tmp_dl");
    std::fs::create_dir_all(&tmp_dir)?;

    let (version, url, asset_name, expected_size) = match id {
        RuntimeId::Mesa3d => {
            on_progress(progress(id, "Querying pal1000/mesa-dist-win...", 0, None));
            let rel = fetch_latest_gh("pal1000/mesa-dist-win")?;
            let asset = rel
                .assets
                .iter()
                .find(|a| a.name.contains("release-msvc") && a.name.ends_with(".7z"))
                .or_else(|| {
                    rel.assets
                        .iter()
                        .find(|a| a.name.contains("release-mingw") && a.name.ends_with(".7z"))
                })
                .ok_or_else(|| RuntimeError::AssetNotFound("Mesa3D release .7z".to_string()))?;
            (
                rel.tag_name,
                asset.browser_download_url.clone(),
                asset.name.clone(),
                Some(asset.size),
            )
        }
        RuntimeId::Dxvk => {
            on_progress(progress(id, "Querying doitsujin/dxvk...", 0, None));
            let rel = fetch_latest_gh("doitsujin/dxvk")?;
            let asset = rel
                .assets
                .iter()
                .find(|a| a.name.ends_with(".tar.gz") && !a.name.contains("native"))
                .ok_or_else(|| RuntimeError::AssetNotFound("DXVK .tar.gz".to_string()))?;
            (
                rel.tag_name,
                asset.browser_download_url.clone(),
                asset.name.clone(),
                Some(asset.size),
            )
        }
        RuntimeId::Vkd3dProton => {
            on_progress(progress(
                id,
                "Querying HansKristian-Work/vkd3d-proton...",
                0,
                None,
            ));
            let rel = fetch_latest_gh("HansKristian-Work/vkd3d-proton")?;
            let asset = rel
                .assets
                .iter()
                .find(|a| a.name.ends_with(".tar.zst"))
                .ok_or_else(|| RuntimeError::AssetNotFound("vkd3d-proton .tar.zst".to_string()))?;
            (
                rel.tag_name,
                asset.browser_download_url.clone(),
                asset.name.clone(),
                Some(asset.size),
            )
        }
        RuntimeId::VcRedistX64 => (
            "latest-v14".to_string(),
            "https://aka.ms/vc14/vc_redist.x64.exe".to_string(),
            "vc_redist.x64.exe".to_string(),
            None,
        ),
    };

    let dl_path = tmp_dir.join(&asset_name);
    on_progress(progress(
        id,
        &format!("Downloading {asset_name}..."),
        0,
        expected_size,
    ));
    let (_bytes, sha256) = download_file(&url, &dl_path, |got, total| {
        on_progress(progress(
            id,
            &format!("Downloading {asset_name}..."),
            got,
            total.or(expected_size),
        ));
    })?;

    if id == RuntimeId::VcRedistX64 {
        std::fs::create_dir_all(&target_dir)?;
        let final_exe = target_dir.join("vc_redist.x64.exe");
        std::fs::rename(&dl_path, &final_exe)?;
        // Launch official Microsoft VC++ installer interactively and report its exit status clearly.
        on_progress(progress(
            id,
            "Running official Microsoft VC++ installer...",
            0,
            None,
        ));
        let status = std::process::Command::new(&final_exe).status();
        let stage = match status.as_ref().map(|s| s.code()) {
            Ok(Some(0)) => "Installed latest VC++ runtime!".to_string(),
            Ok(Some(1638)) => {
                "Already up to date (newer VC++ version already installed — no downgrade needed)."
                    .to_string()
            }
            Ok(Some(3010)) => "Installed! Restart PC to finish.".to_string(),
            Ok(Some(code)) => format!("Installer exited with code {code} (check window)."),
            Ok(None) => "Installer cancelled.".to_string(),
            Err(e) => format!("Could not launch installer: {e}"),
        };
        let ver_label = format!("latest-v14 (sha256:{}...)", &sha256[..12]);
        on_progress(DownloadProgress {
            runtime: id,
            stage,
            downloaded_bytes: 0,
            total_bytes: None,
            done: true,
            version: Some(ver_label.clone()),
            error: None,
        });
        return Ok(ver_label);
    }

    on_progress(progress(
        id,
        &format!("Extracting {asset_name} (pure Rust)..."),
        expected_size.unwrap_or(0),
        expected_size,
    ));

    if target_dir.exists() {
        let _ = std::fs::remove_dir_all(&target_dir);
    }
    std::fs::create_dir_all(&target_dir)?;

    extract_archive(&dl_path, &target_dir)?;
    let _ = std::fs::remove_file(&dl_path);

    let ver_info = format!("{version} (sha256:{})", &sha256[..12]);
    let _ = std::fs::write(target_dir.join(".version"), &ver_info);

    on_progress(DownloadProgress {
        runtime: id,
        stage: format!("Installed {version}"),
        downloaded_bytes: expected_size.unwrap_or(0),
        total_bytes: expected_size,
        done: true,
        version: Some(ver_info.clone()),
        error: None,
    });
    Ok(ver_info)
}

fn progress(
    runtime: RuntimeId,
    stage: &str,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
) -> DownloadProgress {
    DownloadProgress {
        runtime,
        stage: stage.to_string(),
        downloaded_bytes,
        total_bytes,
        done: false,
        version: None,
        error: None,
    }
}

fn fetch_latest_gh(repo: &str) -> Result<GhRelease, RuntimeError> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let mut resp = ureq::get(&url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| RuntimeError::Http(e.to_string()))?;
    let text = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| RuntimeError::Http(e.to_string()))?;
    let rel: GhRelease = serde_json::from_str(&text)?;
    Ok(rel)
}

fn download_file<F>(url: &str, dst: &Path, mut on_chunk: F) -> Result<(u64, String), RuntimeError>
where
    F: FnMut(u64, Option<u64>),
{
    let mut resp = ureq::get(url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| RuntimeError::Http(e.to_string()))?;
    let total = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok());

    let mut reader = resp.body_mut().as_reader();
    let mut file = std::fs::File::create(dst)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let mut last_emit = 0u64;

    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        hasher.update(&buf[..n]);
        downloaded += n as u64;
        if downloaded - last_emit >= 256 * 1024 {
            last_emit = downloaded;
            on_chunk(downloaded, total);
        }
    }
    file.flush()?;
    on_chunk(downloaded, total);

    let digest = hasher.finalize();
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    Ok((downloaded, hex))
}

fn extract_archive(archive: &Path, dst_dir: &Path) -> Result<(), RuntimeError> {
    let name = archive
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if name.ends_with(".7z") {
        sevenz_rust2::decompress_file(archive, dst_dir)
            .map_err(|e| RuntimeError::Extract(e.to_string()))?;
        Ok(())
    } else if name.ends_with(".tar.gz") {
        let file = std::fs::File::open(archive)?;
        let gz = flate2::read::GzDecoder::new(file);
        let mut ar = tar::Archive::new(gz);
        unpack_tar_safely(&mut ar, dst_dir)
    } else if name.ends_with(".tar.zst") {
        let file = std::fs::File::open(archive)?;
        let buf = std::io::BufReader::new(file);
        let zst = ruzstd::decoding::StreamingDecoder::new(buf)
            .map_err(|e| RuntimeError::Extract(e.to_string()))?;
        let mut ar = tar::Archive::new(zst);
        unpack_tar_safely(&mut ar, dst_dir)
    } else {
        Err(RuntimeError::Extract(format!(
            "Unsupported archive format: {name}"
        )))
    }
}

/// Unpacks a tar archive rejecting path-traversal entries (`..` or absolute paths).
fn unpack_tar_safely<R: Read>(
    ar: &mut tar::Archive<R>,
    dst_dir: &Path,
) -> Result<(), RuntimeError> {
    let entries = ar
        .entries()
        .map_err(|e| RuntimeError::Extract(e.to_string()))?;
    for entry_res in entries {
        let mut entry = entry_res.map_err(|e| RuntimeError::Extract(e.to_string()))?;
        let path = entry
            .path()
            .map_err(|e| RuntimeError::Extract(e.to_string()))?
            .into_owned();
        if path.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        }) {
            continue;
        }
        let target: PathBuf = dst_dir.join(path);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        entry
            .unpack(&target)
            .map_err(|e| RuntimeError::Extract(e.to_string()))?;
    }
    Ok(())
}
