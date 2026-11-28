//! Comprueba en segundo plano si hay una versión nueva en GitHub Releases.

use eframe::egui;
use serde::Deserialize;
use std::{
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};

const API: &str = "https://api.github.com/repos/metalhead-code/novel-editor/releases/latest";
const USER_AGENT: &str = "Babylon-Editor (https://github.com/metalhead-code/novel-editor)";

#[derive(Clone)]
pub struct ReleaseNotice {
    pub version: String,
    pub html_url: String,
}

#[derive(Deserialize)]
struct LatestRelease {
    tag_name: String,
    html_url: String,
}

/// Lanza la consulta en un hilo. Si está desactivada o falla, no envía nada.
pub fn spawn_check(enabled: bool, ctx: egui::Context) -> Receiver<ReleaseNotice> {
    let (tx, rx) = mpsc::channel();
    if !enabled {
        return rx;
    }
    let _ = thread::Builder::new()
        .name("babylon-update-check".into())
        .spawn(move || {
            if let Some(notice) = check_latest() {
                let _ = tx.send(notice);
                ctx.request_repaint();
            }
        });
    rx
}

fn check_latest() -> Option<ReleaseNotice> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(5))
        .user_agent(USER_AGENT)
        .build();
    let response = agent.get(API).call().ok()?;
    if !(200..300).contains(&response.status()) {
        return None;
    }
    let release: LatestRelease = serde_json::from_str(&response.into_string().ok()?).ok()?;
    let current = env!("CARGO_PKG_VERSION");
    if !is_newer(&release.tag_name, current) {
        return None;
    }
    Some(ReleaseNotice {
        version: normalize_version(&release.tag_name),
        html_url: release.html_url,
    })
}

pub fn is_newer(remote_tag: &str, current: &str) -> bool {
    parse_semver(remote_tag) > parse_semver(current)
}

pub fn is_ignored(version: &str, ignored: Option<&str>) -> bool {
    ignored.is_some_and(|ignored| normalize_version(version) == normalize_version(ignored))
}

pub fn normalize_version(s: &str) -> String {
    s.trim()
        .trim_start_matches(['v', 'V'])
        .to_string()
}

fn parse_semver(s: &str) -> (u64, u64, u64) {
    let normalized = normalize_version(s);
    let core = normalized.split(['-', '+']).next().unwrap_or("");
    let mut parts = core.split('.');
    let major = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    (major, minor, patch)
}

pub fn open_url(url: &str) {
    let _ = std::process::Command::new("explorer").arg(url).spawn();
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn compares_simple_semver() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("1.0.0", "v0.9.9"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.1.1"));
        assert!(is_newer("0.1.1-beta", "0.1.0"));
    }
}
