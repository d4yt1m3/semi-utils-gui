use std::time::Duration;

use semver::Version;
use serde::{Deserialize, Serialize};
use tauri_plugin_opener::OpenerExt;

const REPOSITORY: &str = "d4yt1m3/semi-utils-gui";

/// The branch that holds the updater manifests, one file per version.
///
/// The manifest of a version never changes, so the file name contains the
/// version and the CDN can cache it forever.
#[cfg(any(windows, test))]
const UPDATER_ENDPOINT: &str =
    "https://raw.githubusercontent.com/d4yt1m3/semi-utils-gui/latest/updater";

/// The URL of the updater manifest of a version.
#[cfg(any(windows, test))]
fn manifest_url(version: &Version) -> String {
    format!("{UPDATER_ENDPOINT}/{version}.json")
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    body: Option<String>,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: u64,
}

impl Release {
    fn has_asset(&self, matches: impl Fn(&str) -> bool) -> bool {
        self.assets
            .iter()
            .any(|asset| asset.state == "uploaded" && asset.size > 0 && matches(&asset.name))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableUpdate {
    version: String,
    notes: String,
    can_install: bool,
}

#[tauri::command]
pub async fn check_app_update(app: tauri::AppHandle) -> Result<Option<AvailableUpdate>, String> {
    let current = &app.package_info().version;
    let releases: Vec<Release> = reqwest::Client::builder()
        .user_agent("Semi-Utils-Pro")
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|err| err.to_string())?
        .get(format!(
            "https://api.github.com/repos/{REPOSITORY}/releases?per_page=100"
        ))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|err| err.to_string())?
        .json()
        .await
        .map_err(|err| err.to_string())?;

    let can_install = cfg!(all(target_os = "windows", target_arch = "x86_64"))
        && option_env!("SEMI_UTILS_UPDATER_PUBKEY").is_some();
    Ok(releases
        .into_iter()
        .filter_map(|release| {
            let version = Version::parse(release.tag_name.strip_prefix('v')?).ok()?;
            if release.draft
                || version.cmp_precedence(current).is_le()
                || (current.pre.is_empty() && (release.prerelease || !version.pre.is_empty()))
            {
                return None;
            }
            let compatible = match (std::env::consts::OS, std::env::consts::ARCH) {
                ("macos", "aarch64") => release.has_asset(|name| name.ends_with("_aarch64.dmg")),
                ("macos", "x86_64") => release.has_asset(|name| name.ends_with("_x64.dmg")),
                ("windows", "x86_64") => {
                    release.has_asset(|name| name.ends_with("_x64-setup.exe"))
                }
                _ => false,
            };
            compatible.then_some((version, release.body))
        })
        .max_by(|(left, _), (right, _)| left.cmp_precedence(right))
        .map(|(version, notes)| AvailableUpdate {
            version: version.to_string(),
            notes: notes.unwrap_or_default(),
            can_install,
        }))
}

#[tauri::command]
pub fn open_app_releases(app: tauri::AppHandle, version: Option<String>) -> Result<(), String> {
    let mut url = format!("https://github.com/{REPOSITORY}/releases");
    if let Some(version) = version {
        let version = Version::parse(&version).map_err(|err| err.to_string())?;
        url.push_str(&format!("/tag/v{version}"));
    }
    app.opener()
        .open_url(url, None::<String>)
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn install_app_update(
    app: tauri::AppHandle,
    version: String,
    progress: tauri::ipc::Channel<Option<u64>>,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        use tauri_plugin_updater::UpdaterExt;

        let version = Version::parse(&version).map_err(|err| err.to_string())?;
        let key = option_env!("SEMI_UTILS_UPDATER_PUBKEY").ok_or("当前构建未配置更新公钥")?;
        // The manifest of a version lives on the `latest` branch, so that
        // the release page only carries the installers.
        let endpoint = manifest_url(&version).parse().map_err(|_| "更新地址无效")?;
        let update = app
            .updater_builder()
            .pubkey(key)
            .endpoints(vec![endpoint])
            .and_then(|builder| builder.timeout(Duration::from_secs(300)).build())
            .map_err(|err| err.to_string())?
            .check()
            .await
            .map_err(|err| format!("无法获取更新清单: {err}"))?
            .ok_or("此版本已不可用")?;
        if update.version != version.to_string() {
            return Err("更新清单版本与所选版本不一致".into());
        }
        let mut downloaded = 0;
        update
            .download_and_install(
                |chunk, total| {
                    downloaded += chunk as u64;
                    let percent = total
                        .filter(|total| *total > 0)
                        .map(|total| (downloaded.saturating_mul(100) / total).min(100));
                    let _ = progress.send(percent);
                },
                || {},
            )
            .await
            .map_err(|err| err.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = (app, version, progress);
        Err("当前平台请前往 GitHub 下载更新".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manifest_of_a_version_lives_on_the_latest_branch() {
        let version = Version::parse("3.0.0-beta.8").unwrap();
        assert_eq!(
            manifest_url(&version),
            "https://raw.githubusercontent.com/d4yt1m3/semi-utils-gui/latest/updater/3.0.0-beta.8.json"
        );
    }

    #[test]
    fn a_prerelease_keeps_its_suffix_in_the_file_name() {
        let version = Version::parse("3.0.0-beta.8").unwrap();
        assert!(manifest_url(&version).ends_with("/3.0.0-beta.8.json"));
    }
}
