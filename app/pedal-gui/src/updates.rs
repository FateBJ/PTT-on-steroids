//! GitHub release lookup, downloads, and UF2/self-update helpers.

use std::cmp::Ordering;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::time::{Duration, Instant};

use serde_json::Value;

pub const REPO: &str = "FateBJ/PTT-on-steroids";
pub const FIRMWARE_ASSET: &str = "ptt-pedal.uf2";

#[derive(Clone, Debug)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Clone, Debug)]
pub struct ReleaseInfo {
    pub tag: String,
    pub html_url: String,
    pub assets: Vec<Asset>,
}

impl ReleaseInfo {
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|asset| asset.name == name)
    }

    pub fn firmware_asset(&self) -> Option<&Asset> {
        self.asset(FIRMWARE_ASSET)
    }
}

#[derive(Clone, Debug)]
pub struct PreparedFirmware {
    pub tag: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug)]
pub struct PreparedGuiUpdate {
    pub version: String,
    /// The file that has to be replaced (the running binary or the AppImage).
    pub target: PathBuf,
    /// The downloaded replacement, in the same directory as `target`.
    pub new_path: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlashPhase {
    Waiting,
    Found,
    Writing,
    Rebooting,
}

/// The version of the GUI. Release builds get the tag explicitly from CI;
/// local builds fall back to the Cargo package version.
pub fn current_gui_version() -> &'static str {
    let version = option_env!("PTT_GUI_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
    version.strip_prefix('v').unwrap_or(version)
}

fn version_parts(version: &str) -> Vec<u64> {
    version
        .trim_start_matches('v')
        .split(|c| c == '.' || c == '-' || c == '+')
        .map_while(|part| part.parse::<u64>().ok())
        .collect()
}

pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let mut a = version_parts(a);
    let mut b = version_parts(b);
    let len = a.len().max(b.len());
    a.resize(len, 0);
    b.resize(len, 0);
    a.cmp(&b)
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    compare_versions(latest, current) == Ordering::Greater
}

pub fn gui_asset(release: &ReleaseInfo) -> Option<&Asset> {
    if std::env::var_os("APPIMAGE").is_some() {
        return release
            .assets
            .iter()
            .find(|asset| asset.name.to_ascii_lowercase().ends_with(".appimage"));
    }

    if cfg!(windows) {
        release.asset("pedal-gui.exe")
    } else {
        release.asset("pedal-gui")
    }
}

/// The path that a GUI update must replace.
pub fn gui_target_path() -> Result<PathBuf, String> {
    if let Some(appimage) = std::env::var_os("APPIMAGE") {
        if !appimage.is_empty() {
            return Ok(PathBuf::from(appimage));
        }
    }

    std::env::current_exe().map_err(|err| format!("current executable: {err}"))
}

/// A temporary name in the same directory as the target, so the final rename
/// stays atomic and does not cross filesystems.
pub fn gui_new_path(target: &Path) -> Result<PathBuf, String> {
    let name = target
        .file_name()
        .ok_or_else(|| "invalid executable path".to_string())?
        .to_string_lossy();
    Ok(target.with_file_name(format!(".{name}.{}.new", std::process::id())))
}

pub fn firmware_temp_path() -> PathBuf {
    std::env::temp_dir().join(format!("ptt-pedal-{}.uf2", std::process::id()))
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent("ptt-pedal-gui")
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .build()
}

fn http_error(error: ureq::Error) -> String {
    match error {
        ureq::Error::Status(code, response) => {
            let body = response.into_string().unwrap_or_default();
            let body: String = body.chars().take(240).collect();
            if body.is_empty() {
                format!("GitHub: HTTP {code}")
            } else {
                format!("GitHub: HTTP {code}: {body}")
            }
        }
        ureq::Error::Transport(error) => format!("GitHub: {error}"),
    }
}

fn parse_release(value: &Value) -> Result<ReleaseInfo, String> {
    let tag = value
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or_else(|| "GitHub API: no release tag".to_string())?
        .to_string();
    let html_url = value
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let assets = value
        .get("assets")
        .and_then(Value::as_array)
        .map(|assets| {
            assets
                .iter()
                .filter_map(|asset| {
                    Some(Asset {
                        name: asset.get("name")?.as_str()?.to_string(),
                        url: asset.get("browser_download_url")?.as_str()?.to_string(),
                        size: asset.get("size").and_then(Value::as_u64).unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(ReleaseInfo {
        tag,
        html_url,
        assets,
    })
}

pub fn fetch_latest_release() -> Result<ReleaseInfo, String> {
    let url = std::env::var("PTT_GUI_RELEASES_API").unwrap_or_else(|_| {
        format!("https://api.github.com/repos/{REPO}/releases/latest")
    });
    let response = agent()
        .get(&url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(http_error)?;
    let body = response
        .into_string()
        .map_err(|err| format!("GitHub API: {err}"))?;
    let value: Value =
        serde_json::from_str(&body).map_err(|err| format!("GitHub API JSON: {err}"))?;
    parse_release(&value)
}

/// Download `url` to `dest`, reporting (downloaded bytes, total bytes).
pub fn download_asset(
    url: &str,
    dest: &Path,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<u64, String> {
    let response = agent().get(url).call().map_err(http_error)?;
    let total = response
        .header("Content-Length")
        .and_then(|value| value.parse::<u64>().ok());
    let mut reader = response.into_reader();
    let file = File::create(dest)
        .map_err(|err| format!("create {}: {err}", dest.display()))?;
    let mut writer = std::io::BufWriter::new(file);
    let mut buffer = [0u8; 64 * 1024];
    let mut downloaded = 0u64;

    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|err| format!("download: {err}"))?;
        if read == 0 {
            break;
        }
        writer
            .write_all(&buffer[..read])
            .map_err(|err| format!("write {}: {err}", dest.display()))?;
        downloaded += read as u64;
        progress(downloaded, total);
    }

    writer
        .flush()
        .map_err(|err| format!("write {}: {err}", dest.display()))?;
    let file = writer
        .into_inner()
        .map_err(|err| format!("write {}: {err}", dest.display()))?;
    file.sync_all()
        .map_err(|err| format!("sync {}: {err}", dest.display()))?;
    progress(downloaded, total);
    Ok(downloaded)
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mut permissions = fs::metadata(path)
        .map_err(|err| format!("{}: {err}", path.display()))?
        .permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(path, permissions).map_err(|err| format!("{}: {err}", path.display()))
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> Result<(), String> {
    Ok(())
}

/// Replace the running binary (or AppImage) with the downloaded one.
///
/// Linux allows replacing a running executable via rename. On Windows this
/// is done by a helper script after the process exits; see
/// `spawn_windows_update`.
pub fn install_gui_update(update: &PreparedGuiUpdate) -> Result<(), String> {
    make_executable(&update.new_path)?;
    fs::rename(&update.new_path, &update.target)
        .map_err(|err| format!("replace {}: {err}", update.target.display()))
}

#[cfg(windows)]
pub fn spawn_windows_update(update: &PreparedGuiUpdate, port: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let batch = std::env::temp_dir().join(format!(
        "ptt-pedal-update-{}.cmd",
        std::process::id()
    ));
    let new_path = update.new_path.display();
    let target = update.target.display();
    let start = if port.is_empty() {
        format!("start \"\" \"{target}\"")
    } else {
        format!("start \"\" \"{target}\" \"{port}\"")
    };
    let script = format!(
        "@echo off\r\n\
         setlocal\r\n\
         ping 127.0.0.1 -n 3 >nul\r\n\
         set tries=0\r\n\
         :retry\r\n\
         move /Y \"{new_path}\" \"{target}\" >nul 2>&1\r\n\
         if not errorlevel 1 goto done\r\n\
         set /a tries+=1\r\n\
         if %tries% GEQ 30 goto fail\r\n\
         ping 127.0.0.1 -n 1 >nul\r\n\
         goto retry\r\n\
         :done\r\n\
         {start}\r\n\
         del \"%~f0\"\r\n\
         exit /b\r\n\
         :fail\r\n\
         exit /b\r\n"
    );
    fs::write(&batch, script).map_err(|err| format!("write {}: {err}", batch.display()))?;

    let batch_arg = batch.to_string_lossy().into_owned();
    Command::new("cmd")
        .args(["/C", batch_arg.as_str()])
        .creation_flags(0x08000000)
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("start update helper: {err}"))
}

/// Is this mountpoint a UF2 bootloader volume?
fn is_uf2_mount(root: &Path) -> bool {
    let info = root.join("INFO_UF2.TXT");
    let Ok(text) = fs::read_to_string(info) else {
        return false;
    };
    text.to_ascii_lowercase().contains("uf2")
}

fn unescape_mount(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\\'
            && index + 3 < bytes.len()
            && bytes[index + 1..=index + 3]
                .iter()
                .all(|byte| (b'0'..=b'7').contains(byte))
        {
            let parsed = ((bytes[index + 1] - b'0') << 6)
                | ((bytes[index + 2] - b'0') << 3)
                | (bytes[index + 3] - b'0');
            out.push(parsed);
            index += 4;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(target_os = "linux")]
pub fn find_uf2_mount() -> Option<PathBuf> {
    let mounts = fs::read_to_string("/proc/mounts").ok()?;
    for line in mounts.lines() {
        let mut columns = line.split_whitespace();
        let _device = columns.next()?;
        let mountpoint = columns.next()?;
        let mountpoint = PathBuf::from(unescape_mount(mountpoint));
        if is_uf2_mount(&mountpoint) {
            return Some(mountpoint);
        }
    }
    None
}

/// Mount a UF2 bootloader volume that is present but not auto-mounted.
/// The pedal's nice!nano bootloader exposes a FAT volume labelled NICENANO.
#[cfg(target_os = "linux")]
fn mount_uf2_volume() -> Option<PathBuf> {
    let entries = fs::read_dir("/dev/disk/by-label").ok()?;
    let mut candidates: Vec<PathBuf> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_ascii_uppercase();
            let likely = ["NICENANO", "PRO_MICRO", "NRF52", "UF2"]
                .iter()
                .any(|needle| name.contains(needle));
            likely.then(|| entry.path())
        })
        .collect();
    candidates.sort();

    for device in candidates {
        let _ = std::process::Command::new("udisksctl")
            .arg("mount")
            .arg("-b")
            .arg(&device)
            .arg("--no-user-interaction")
            .output();
        if let Some(mount) = find_uf2_mount() {
            return Some(mount);
        }
    }
    None
}

#[cfg(not(target_os = "linux"))]
fn mount_uf2_volume() -> Option<PathBuf> {
    None
}

#[cfg(windows)]
pub fn find_uf2_mount() -> Option<PathBuf> {
    for letter in b'A'..=b'Z' {
        let root = PathBuf::from(format!("{}:\\", letter as char));
        if is_uf2_mount(&root) {
            return Some(root);
        }
    }
    None
}

#[cfg(target_os = "macos")]
pub fn find_uf2_mount() -> Option<PathBuf> {
    for entry in fs::read_dir("/Volumes").ok()?.flatten() {
        let root = entry.path();
        if is_uf2_mount(&root) {
            return Some(root);
        }
    }
    None
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
pub fn find_uf2_mount() -> Option<PathBuf> {
    None
}

/// Wait for the pedal's UF2 bootloader volume and copy the firmware onto it.
pub fn wait_for_uf2_and_flash<F: FnMut(FlashPhase)>(
    firmware: &Path,
    timeout: Duration,
    cancel: &AtomicBool,
    mut status: F,
) -> Result<(), String> {
    if !firmware.is_file() {
        return Err(format!("firmware file is missing: {}", firmware.display()));
    }

    status(FlashPhase::Waiting);
    let started = Instant::now();
    let mut last_mount_attempt: Option<Instant> = None;

    loop {
        if cancel.load(AtomicOrdering::Relaxed) {
            return Err("cancelled".to_string());
        }
        if let Some(mount) = find_uf2_mount() {
            status(FlashPhase::Found);
            if cancel.load(AtomicOrdering::Relaxed) {
                return Err("cancelled".to_string());
            }
            status(FlashPhase::Writing);
            let target = mount.join(FIRMWARE_ASSET);
            fs::copy(firmware, &target).map_err(|err| {
                format!("write {}: {err}", target.display())
            })?;
            status(FlashPhase::Rebooting);
            return Ok(());
        }
        if started.elapsed() >= timeout {
            return Err(
                "UF2 bootloader not found; double-press Reset or reconnect the pedal".to_string(),
            );
        }
        let mount_due = last_mount_attempt
            .map(|last| last.elapsed() >= Duration::from_secs(2))
            .unwrap_or(true);
        if mount_due {
            // A UF2 volume often appears without being auto-mounted.
            let _ = mount_uf2_volume();
            last_mount_attempt = Some(Instant::now());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically() {
        assert!(is_newer("v0.4.41", "0.4.40"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(!is_newer("0.4.41", "0.4.41"));
        assert!(!is_newer("v0.4.39", "0.4.40"));
        assert!(compare_versions("0.4.41", "0.4.41.0") == Ordering::Equal);
    }

    #[test]
    fn mount_escapes_are_decoded() {
        assert_eq!(unescape_mount("/media/me/My\\040Disk"), "/media/me/My Disk");
        assert_eq!(unescape_mount("/media/me/PRO_MICRO"), "/media/me/PRO_MICRO");
    }

    #[test]
    fn release_json_is_parsed() {
        let value = serde_json::json!({
            "tag_name": "v0.4.41",
            "html_url": "https://example.invalid/release",
            "assets": [
                {"name": "ptt-pedal.uf2", "browser_download_url": "https://example.invalid/fw", "size": 123},
                {"name": "pedal-gui", "browser_download_url": "https://example.invalid/gui", "size": 456}
            ]
        });
        let release = parse_release(&value).unwrap();
        assert_eq!(release.tag, "v0.4.41");
        assert_eq!(release.firmware_asset().unwrap().size, 123);
        assert_eq!(release.assets.len(), 2);
    }
}
