//! Downloading, verifying and unpacking the portable AI engine.
//!
//! The app installs exactly the build listed in `desktop/engine/manifest.json`. A file
//! whose SHA-256 differs from the manifest is deleted and never unpacked or started.

use crate::ui_text::UiText;
use flate2::read::GzDecoder;
use futures_util::StreamExt;
use reqwest::Client;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

const MANIFEST: &str = include_str!("../../engine/manifest.json");

#[derive(Debug, Clone, Deserialize)]
pub struct EngineAsset {
    pub url: String,
    pub sha256: String,
    pub size_mb: u32,
}

#[derive(Debug, Deserialize)]
struct Manifest {
    ollama_version: String,
    assets: HashMap<String, EngineAsset>,
    #[serde(default)]
    nvidia_addons: HashMap<String, EngineAsset>,
}

fn manifest() -> &'static Manifest {
    static M: OnceLock<Manifest> = OnceLock::new();
    M.get_or_init(|| serde_json::from_str(MANIFEST).expect("engine manifest is valid JSON"))
}

pub fn version() -> &'static str {
    &manifest().ollama_version
}

fn platform_key() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", _) => "macos",
        ("windows", "aarch64") => "windows-aarch64",
        ("windows", _) => "windows-x86_64",
        (_, "aarch64") => "linux-aarch64",
        _ => "linux-x86_64",
    }
}

pub fn main_asset() -> Option<&'static EngineAsset> {
    manifest().assets.get(platform_key())
}

/// NVIDIA libraries are ~40x larger than the engine, so they are a separate download.
pub fn nvidia_asset() -> Option<&'static EngineAsset> {
    manifest().nvidia_addons.get(platform_key())
}

pub fn file_name(asset: &EngineAsset) -> &str {
    asset.url.rsplit('/').next().unwrap_or("engine.tar.gz")
}

/// The engine archive inside the Windows and Linux installers, copied to `dest`.
/// False when there is none or its SHA-256 differs from the manifest.
pub fn copy_shipped(resource_dir: Option<&Path>, asset: &EngineAsset, dest: &Path) -> bool {
    let Some(dir) = resource_dir else { return false };
    let copied = fs::read(dir.join("engine-package").join(file_name(asset)))
        .is_ok_and(|data| matches(asset, &hex(&Sha256::digest(&data))) && fs::write(dest, data).is_ok());
    if !copied {
        let _ = fs::remove_file(dest);
    }
    copied
}

fn matches(asset: &EngineAsset, sha256: &str) -> bool {
    sha256.eq_ignore_ascii_case(asset.sha256.trim())
}

/// Streams the file to disk while hashing it. On any failure nothing is left behind.
pub async fn download_verified(
    client: &Client,
    asset: &EngineAsset,
    dest: &Path,
    mut on_progress: impl FnMut(u64, u64),
) -> Result<(), String> {
    let result = download_inner(client, asset, dest, &mut on_progress).await;
    if result.is_err() {
        let _ = fs::remove_file(dest);
    }
    result
}

async fn download_inner(
    client: &Client,
    asset: &EngineAsset,
    dest: &Path,
    on_progress: &mut impl FnMut(u64, u64),
) -> Result<(), String> {
    let resp = client
        .get(&asset.url)
        .header("User-Agent", "LikarDesk")
        .send()
        .await
        .map_err(|e| UiText::new("err_download").arg("detail", e))?;
    if !resp.status().is_success() {
        return Err(UiText::new("err_download").arg("detail", format!("HTTP {}", resp.status())).into());
    }

    let total = resp.content_length().unwrap_or(0);
    let mut file = File::create(dest).map_err(|e| format!("Failed to create archive file: {}", e))?;
    let mut hasher = Sha256::new();
    let mut done: u64 = 0;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| UiText::new("err_download").arg("detail", e))?;
        hasher.update(&bytes);
        file.write_all(&bytes).map_err(|e| format!("Disk write error: {}", e))?;
        done += bytes.len() as u64;
        on_progress(done, total);
    }
    file.flush().map_err(|e| format!("Disk write error: {}", e))?;

    let actual = hex(&hasher.finalize());
    if !matches(asset, &actual) {
        return Err(format!(
            "The downloaded engine failed its integrity check and was deleted. Nothing was installed. Please try again; if it repeats, report it.\nExpected SHA-256: {}\nReceived: {}",
            asset.sha256, actual
        ));
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

/// A helper process that does not flash a console window over the app on Windows.
pub fn quiet_command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Unpacks an already verified .tar.gz into `dest` (created if missing).
pub fn unpack(archive: &Path, dest: &Path) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(|e| format!("Failed to create engine directory: {}", e))?;
    let file = File::open(archive).map_err(|e| format!("Cannot open engine archive: {}", e))?;
    // `unpack` refuses entries that would land outside `dest`
    tar::Archive::new(GzDecoder::new(BufReader::new(file)))
        .unpack(dest)
        .map_err(|e| format!("Failed to unpack portable engine: {}", e))
}

pub fn find_binary(engine_dir: &Path) -> Option<PathBuf> {
    let name = if cfg!(windows) { "ollama.exe" } else { "ollama" };
    [engine_dir.join(name), engine_dir.join("bin").join(name)]
        .into_iter()
        .find(|p| p.is_file())
}

/// The engine shipped inside the app package (Microsoft Store build). That folder is
/// read-only, so nothing can be added to it later.
pub fn bundled_binary(resource_dir: Option<&Path>) -> Option<PathBuf> {
    find_binary(&resource_dir?.join("ollama"))
}

pub fn nvidia_installed(engine_dir: &Path) -> bool {
    fs::read_dir(engine_dir.join("lib").join("ollama"))
        .map(|d| d.flatten().any(|e| e.file_name().to_string_lossy().starts_with("cuda_")))
        .unwrap_or(false)
}

/// Unpacks next to the current engine and swaps the folders, so a failed update
/// leaves the working engine in place.
pub fn install_fresh(archive: &Path, engine_dir: &Path) -> Result<(), String> {
    let staging = engine_dir.with_extension("new");
    let backup = engine_dir.with_extension("old");
    let _ = fs::remove_dir_all(&staging);
    let _ = fs::remove_dir_all(&backup);

    let prepared = unpack(archive, &staging).and_then(|_| {
        let bin = find_binary(&staging)
            .ok_or_else(|| "The engine archive does not contain the engine program.".to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&bin, fs::Permissions::from_mode(0o755))
                .map_err(|e| format!("Cannot make the engine executable: {}", e))?;
        }
        let _ = bin;
        Ok(())
    });
    if let Err(e) = prepared {
        let _ = fs::remove_dir_all(&staging);
        return Err(e);
    }

    if engine_dir.exists() {
        fs::rename(engine_dir, &backup)
            .map_err(|e| format!("Cannot replace the current engine: {}", e))?;
    }
    if let Err(e) = fs::rename(&staging, engine_dir) {
        let _ = fs::rename(&backup, engine_dir);
        return Err(format!("Cannot move the new engine into place: {}", e));
    }
    let _ = fs::remove_dir_all(&backup);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{write::GzEncoder, Compression};
    use std::io::Read;
    use std::net::TcpListener;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("likardesk-{}-{}", name, uuid::Uuid::new_v4()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn targz(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut b = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for (path, data) in entries {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            b.append_data(&mut h, path, *data).unwrap();
        }
        b.into_inner().unwrap().finish().unwrap()
    }

    /// One-shot local HTTP server.
    fn serve(body: Vec<u8>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let _ = s.read(&mut [0u8; 2048]);
            let _ = s.write_all(
                format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes(),
            );
            let _ = s.write_all(&body);
        });
        format!("http://{}/engine.tar.gz", addr)
    }

    const BIN: &str = if cfg!(windows) { "ollama.exe" } else { "bin/ollama" };

    #[tokio::test]
    async fn accepts_the_expected_file_and_deletes_a_tampered_one() {
        let dir = temp_dir("verify");
        let body = targz(&[(BIN, b"engine")]);
        let good = hex(&Sha256::digest(&body));
        let dest = dir.join("engine.tar.gz");

        let ok = EngineAsset { url: serve(body.clone()), sha256: good.to_uppercase(), size_mb: 1 };
        download_verified(&Client::new(), &ok, &dest, |_, _| {}).await.unwrap();
        assert!(dest.exists());

        let mut tampered = body;
        *tampered.last_mut().unwrap() ^= 1;
        let bad = EngineAsset { url: serve(tampered), sha256: good, size_mb: 1 };
        let err = download_verified(&Client::new(), &bad, &dest, |_, _| {}).await.unwrap_err();
        assert!(err.contains("integrity check"));
        assert!(!dest.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failed_update_keeps_the_working_engine() {
        let dir = temp_dir("swap");
        let engine = dir.join("engine");
        let archive = dir.join("e.tar.gz");

        fs::write(&archive, targz(&[(BIN, b"v1"), ("lib/ollama/x", b"1")])).unwrap();
        install_fresh(&archive, &engine).unwrap();
        assert_eq!(fs::read(find_binary(&engine).unwrap()).unwrap(), b"v1");

        fs::write(&archive, targz(&[("README", b"no engine here")])).unwrap();
        assert!(install_fresh(&archive, &engine).is_err());
        fs::write(&archive, b"not an archive").unwrap();
        assert!(install_fresh(&archive, &engine).is_err());
        assert_eq!(fs::read(find_binary(&engine).unwrap()).unwrap(), b"v1");

        fs::write(&archive, targz(&[(BIN, b"v2")])).unwrap();
        install_fresh(&archive, &engine).unwrap();
        assert_eq!(fs::read(find_binary(&engine).unwrap()).unwrap(), b"v2");
        assert!(!engine.join("lib").exists(), "old files are gone");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2, "no leftovers");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn finds_the_engine_shipped_inside_the_package() {
        let dir = temp_dir("bundled");
        assert_eq!(bundled_binary(None), None);
        assert_eq!(bundled_binary(Some(&dir)), None);

        let bin = dir.join("ollama").join(BIN);
        fs::create_dir_all(bin.parent().unwrap()).unwrap();
        fs::write(&bin, b"engine").unwrap();
        assert_eq!(bundled_binary(Some(&dir)), Some(bin));
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn unpacks_links_between_libraries() {
        let dir = temp_dir("links");
        let mut b = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        let mut h = tar::Header::new_gnu();
        h.set_size(6);
        h.set_mode(0o755);
        b.append_data(&mut h, BIN, &b"engine"[..]).unwrap();
        let mut link = tar::Header::new_gnu();
        link.set_entry_type(tar::EntryType::Symlink);
        link.set_size(0);
        b.append_link(&mut link, "lib/ollama/libggml.so", "libggml.so.1").unwrap();
        let archive = dir.join("e.tar.gz");
        fs::write(&archive, b.into_inner().unwrap().finish().unwrap()).unwrap();

        let engine = dir.join("engine");
        install_fresh(&archive, &engine).unwrap();
        assert_eq!(fs::read_link(engine.join("lib/ollama/libggml.so")).unwrap(), PathBuf::from("libggml.so.1"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn uses_the_archive_from_the_installer_only_when_it_is_intact() {
        let dir = temp_dir("shipped");
        let body = targz(&[(BIN, b"engine")]);
        let asset = EngineAsset {
            url: "https://example.org/engine.tar.gz".into(),
            sha256: hex(&Sha256::digest(&body)),
            size_mb: 1,
        };
        let shipped = dir.join("engine-package").join("engine.tar.gz");
        let dest = dir.join("copy.tar.gz");
        assert!(!copy_shipped(None, &asset, &dest));
        assert!(!copy_shipped(Some(&dir), &asset, &dest), "nothing is shipped");

        fs::create_dir_all(shipped.parent().unwrap()).unwrap();
        fs::write(&shipped, &body).unwrap();
        assert!(copy_shipped(Some(&dir), &asset, &dest));
        assert_eq!(fs::read(&dest).unwrap(), body);

        fs::write(&shipped, b"tampered").unwrap();
        assert!(!copy_shipped(Some(&dir), &asset, &dest));
        assert!(!dest.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn manifest_pins_every_platform() {
        let m = manifest();
        for key in ["macos", "windows-x86_64", "windows-aarch64", "linux-x86_64", "linux-aarch64"] {
            let a = &m.assets[key];
            assert!(a.url.starts_with("https://github.com/"), "{key}");
            assert!(!a.url.contains("/latest/"), "{key} is not pinned");
            assert!(a.sha256.len() == 64 && a.size_mb > 0, "{key}");
            assert!(a.url.ends_with(".tgz") || a.url.ends_with(".tar.gz"), "{key} cannot be unpacked");
        }
        for a in m.nvidia_addons.values() {
            assert!(a.sha256.len() == 64 && a.url.ends_with(".tar.gz"));
        }
    }

    /// Real 189 MB download: `cargo test real_engine -- --ignored`
    #[tokio::test]
    #[ignore]
    async fn real_engine_downloads_and_runs() {
        let dir = temp_dir("real");
        let asset = main_asset().unwrap();
        let archive = dir.join(file_name(asset));
        download_verified(&Client::new(), asset, &archive, |_, _| {}).await.unwrap();
        install_fresh(&archive, &dir.join("engine")).unwrap();
        let out = Command::new(find_binary(&dir.join("engine")).unwrap()).arg("--version").output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
        fs::remove_dir_all(&dir).unwrap();
        assert!(text.contains(version().trim_start_matches('v')), "{text}");
    }
}
