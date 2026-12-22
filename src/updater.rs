use std::fs;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};
use url::Url;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const LATEST_API: &str = "https://api.github.com/repos/MaxwellMVP/Aegis/releases/latest";

#[derive(Clone, Debug, Serialize)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub available: bool,
    #[serde(skip_serializing)]
    pub asset_url: Option<String>,
    #[serde(skip_serializing)]
    pub asset_name: Option<String>,
    #[serde(skip_serializing)]
    pub sha256_url: Option<String>,
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let clean = raw.trim().strip_prefix('v').unwrap_or(raw.trim());
    let mut parts = clean.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch_part = parts.next()?;
    let patch = patch_part
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()?;
    Some((major, minor, patch))
}

fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

fn allowed_download_url(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    if raw.contains(['"', '\'', '\n', '\r'])
        || raw.contains("..")
        || lower.contains("%2e")
        || lower.contains('\\')
    {
        return false;
    }
    let Ok(parsed) = Url::parse(raw) else {
        return false;
    };
    parsed.scheme() == "https"
        && parsed.host_str() == Some("github.com")
        && parsed.port().is_none()
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && parsed.query().is_none()
        && parsed.fragment().is_none()
        && parsed
            .path()
            .starts_with("/MaxwellMVP/Aegis/releases/download/")
}

pub fn cleanup_old_updates() {
    let Ok(entries) = fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with("aegis-update-") {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

pub fn check_update(portable: bool) -> Result<UpdateInfo, &'static str> {
    cleanup_old_updates();
    let script = format!(
        "[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; \
         [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false); \
         (Invoke-WebRequest -UseBasicParsing -Uri '{LATEST_API}' -Headers @{{'User-Agent'='Aegis-Updater'}} -TimeoutSec 15).Content"
    );
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|_| "Не вдалося запустити перевірку оновлень.")?;
    if !output.status.success() {
        return Err("Не вдалося перевірити оновлення на GitHub.");
    }
    let release: GitHubRelease = serde_json::from_slice(&output.stdout)
        .map_err(|_| "Отримано некоректну відповідь від GitHub.")?;

    let current = env!("CARGO_PKG_VERSION").to_owned();
    let latest = release
        .tag_name
        .trim()
        .strip_prefix('v')
        .unwrap_or(release.tag_name.trim())
        .to_owned();
    let available = is_newer(&latest, &current);

    let suffix = if portable {
        "-Windows-x64-Portable.zip"
    } else {
        "-Windows-x64-Setup.exe"
    };
    let asset = release
        .assets
        .iter()
        .find(|asset| asset.name.starts_with("Aegis-") && asset.name.ends_with(suffix));
    let sums = release
        .assets
        .iter()
        .find(|asset| asset.name == "SHA256SUMS.txt");

    let (asset_url, asset_name) = match asset {
        Some(a) if allowed_download_url(&a.browser_download_url) => {
            (Some(a.browser_download_url.clone()), Some(a.name.clone()))
        }
        _ => (None, None),
    };
    let sha256_url = sums
        .filter(|s| allowed_download_url(&s.browser_download_url))
        .map(|s| s.browser_download_url.clone());

    Ok(UpdateInfo {
        current,
        latest,
        available,
        asset_url,
        asset_name,
        sha256_url,
    })
}

pub fn install_update(portable: bool, info: &UpdateInfo) -> Result<(), &'static str> {
    if !info.available {
        return Err("Ви вже використовуєте актуальну версію.");
    }
    let asset_url = info
        .asset_url
        .as_deref()
        .filter(|u| allowed_download_url(u))
        .ok_or("У релізі не знайдено файл оновлення.")?;
    let asset_name = info
        .asset_name
        .as_deref()
        .filter(|n| !n.contains(['/', '\\', '"', '\'']))
        .ok_or("Некоректне ім'я файлу оновлення.")?;
    let sha256_url = info
        .sha256_url
        .as_deref()
        .filter(|u| allowed_download_url(u))
        .ok_or("У релізі відсутній SHA256SUMS.txt для перевірки цілісності.")?;

    let temp_dir = tempfile::Builder::new()
        .prefix("aegis-update-")
        .tempdir()
        .map_err(|_| "Не вдалося створити тимчасову папку для оновлення.")?
        .keep();

    let sums_path = temp_dir.join("SHA256SUMS.txt");
    let asset_path = temp_dir.join(asset_name);

    download_and_verify(sha256_url, &sums_path, asset_url, &asset_path, asset_name)?;

    if portable {
        launch_portable_updater(&temp_dir, &asset_path)?;
    } else {
        Command::new(&asset_path)
            .args(["/SILENT", "/CLOSEAPPLICATIONS", "/RESTARTAPPLICATIONS"])
            .spawn()
            .map_err(|_| "Не вдалося запустити інсталятор оновлення.")?;
    }
    Ok(())
}

fn download_and_verify(
    sha256_url: &str,
    sums_path: &Path,
    asset_url: &str,
    asset_path: &Path,
    asset_name: &str,
) -> Result<(), &'static str> {
    let temp_dir = asset_path
        .parent()
        .ok_or("Не вдалося визначити тимчасову папку.")?;
    let script_path = temp_dir.join("download.ps1");
    let script = r#"param([string]$SumsUrl, [string]$SumsPath, [string]$AssetUrl, [string]$AssetPath, [string]$AssetName)
$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
Invoke-WebRequest -UseBasicParsing -Uri $SumsUrl -OutFile $SumsPath -TimeoutSec 20
Invoke-WebRequest -UseBasicParsing -Uri $AssetUrl -OutFile $AssetPath -TimeoutSec 120
$expected = Get-Content -LiteralPath $SumsPath | Where-Object { $_ -match ('\s+' + [Regex]::Escape($AssetName) + '$') } | Select-Object -First 1
if (-not $expected) { throw 'missing checksum' }
$expectedHash = ($expected -split '\s+')[0].ToLowerInvariant()
$actualHash = (Get-FileHash -LiteralPath $AssetPath -Algorithm SHA256).Hash.ToLowerInvariant()
if ($actualHash -ne $expectedHash) { throw 'checksum mismatch' }
"#;
    if fs::write(&script_path, script).is_err() {
        let _ = fs::remove_dir_all(temp_dir);
        return Err("Не вдалося підготувати скрипт завантаження.");
    }
    let script_str = script_path.to_string_lossy();
    let sums = sums_path.to_string_lossy();
    let asset = asset_path.to_string_lossy();
    let status = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
            script_str.as_ref(),
            sha256_url,
            sums.as_ref(),
            asset_url,
            asset.as_ref(),
            asset_name,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|_| "Не вдалося завантажити оновлення.")?;
    if !status.success() {
        let _ = fs::remove_dir_all(temp_dir);
        return Err("Не вдалося завантажити або перевірити SHA-256 оновлення.");
    }
    Ok(())
}

fn launch_portable_updater(temp_dir: &Path, zip_path: &Path) -> Result<(), &'static str> {
    let exe_path = std::env::current_exe().map_err(|_| "Не вдалося визначити шлях до aegis.exe.")?;
    let install_dir = exe_path
        .parent()
        .ok_or("Не вдалося визначити папку програми.")?;
    let pid = std::process::id().to_string();
    let script_path = temp_dir.join("apply-update.ps1");
    let script = r#"param([int]$ParentPid, [string]$ZipPath, [string]$InstallDir, [string]$ExePath, [string]$TempDir)
$ErrorActionPreference = 'Stop'
for ($i = 0; $i -lt 240; $i++) {
  if (!(Get-Process -Id $ParentPid -ErrorAction SilentlyContinue)) { break }
  Start-Sleep -Milliseconds 250
}
$stage = Join-Path $TempDir 'stage'
Expand-Archive -LiteralPath $ZipPath -DestinationPath $stage -Force
$backup = @()
try {
  Get-ChildItem -LiteralPath $stage -Force | ForEach-Object {
    if ($_.Name -ne 'data' -and $_.Name -ne '.portable') {
      $dest = Join-Path $InstallDir $_.Name
      if (Test-Path -LiteralPath $dest) {
        $old = "$dest.old"
        if (Test-Path -LiteralPath $old) { Remove-Item -LiteralPath $old -Recurse -Force }
        Move-Item -LiteralPath $dest -Destination $old -Force
        $backup += ,@($dest, $old)
      }
      Copy-Item -LiteralPath $_.FullName -Destination $dest -Recurse -Force
    }
  }
  foreach ($pair in $backup) {
    Remove-Item -LiteralPath $pair[1] -Recurse -Force -ErrorAction SilentlyContinue
  }
} catch {
  foreach ($pair in $backup) {
    if (Test-Path -LiteralPath $pair[1]) {
      Remove-Item -LiteralPath $pair[0] -Recurse -Force -ErrorAction SilentlyContinue
      Move-Item -LiteralPath $pair[1] -Destination $pair[0] -Force -ErrorAction SilentlyContinue
    }
  }
  throw
}
Start-Process -FilePath $ExePath
Start-Sleep -Seconds 2
Remove-Item -LiteralPath $TempDir -Recurse -Force -ErrorAction SilentlyContinue
"#;
    fs::write(&script_path, script).map_err(|_| "Не вдалося підготувати скрипт оновлення.")?;
    let script_str = script_path.to_string_lossy();
    let zip_str = zip_path.to_string_lossy();
    let install_str = install_dir.to_string_lossy();
    let exe_str = exe_path.to_string_lossy();
    let temp_str = temp_dir.to_string_lossy();
    Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
            script_str.as_ref(),
            &pid,
            zip_str.as_ref(),
            install_str.as_ref(),
            exe_str.as_ref(),
            temp_str.as_ref(),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|_| "Не вдалося запустити оновлення Portable-версії.")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_and_url_allowlist_work() {
        assert!(is_newer("0.5.1", "0.5.0"));
        assert!(is_newer("0.10.0", "0.5.0"));
        assert!(!is_newer("0.5.0", "0.5.0"));
        assert!(!is_newer("0.4.9", "0.5.0"));
        assert!(allowed_download_url(
            "https://github.com/MaxwellMVP/Aegis/releases/download/v0.5.1/Aegis-0.5.1-Windows-x64-Setup.exe"
        ));
        assert!(!allowed_download_url("https://evil.example.com/setup.exe"));
        assert!(!allowed_download_url(
            "https://github.com/MaxwellMVP/Aegis/releases/download/v0.5.1/a.exe';calc"
        ));
        assert!(!allowed_download_url(
            "https://github.com/MaxwellMVP/Aegis/releases/download/../../../other/repo/a.exe"
        ));
    }
}
