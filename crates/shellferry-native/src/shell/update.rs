//! `updateChecker.ts` and `updateStore.ts` for this app's own releases: GitHub pre-releases
//! tagged `gpui-v*`. `self_update` installs one where it can.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui_kit::*;
use serde::{Deserialize, Serialize};
use shellferry_core::paths;

use super::self_update::{self, Install, Step};
use crate::common::jobs;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const RELEASES_URL: &str = "https://api.github.com/repos/rzkfyn/openterm/releases?per_page=100";
const CHECK_INTERVAL: Duration = Duration::from_secs(30 * 60);
const STATUS_SHOWN: Duration = Duration::from_millis(3500);

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Release {
    pub tag: String,
    pub version: String,
    pub name: String,
    /// ISO 8601.
    pub published: String,
    pub notes: String,
    pub url: String,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

/// How a version is written for the user: the Tauri app has `v0.8.x` numbers of its own.
pub fn shown(version: &str) -> String {
    format!("Native v{version}")
}

impl Release {
    /// `shown` of the whole version in the tag, pre-release suffix included.
    pub fn label(&self) -> String {
        shown(self.tag.strip_prefix("gpui-v").unwrap_or(&self.version))
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Idle,
    Checking,
    UpToDate,
    Failed,
}

pub struct Updates {
    pub status: Status,
    /// Newest release, when it is newer than this build.
    pub available: Option<Release>,
    pub dismissed: bool,
    /// Newest first.
    pub releases: Vec<Release>,
    /// How this install replaces itself, if it can. Found with the first check.
    pub target: Option<Install>,
    pub step: Step,
    /// Clears the status after a moment.
    fade: Option<Task<()>>,
}

struct GlobalUpdates(Entity<Updates>);

impl Global for GlobalUpdates {}

pub fn init(cx: &mut App) {
    let updates = cx.new(|_| Updates {
        status: Status::Idle,
        available: None,
        dismissed: false,
        releases: Vec::new(),
        target: None,
        step: Step::Idle,
        fade: None,
    });
    cx.set_global(GlobalUpdates(updates));
    check(false, cx);
}

pub fn entity(cx: &App) -> Entity<Updates> {
    cx.global::<GlobalUpdates>().0.clone()
}

pub fn read(cx: &App) -> &Updates {
    cx.global::<GlobalUpdates>().0.read(cx)
}

pub fn dismiss(cx: &mut App) {
    entity(cx).update(cx, |updates, cx| {
        updates.dismissed = true;
        cx.notify();
    });
}

type Version = (u64, u64, u64);

/// Only `gpui-vX.Y.Z` tags count: `v*` releases belong to the Tauri app.
fn tag_version(tag: &str) -> Option<Version> {
    parse_version(tag.strip_prefix("gpui-v")?)
}

fn parse_version(text: &str) -> Option<Version> {
    let mut parts = text.splitn(3, '.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?;
    let digits = patch
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(patch.len());
    Some((major, minor, patch[..digits].parse().ok()?))
}

/// This app's published releases in GitHub's answer, highest version first.
fn parse_releases(json: &str, test: bool) -> Result<Vec<Release>, serde_json::Error> {
    // GitHub's `url` of an asset is its API address, so this is not `Asset`.
    #[derive(Deserialize)]
    struct File {
        name: String,
        browser_download_url: String,
        size: u64,
    }
    #[derive(Deserialize)]
    struct Item {
        tag_name: String,
        name: Option<String>,
        published_at: Option<String>,
        body: Option<String>,
        html_url: String,
        #[serde(default)]
        draft: bool,
        #[serde(default)]
        assets: Vec<File>,
    }
    let items: Vec<Item> = serde_json::from_str(json)?;
    let mut releases: Vec<(Version, Release)> = items
        .into_iter()
        .filter(|item| !item.draft && item.html_url.starts_with("https://"))
        .filter_map(|item| {
            let (major, minor, patch) = tag_version(&item.tag_name)?;
            let release = Release {
                version: format!("{major}.{minor}.{patch}"),
                name: item
                    .name
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| shown(&item.tag_name["gpui-v".len()..])),
                tag: item.tag_name,
                published: item.published_at.unwrap_or_default(),
                notes: item.body.unwrap_or_default(),
                url: item.html_url,
                assets: item
                    .assets
                    .into_iter()
                    .filter(|a| self_update::allowed_url(&a.browser_download_url, test))
                    .map(|a| Asset {
                        name: a.name,
                        url: a.browser_download_url,
                        size: a.size,
                    })
                    .collect(),
            };
            Some(((major, minor, patch), release))
        })
        .collect();
    releases.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(releases.into_iter().map(|(_, release)| release).collect())
}

pub fn is_newer(release: &Release, than: &str) -> bool {
    match (parse_version(&release.version), parse_version(than)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

#[derive(Serialize, Deserialize)]
struct Cache {
    checked_ms: u64,
    releases: Vec<Release>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn download(url: &str) -> Result<String, ureq::Error> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(5)))
        .build()
        .into();
    agent
        .get(url)
        .header("Accept", "application/vnd.github.v3+json")
        .header("User-Agent", "shellferry-native")
        .call()?
        .body_mut()
        .read_to_string()
}

/// The releases and whether they are current: fresh from GitHub, or cached for half an hour, or
/// stale after a failure. Blocking.
fn fetch(force: bool) -> (Vec<Release>, bool) {
    let source = self_update::source();
    // The update test must neither read nor leave a cache.
    let file = paths::config_dir()
        .ok()
        .filter(|_| !source.test)
        .map(|dir| dir.join("releases.json"));
    let cache: Option<Cache> = file
        .as_ref()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    if let Some(cache) = &cache {
        let age = now_ms().saturating_sub(cache.checked_ms);
        if !force && u128::from(age) < CHECK_INTERVAL.as_millis() {
            return (cache.releases.clone(), true);
        }
    }
    let downloaded = download(&source.releases)
        .map_err(|e| e.to_string())
        .and_then(|json| parse_releases(&json, source.test).map_err(|e| e.to_string()));
    match downloaded {
        Ok(releases) => {
            let cache = Cache {
                checked_ms: now_ms(),
                releases: releases.clone(),
            };
            if let (Some(file), Ok(json)) = (file, serde_json::to_vec(&cache)) {
                let _ = paths::write_atomic(&file, &json);
            }
            (releases, true)
        }
        Err(error) => {
            eprintln!("[ShellFerry] update check failed: {error}");
            (cache.map(|c| c.releases).unwrap_or_default(), false)
        }
    }
}

/// `force` skips the cache and reports a failure; the check at launch fails silently.
pub fn check(force: bool, cx: &mut App) {
    let updates = entity(cx);
    updates.update(cx, |updates, cx| {
        updates.status = Status::Checking;
        updates.fade = None;
        cx.notify();
    });
    let result = jobs::blocking(move || (fetch(force), self_update::this_install()));
    cx.spawn(async move |cx| {
        let Some(((releases, ok), target)) = result.await else {
            return;
        };
        updates.update(cx, |updates, cx| {
            let current = self_update::source().version;
            let newest = releases.first().filter(|r| is_newer(r, &current)).cloned();
            updates.target = target;
            updates.status = match (ok, &newest) {
                (true, None) => Status::UpToDate,
                (false, _) if force => Status::Failed,
                _ => Status::Idle,
            };
            updates.available = newest;
            updates.releases = releases;
            updates.fade = Some(cx.spawn(async move |updates, cx| {
                cx.background_executor().timer(STATUS_SHOWN).await;
                let _ = updates.update(cx, |updates, cx| {
                    updates.status = Status::Idle;
                    cx.notify();
                });
            }));
            cx.notify();
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::{is_newer, parse_releases, tag_version, Release};

    #[test]
    fn only_gpui_tags_are_offered() {
        assert_eq!(tag_version("gpui-v1.2.3-beta.1"), Some((1, 2, 3)));
        assert_eq!(tag_version("v0.8.7"), None);
        assert_eq!(tag_version("gpui-v1.2"), None);

        let item = |tag: &str, draft: bool| {
            format!(
                r#"{{"tag_name":"{tag}","html_url":"https://example.invalid/{tag}","draft":{draft}}}"#
            )
        };
        let json = format!(
            "[{},{},{},{}]",
            item("v9.9.9", false),
            item("gpui-v0.2.0", false),
            item("gpui-v0.10.0", false),
            item("gpui-v3.0.0", true),
        );
        let releases = parse_releases(&json, false).unwrap();
        let tags: Vec<&str> = releases.iter().map(|r| r.tag.as_str()).collect();
        assert_eq!(tags, ["gpui-v0.10.0", "gpui-v0.2.0"]);
        assert_eq!(releases[0].label(), "Native v0.10.0");
        assert_eq!(releases[0].name, "Native v0.10.0");
        assert!(is_newer(&releases[0], "0.9.9"));
        assert!(!is_newer(&releases[1], "0.2.0"));
    }

    #[test]
    fn assets_are_read_from_github_and_from_the_cache() {
        let asset = |url: &str| {
            // As GitHub sends it, with the API address too.
            let api = "https://example.invalid/api/1";
            format!(r#"{{"url":"{api}","name":"a.dmg","browser_download_url":"{url}","size":7}}"#)
        };
        let json = format!(
            r#"[{{"tag_name":"gpui-v1.0.0","html_url":"https://example.invalid/r","assets":[{},{}]}}]"#,
            asset("https://example.invalid/a.dmg"),
            asset("http://example.invalid/a.dmg"),
        );
        let releases = parse_releases(&json, false).unwrap();
        assert_eq!(releases[0].assets.len(), 1);
        let cached: Vec<Release> =
            serde_json::from_str(&serde_json::to_string(&releases).unwrap()).unwrap();
        assert_eq!(cached[0].assets[0].url, "https://example.invalid/a.dmg");
        assert_eq!(cached[0].assets[0].size, 7);
    }
}
