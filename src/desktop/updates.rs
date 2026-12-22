use anyhow::{Context, Result, ensure};
use semver::Version;
use serde::Deserialize;
use std::{sync::mpsc, thread, time::Duration};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

pub(super) const RELEASES_PAGE: &str = "https://github.com/younglily45o/Sportcam_Builder/releases";
const LATEST_API: &str =
    "https://api.github.com/repos/younglily45o/Sportcam_Builder/releases/latest";

#[derive(Default)]
pub(super) enum UpdateStatus {
    #[default]
    Idle,
    Checking(mpsc::Receiver<Result<Option<Version>>>),
    Current,
    Available(Version),
    Failed(anyhow::Error),
}

impl UpdateStatus {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        match thread::Builder::new()
            .name("release-check".into())
            .spawn(move || {
                let _ = tx.send(check_latest());
            }) {
            Ok(_) => Self::Checking(rx),
            Err(e) => Self::Failed(e.into()),
        }
    }

    pub fn poll(&mut self) {
        let Self::Checking(rx) = self else { return };
        *self = match rx.try_recv() {
            Ok(Ok(Some(version))) => Self::Available(version),
            Ok(Ok(None)) => Self::Current,
            Ok(Err(error)) => Self::Failed(error),
            Err(mpsc::TryRecvError::Disconnected) => {
                Self::Failed(anyhow::anyhow!("Update check interrupted"))
            }
            Err(mpsc::TryRecvError::Empty) => return,
        };
    }
}

fn check_latest() -> Result<Option<Version>> {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .https_only(true)
        .user_agent(concat!("sportcam-builder/", env!("CARGO_PKG_VERSION")))
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .new_agent();
    let body = agent
        .get(LATEST_API)
        .header("Accept", "application/vnd.github+json")
        .call()?
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_to_string()?;
    newer_release(&body, env!("CARGO_PKG_VERSION"))
}

fn newer_release(body: &str, installed: &str) -> Result<Option<Version>> {
    #[derive(Deserialize)]
    struct Release {
        tag_name: String,
        draft: bool,
        prerelease: bool,
    }
    let release: Release = serde_json::from_str(body)?;
    ensure!(
        !release.draft && !release.prerelease,
        "Expected a published stable release"
    );
    let tag = release
        .tag_name
        .strip_prefix('v')
        .unwrap_or(&release.tag_name);
    let latest = Version::parse(tag).context("Invalid release version")?;
    let current = Version::parse(installed)?;
    Ok(latest.cmp_precedence(&current).is_gt().then_some(latest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_release_tags_by_semantic_version_and_rejects_invalid_responses() -> Result<()> {
        let check = |tag: &str| {
            newer_release(
                &serde_json::json!({"tag_name": tag, "draft": false, "prerelease": false})
                    .to_string(),
                "0.9.9",
            )
        };
        assert_eq!(check("v0.10.0")?, Some(Version::new(0, 10, 0)));
        assert_eq!(check("0.9.9+build.2")?, None);
        assert_eq!(check("v0.9.8")?, None);
        assert!(check("latest").is_err());
        assert!(newer_release("{}", "0.9.9").is_err());
        assert!(
            newer_release(
                r#"{"tag_name":"v1.0.0","draft":false,"prerelease":true}"#,
                "0.9.9"
            )
            .is_err()
        );
        Ok(())
    }
}
