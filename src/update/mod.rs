//! Only the settings executable contacts GitHub. No resident service or Explorer worker.
mod http;
mod install;
pub use install::cleanup;

use semver::Version;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    env, io,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};
use tempfile::TempDir;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const LATEST: &str = "/repos/ChatTMD/Barrox/releases/latest";
const MAX_DOWNLOAD: u64 = 128 << 20;

// Compare full versions, but omit a zero patch in the UI.
fn display_version(version: &str) -> &str {
    version.strip_suffix(".0").unwrap_or(version)
}

pub fn current_version() -> &'static str {
    display_version(VERSION)
}

struct Release {
    version: Version,
    path: String,
    size: usize,
    digest: String,
}

fn parse(json: &[u8], current: &Version) -> io::Result<Option<Release>> {
    let invalid = || io::Error::other("GitHub 返回的版本信息不完整");
    let info: Value = serde_json::from_slice(json)?;
    let tag = info["tag_name"].as_str().ok_or_else(invalid)?;
    let number = tag.strip_prefix('v').unwrap_or(tag);
    let version = Version::parse(number)
        .or_else(|_| Version::parse(&format!("{number}.0")))
        .map_err(|_| invalid())?;
    let draft = info["draft"].as_bool().ok_or_else(invalid)?;
    let prerelease = info["prerelease"].as_bool().ok_or_else(invalid)?;
    if draft
        || prerelease
        || !version.pre.is_empty()
        || !version.build.is_empty()
        || !version.cmp_precedence(current).is_gt()
    {
        return Ok(None);
    }
    let name = format!("Barrox-v{number}-win-x64.zip");
    let path = format!("/ChatTMD/Barrox/releases/download/{tag}/{name}");
    let asset = info["assets"]
        .as_array()
        .ok_or_else(invalid)?
        .iter()
        .find(|a| {
            a["name"] == name && a["browser_download_url"] == format!("https://github.com{path}")
        })
        .ok_or_else(|| io::Error::other("新版尚未提供 Windows x64 运行包"))?;
    let digest = asset["digest"]
        .as_str()
        .and_then(|s| s.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| io::Error::other("缺少有效的 SHA-256 校验值，已停止更新"))?;
    let size = asset["size"]
        .as_u64()
        .filter(|n| (1..=MAX_DOWNLOAD).contains(n))
        .ok_or_else(invalid)?;
    Ok(Some(Release {
        version,
        path,
        size: size as usize,
        digest: digest.to_owned(),
    }))
}

impl Release {
    fn verify(&self, bytes: &[u8]) -> io::Result<()> {
        if bytes.len() != self.size
            || !self
                .digest
                .eq_ignore_ascii_case(&format!("{:x}", Sha256::digest(bytes)))
        {
            return Err(io::Error::other(
                "运行包大小或 SHA-256 校验不一致，已停止更新",
            ));
        }
        Ok(())
    }
}

enum Event {
    Checked(Option<Release>),
    Progress(u8),
    Ready(TempDir),
}

#[derive(Default)]
pub struct Updater {
    release: Option<Release>,
    events: Option<Receiver<io::Result<Event>>>,
    manual: bool,
    pub downloading: bool,
    status: Option<String>,
}

impl Updater {
    pub fn label(&self) -> &str {
        self.status.as_deref().unwrap_or("检查更新")
    }
    pub fn available(&self) -> bool {
        self.release.is_some() && !self.downloading
    }
    pub fn busy(&self) -> bool {
        self.events.is_some()
    }
    pub fn confirmation(&self) -> Option<String> {
        self.release.as_ref().map(|r| {
            format!(
                "当前版本 v{}，最新版本 v{}（{:.1} MB）。\n更新后将自动重启，未应用的勾选会丢失。",
                current_version(),
                display_version(&r.version.to_string()),
                r.size as f64 / 1048576.
            )
        })
    }
    pub fn start(&mut self, manual: bool) {
        if self.busy() {
            return;
        }
        self.manual = manual;
        self.downloading = self.release.is_some();
        self.status = Some(
            if self.downloading {
                "正在下载 0%"
            } else {
                "正在检查…"
            }
            .into(),
        );
        let (send, rx) = mpsc::channel();
        self.events = Some(rx);
        let release = self.release.take();
        let _ = thread::Builder::new()
            .name("barrox-update".into())
            .spawn(move || {
                let result = (|| {
                    let Some(release) = release else {
                        let json = http::get("api.github.com", LATEST, 2 << 20, |_| {})?;
                        return parse(&json, &Version::parse(VERSION).unwrap()).map(Event::Checked);
                    };
                    let mut last = 0;
                    let bytes = http::get("github.com", &release.path, release.size, |n| {
                        let percent = (100 * n / release.size) as u8;
                        if percent != last {
                            last = percent;
                            let _ = send.send(Ok(Event::Progress(percent)));
                        }
                    })?;
                    release.verify(&bytes)?;
                    let exe = env::current_exe()?;
                    install::stage(exe.parent().unwrap(), &bytes).map(Event::Ready)
                })();
                let _ = send.send(result);
            });
    }

    // Only the UI thread commits the staged files. Closing during a download
    // cannot start installation after the window has gone away.
    pub fn poll(&mut self) -> io::Result<bool> {
        while let Some(rx) = &self.events {
            let result = match rx.try_recv() {
                Ok(event) => event,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => Err(io::Error::other("更新线程已停止，请重试")),
            };
            if let Ok(Event::Progress(percent)) = result {
                self.status = Some(if percent == 100 {
                    "正在校验…".into()
                } else {
                    format!("正在下载 {percent}%")
                });
                continue;
            }
            self.events = None;
            self.downloading = false;
            let error = match result {
                Ok(Event::Checked(release)) => {
                    self.status = match &release {
                        Some(r) => Some(format!(
                            "更新至 v{}",
                            display_version(&r.version.to_string())
                        )),
                        None if self.manual => Some("已是最新版".into()),
                        None => None,
                    };
                    self.release = release;
                    break;
                }
                Ok(Event::Ready(stage)) => match install::restart(stage) {
                    Ok(()) => return Ok(true),
                    Err(e) => e,
                },
                Err(e) => e,
                Ok(Event::Progress(_)) => unreachable!(),
            };
            self.status = self.manual.then(|| "重新检查".into());
            if self.manual {
                return Err(error);
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release() -> Value {
        json!({
            "tag_name":"v0.10.0", "draft":false, "prerelease":false,
            "assets":[{"name":"source.zip"}, {
                "name":"Barrox-v0.10.0-win-x64.zip",
                "size":3, "digest": format!("sha256:{:x}", Sha256::digest(b"zip")),
                "browser_download_url":"https://github.com/ChatTMD/Barrox/releases/download/v0.10.0/Barrox-v0.10.0-win-x64.zip"
            }]
        })
    }
    #[test]
    fn short_tag_uses_matching_asset_and_compares_as_zero_patch() {
        let json = release().to_string().replace("0.10.0", "0.11");
        let r = parse(json.as_bytes(), &Version::new(0, 10, 9))
            .unwrap()
            .unwrap();
        assert_eq!(r.version, Version::new(0, 11, 0));
        assert_eq!(
            r.path,
            "/ChatTMD/Barrox/releases/download/v0.11/Barrox-v0.11-win-x64.zip"
        );
        assert!(parse(json.as_bytes(), &r.version).unwrap().is_none());
        let wrong = json.replace("v0.11-win", "v0.11.0-win");
        assert!(parse(wrong.as_bytes(), &Version::new(0, 1, 0)).is_err());
    }
    #[test]
    fn stable_only_and_numeric_order() {
        let mut json = release();
        let older = Version::new(0, 9, 9);
        let r = parse(json.to_string().as_bytes(), &older).unwrap().unwrap();
        assert!(r.verify(b"zip").is_ok());
        assert!(r.verify(b"bad").is_err());
        assert!(r.verify(b"zi").is_err());
        for v in [Version::new(0, 10, 0), Version::new(1, 0, 0)] {
            assert!(parse(json.to_string().as_bytes(), &v).unwrap().is_none());
        }
        for key in ["draft", "prerelease"] {
            json[key] = json!(true);
            assert!(parse(json.to_string().as_bytes(), &older)
                .unwrap()
                .is_none());
            json[key] = json!(false);
        }
    }
    #[test]
    fn check_results_wait_for_confirmation_and_report_manual_errors() {
        let (tx, rx) = mpsc::channel();
        let mut updater = Updater {
            events: Some(rx),
            ..Default::default()
        };
        let newer = parse(release().to_string().as_bytes(), &Version::new(0, 1, 0)).unwrap();
        tx.send(Ok(Event::Checked(newer))).unwrap();
        assert!(!updater.poll().unwrap());
        assert!(!updater.busy() && updater.available());
        assert_eq!(updater.label(), "更新至 v0.10");
        assert!(updater.confirmation().unwrap().contains("最新版本 v0.10（"));
        assert_eq!(display_version("0.11.1"), "0.11.1");

        for manual in [false, true] {
            let (tx, rx) = mpsc::channel();
            let mut updater = Updater {
                manual,
                events: Some(rx),
                ..Default::default()
            };
            tx.send(Err(io::Error::other("offline"))).unwrap();
            assert_eq!(updater.poll().is_err(), manual);
            assert!(!updater.busy() && !updater.available());
            assert_eq!(
                updater.label(),
                if manual {
                    "重新检查"
                } else {
                    "检查更新"
                }
            );
        }
    }
    #[test]
    fn invalid_asset_is_not_an_update() {
        for key in ["name", "size", "digest", "browser_download_url"] {
            let mut json = release();
            json["assets"][1][key] = Value::Null;
            assert!(parse(json.to_string().as_bytes(), &Version::new(0, 1, 0)).is_err());
        }
    }
    #[test]
    #[ignore = "downloads the public release to a temporary directory without executing it"]
    fn github_runtime() {
        let json = http::get("api.github.com", LATEST, 2 << 20, |_| {}).unwrap();
        let r = parse(&json, &Version::new(0, 0, 0)).unwrap().unwrap();
        println!("Latest version {} ({} bytes)", r.version, r.size);
        let bytes = http::get("github.com", &r.path, r.size, |_| {}).unwrap();
        r.verify(&bytes).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let staged = install::stage(dir.path(), &bytes).unwrap();
        assert!(staged.path().join("barrox.exe").is_file());
    }
}
