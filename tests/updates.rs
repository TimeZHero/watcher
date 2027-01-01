use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use app::actions::updates::{self, UpdateError, Version};
use app::support::gh::Gh;
use laravel::http::client;
use laravel::testing::prelude::*;
use laravel::{Application, cache};
use serde_json::json;
use sha2::{Digest, Sha256};

const LATEST_RELEASE: &str = "api.github.com/repos/TimeZHero/watcher/releases/latest";
const NEWER: &str = "999.0.0";

fn running() -> String {
    Version::running().to_string()
}

#[laravel::test]
async fn a_newer_release_is_offered(app: Application) -> laravel::Result<()> {
    let _http = client::fake().with(LATEST_RELEASE, json!({ "tag_name": format!("v{NEWER}") }));
    app.get("/feeds")
        .await
        .assert_inertia()
        .equals("version", running())
        .equals("update", json!(null));
    let before = app.get("/pulse").await.json()["stamp"].clone();

    app.post("/update-checks").from("/feeds").await.assert_redirect();

    app.get("/feeds").await.assert_inertia().equals("update", NEWER);
    let pulse = app.get("/pulse").await;
    assert_ne!(pulse.json()["stamp"], before, "open pages must learn about the update");
    assert_eq!(pulse.json()["version"], running());

    Ok(())
}

#[laravel::test]
async fn the_running_or_an_older_release_is_not_offered(app: Application) -> laravel::Result<()> {
    for tag in [format!("v{}", running()), "v0.0.1".to_owned()] {
        let _http = client::fake().with(LATEST_RELEASE, json!({ "tag_name": tag }));

        assert_eq!(updates::check().await?.unwrap(), None);
        app.get("/feeds").await.assert_inertia().equals("update", json!(null));
    }

    Ok(())
}

#[laravel::test]
async fn a_failed_check_keeps_what_was_known(_app: Application) -> laravel::Result<()> {
    let _http = client::fake().with(
        LATEST_RELEASE,
        client::sequence()
            .push(json!({ "tag_name": format!("v{NEWER}") }))
            .push(client::failed_connection())
            .push(403)
            .push(404)
            .push(json!({ "tag_name": "v1.0.0/../../evil" })),
    );
    updates::check().await?.unwrap();

    assert!(matches!(updates::check().await?, Err(UpdateError::Unreachable)));
    assert!(matches!(updates::check().await?, Err(UpdateError::RateLimited)));
    assert!(matches!(updates::check().await?, Err(UpdateError::NoRelease)));
    assert!(matches!(updates::check().await?, Err(UpdateError::NoRelease)));
    assert_eq!(updates::available().await?.unwrap().to_string(), NEWER);

    Ok(())
}

#[laravel::test]
async fn github_is_asked_once_a_day(_app: Application) -> laravel::Result<()> {
    let http = client::fake().with(LATEST_RELEASE, json!({ "tag_name": "v0.0.1" }));

    updates::check_when_due().await?;
    updates::check_when_due().await?;
    http.assert_sent_count(1);

    cache::forget("updates.checked").await?;
    updates::check_when_due().await?;
    http.assert_sent_count(2);

    Ok(())
}

#[laravel::test]
async fn an_app_that_is_not_installed_does_not_update_itself(app: Application) -> laravel::Result<()> {
    let http = client::fake();
    cache::put("updates.latest", NEWER, 1.day()).await?;

    let answer = app.post("/updates").await;

    answer.assert_ok();
    assert_eq!(
        answer.json()["error"],
        "Only the installed macOS app can update itself."
    );
    http.assert_sent_count(0);

    Ok(())
}

/// A folder holding an installed `watcher`, removed when the test ends.
struct Installation(PathBuf);

impl Installation {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("watcher-update-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("watcher"), "old").unwrap();

        Self(folder)
    }

    fn binary(&self) -> PathBuf {
        self.0.join("watcher")
    }

    /// An archive as the release workflow packs it, holding `program` as the binary.
    fn archive(&self, program: &str) -> Vec<u8> {
        let source = self.0.join("source");
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("watcher"), program).unwrap();
        fs::set_permissions(source.join("watcher"), fs::Permissions::from_mode(0o755)).unwrap();
        let packed = Command::new("/usr/bin/tar")
            .arg("-czf")
            .arg(self.0.join("archive"))
            .arg("-C")
            .arg(&source)
            .arg("watcher")
            .status()
            .unwrap();
        assert!(packed.success());

        fs::read(self.0.join("archive")).unwrap()
    }

    /// Stands in for the gh tool: notes what it is asked, then runs `script`.
    fn gh(&self, script: &str) -> Gh {
        let program = self.0.join("gh");
        let asked = self.0.join("asked");
        let text = format!("#!/bin/sh\necho \"$*\" >> '{}'\n{script}\n", asked.display());
        fs::write(&program, text).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();

        Gh::at(program)
    }

    fn asked_gh(&self) -> String {
        fs::read_to_string(self.0.join("asked")).unwrap_or_default()
    }

    fn assert_untouched(&self) {
        assert_eq!(fs::read_to_string(self.binary()).unwrap(), "old");
        self.assert_cleaned_up();
    }

    fn assert_cleaned_up(&self) {
        assert!(!self.0.join("watcher.update").exists());
    }
}

impl Drop for Installation {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn checksum_line(contents: &[u8]) -> String {
    let checksum: String = Sha256::digest(contents)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();

    format!("{checksum}  watcher-macos-arm64.tar.gz\n")
}

async fn replace(
    binary: &Path,
    archive: Vec<u8>,
    checksum: String,
    gh: Option<&Gh>,
) -> (Result<(), UpdateError>, client::HttpFake) {
    let download = format!("github.com/TimeZHero/watcher/releases/download/v{}/", running());
    let http = client::fake()
        .with(&format!("{download}watcher-macos-arm64.tar.gz.sha256"), checksum)
        .with(
            &format!("{download}watcher-macos-arm64.tar.gz"),
            client::response().body(archive),
        );

    (updates::replace(binary, Version::running(), gh).await, http)
}

#[laravel::test]
async fn a_verified_download_replaces_the_binary(_app: Application) {
    let installation = Installation::new("verified");
    let program = "#!/bin/sh\n[ \"$1\" = list ]\n";
    let archive = installation.archive(program);
    let checksum = checksum_line(&archive);

    replace(&installation.binary(), archive, checksum, None)
        .await
        .0
        .unwrap();

    assert_eq!(fs::read_to_string(installation.binary()).unwrap(), program);
    installation.assert_cleaned_up();
}

#[laravel::test]
async fn a_download_with_another_checksum_is_refused(_app: Application) {
    let installation = Installation::new("tampered");
    let archive = installation.archive("#!/bin/sh\n");

    let (outcome, _) = replace(&installation.binary(), archive, checksum_line(b"something else"), None).await;

    assert!(matches!(outcome, Err(UpdateError::WrongChecksum)));
    installation.assert_untouched();
}

#[laravel::test]
async fn a_version_that_does_not_start_is_refused(_app: Application) {
    let installation = Installation::new("broken");
    let archive = installation.archive("#!/bin/sh\nexit 1\n");
    let checksum = checksum_line(&archive);

    let (outcome, _) = replace(&installation.binary(), archive, checksum, None).await;

    assert!(matches!(outcome, Err(UpdateError::DoesNotStart)));
    installation.assert_untouched();
}

#[laravel::test]
async fn something_that_is_not_an_archive_is_refused(_app: Application) {
    let installation = Installation::new("garbage");
    let checksum = checksum_line(b"not an archive");

    let (outcome, _) = replace(&installation.binary(), b"not an archive".to_vec(), checksum, None).await;

    assert!(matches!(outcome, Err(UpdateError::NotReplaced(_))));
    installation.assert_untouched();
}

#[laravel::test]
async fn gh_checks_the_release_before_and_after_the_download(_app: Application) {
    let installation = Installation::new("gh-verified");
    let archive = installation.archive("#!/bin/sh\n");
    let checksum = checksum_line(&archive);
    let gh = installation.gh("exit 0");

    let (outcome, _) = replace(&installation.binary(), archive, checksum.clone(), Some(&gh)).await;

    outcome.unwrap();
    let asked = installation.asked_gh();
    let (before, after) = asked.trim().split_once('\n').unwrap();
    assert!(before.contains(&format!(
        "repos/TimeZHero/watcher/attestations/sha256:{}",
        &checksum[..64]
    )));
    assert!(after.starts_with("attestation verify"));
    assert!(after.contains("--signer-workflow TimeZHero/watcher/.github/workflows/release.yml"));
    assert!(after.ends_with(&format!("--source-ref refs/tags/v{}", running())));
}

#[laravel::test]
async fn a_release_gh_does_not_vouch_for_is_never_downloaded(_app: Application) {
    for (name, script, is_expected) in [
        (
            "gh-unattested",
            "echo 'gh: Not Found (HTTP 404)' >&2; exit 1",
            (|error| matches!(error, UpdateError::NotAttested)) as fn(&UpdateError) -> bool,
        ),
        (
            "gh-failing",
            "echo 'gh: Bad credentials (HTTP 401)' >&2; exit 1",
            |error| matches!(error, UpdateError::GhFailed),
        ),
    ] {
        let installation = Installation::new(name);
        let archive = installation.archive("#!/bin/sh\n");
        let checksum = checksum_line(&archive);
        let gh = installation.gh(script);

        let (outcome, http) = replace(&installation.binary(), archive, checksum, Some(&gh)).await;

        assert!(is_expected(&outcome.unwrap_err()), "{name}");
        http.assert_sent_count(1);
        installation.assert_untouched();
    }
}

#[laravel::test]
async fn a_download_gh_cannot_verify_is_refused(_app: Application) {
    let installation = Installation::new("gh-unverified");
    let archive = installation.archive("#!/bin/sh\n");
    let checksum = checksum_line(&archive);
    let gh = installation.gh("[ \"$1\" = api ]");

    let (outcome, _) = replace(&installation.binary(), archive, checksum, Some(&gh)).await;

    assert!(matches!(outcome, Err(UpdateError::NotVerified)));
    installation.assert_untouched();
}

#[laravel::test]
async fn a_release_without_a_checksum_is_never_downloaded(_app: Application) {
    let installation = Installation::new("no-checksum");

    let (outcome, http) = replace(&installation.binary(), vec![], "<html>".to_owned(), None).await;

    assert!(matches!(outcome, Err(UpdateError::NoChecksum)));
    http.assert_sent_count(1);
    installation.assert_untouched();
}
