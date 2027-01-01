use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use laravel::cache;
use laravel::http::client::{self, StreamedResponse};
use laravel::prelude::*;
use laravel::process::Process;
use laravel::task;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::standalone::{self, AGENT_LABEL};
use crate::support::gh::{Attested, Gh, Origin};
use crate::support::{feed_document, github_releases, public_address};

const REPOSITORY: &str = "TimeZHero/watcher";
const RELEASE_WORKFLOW: &str = ".github/workflows/release.yml";
const LATEST_RELEASE: &str = "https://api.github.com/repos/TimeZHero/watcher/releases/latest";
const DOWNLOADS: &str = "https://github.com/TimeZHero/watcher/releases/download";
/// What the release workflow names the archive; its checksum has the same name plus `.sha256`.
const ARCHIVE: &str = "watcher-macos-arm64.tar.gz";

const MAX_ANSWER_BYTES: usize = 1024 * 1024;
const MAX_ARCHIVE_BYTES: usize = 100 * 1024 * 1024;
const MAX_DOWNLOAD_TIME: Duration = Duration::from_secs(300);
/// Longer than an install can take, so the lock of one that is still running never expires.
const MAX_INSTALL_TIME: Duration = Duration::from_secs(600);
/// Lets the answer reach the page before the process stops.
const RESTART_DELAY: Duration = Duration::from_millis(500);

const LATEST_KEY: &str = "updates.latest";
const CHECKED_KEY: &str = "updates.checked";
const INSTALL_LOCK: &str = "updates.install";

/// Three numbers and nothing else, so a version is safe to put in an address.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Version([u32; 3]);

impl Version {
    pub fn running() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).expect("the package version is three numbers")
    }

    fn parse(text: &str) -> Option<Self> {
        let numbers: Vec<u32> = text
            .split('.')
            .map(|number| number.parse().ok().filter(|_| !number.starts_with('+')))
            .collect::<Option<_>>()?;

        numbers.try_into().ok().map(Self)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [major, minor, patch] = self.0;

        write!(formatter, "{major}.{minor}.{patch}")
    }
}

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("GitHub could not be reached. Try again later.")]
    Unreachable,
    #[error("GitHub's hourly request limit is used up. It works again within the hour.")]
    RateLimited,
    #[error("GitHub's answer does not name a release.")]
    NoRelease,
    #[error("There is no newer version to install.")]
    NothingNewer,
    #[error("Only the installed macOS app can update itself.")]
    NotInstalled,
    #[error("An update is already being installed.")]
    AlreadyInstalling,
    #[error("The release has no valid checksum, so nothing was downloaded.")]
    NoChecksum,
    #[error("GitHub has no proof that this release was built by its workflow, so nothing was downloaded.")]
    NotAttested,
    #[error("The gh tool could not check the release, so nothing was downloaded. `gh auth status` may say why.")]
    GhFailed,
    #[error("The gh tool could not verify the download, so it was not installed.")]
    NotVerified,
    #[error("The download does not match its published checksum, so it was not installed.")]
    WrongChecksum,
    #[error("The downloaded version does not start on this Mac, so it was not installed.")]
    DoesNotStart,
    #[error("The new version could not be put in place.")]
    NotReplaced(#[from] io::Error),
}

/// The newest release found by the last check, when it is newer than the running version.
pub async fn available() -> laravel::Result<Option<Version>> {
    let latest: Option<String> = cache::get(LATEST_KEY).await?;

    Ok(latest
        .and_then(|latest| Version::parse(&latest))
        .filter(|latest| *latest > Version::running()))
}

/// Called every minute: a day is counted on the clock, so a laptop that slept catches up.
pub async fn check_when_due() -> laravel::Result<()> {
    if !cache::add(CHECKED_KEY, true, 1.day()).await? {
        return Ok(());
    }

    if check().await?.is_err() {
        cache::put(CHECKED_KEY, true, 1.hour()).await?;
    }

    Ok(())
}

/// Asks GitHub for the newest release and remembers it. Answers with it when it is newer than the running version.
pub async fn check() -> laravel::Result<Result<Option<Version>, UpdateError>> {
    let latest = match latest_release().await {
        Ok(latest) => latest,
        Err(error) => {
            tracing::warn!(%error, "update check failed");
            return Ok(Err(error));
        }
    };

    cache::put(LATEST_KEY, latest.to_string(), 7.days()).await?;
    cache::put(CHECKED_KEY, true, 1.day()).await?;
    tracing::info!(running = %Version::running(), %latest, "checked for an update");

    Ok(Ok(available().await?))
}

/// Replaces the installed binary with the newest release, then stops the server:
/// launchd starts it again at once, as the new version.
pub async fn install() -> laravel::Result<Result<Version, UpdateError>> {
    let Some(installed) = installed_binary()? else {
        return Ok(Err(UpdateError::NotInstalled));
    };
    let Some(version) = available().await? else {
        return Ok(Err(UpdateError::NothingNewer));
    };

    tracing::info!(%version, "installing an update");
    let replaced = cache::lock(INSTALL_LOCK, MAX_INSTALL_TIME)?
        .get(async || Ok(replace(&installed, version, Gh::find().await.as_ref()).await))
        .await?
        .unwrap_or(Err(UpdateError::AlreadyInstalling));

    Ok(match replaced {
        Ok(()) => {
            tracing::info!(%version, "update installed, restarting");
            restart_soon();
            Ok(version)
        }
        Err(error) => {
            tracing::error!(%version, ?error, "update not installed");
            Err(error)
        }
    })
}

/// The binary launchd keeps running. Any other way of running the app has nothing to start it again.
fn installed_binary() -> io::Result<Option<PathBuf>> {
    let is_released_build = standalone::is_standalone() && cfg!(all(target_os = "macos", target_arch = "aarch64"));
    let is_agent = std::env::var("XPC_SERVICE_NAME").is_ok_and(|service| service == AGENT_LABEL);

    if is_released_build && is_agent {
        std::env::current_exe().map(Some)
    } else {
        Ok(None)
    }
}

/// Downloads the version next to `installed` and moves it over only once it is verified and known to start.
/// With `gh`, a release that its workflow did not build is refused before the download starts.
pub async fn replace(installed: &Path, version: Version, gh: Option<&Gh>) -> Result<(), UpdateError> {
    let tag = format!("v{version}");
    let address = format!("{DOWNLOADS}/{tag}/{ARCHIVE}");
    let published = download(&format!("{address}.sha256"), MAX_ANSWER_BYTES).await?;
    let checksum = published_checksum(&published).ok_or(UpdateError::NoChecksum)?;
    tracing::info!(%version, with_gh = gh.is_some(), "verifying the release");
    if let Some(gh) = gh {
        match gh.is_attested(REPOSITORY, &checksum).await {
            Attested::Yes => {}
            Attested::No => return Err(UpdateError::NotAttested),
            Attested::Unknown => return Err(UpdateError::GhFailed),
        }
    }

    let archive = download(&address, MAX_ARCHIVE_BYTES).await?;
    if sha256(&archive) != checksum {
        return Err(UpdateError::WrongChecksum);
    }

    let staging = Staging::create(installed.with_extension("update"))?;
    let archive_path = staging.0.join(ARCHIVE);
    fs::write(&archive_path, archive)?;
    if let Some(gh) = gh {
        let origin = Origin {
            repository: REPOSITORY,
            workflow: RELEASE_WORKFLOW,
            tag: &tag,
        };
        if !gh.verify(&archive_path, &origin).await {
            return Err(UpdateError::NotVerified);
        }
    }
    unpack(&archive_path, &staging.0).await?;

    let unpacked = staging.0.join("watcher");
    if !fs::symlink_metadata(&unpacked)?.is_file() || !starts(&unpacked).await {
        return Err(UpdateError::DoesNotStart);
    }

    // A rename swaps the file in one step: processes still running the old one keep it until they end
    fs::rename(&unpacked, installed)?;

    Ok(())
}

/// A folder beside the installed binary, hence on the same disk, removed whatever the outcome.
struct Staging(PathBuf);

impl Staging {
    fn create(folder: PathBuf) -> io::Result<Self> {
        if folder.exists() {
            fs::remove_dir_all(&folder)?;
        }
        fs::create_dir(&folder)?;

        Ok(Self(folder))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

async fn unpack(archive: &Path, folder: &Path) -> Result<(), UpdateError> {
    let arguments = [
        "/usr/bin/tar".as_ref(),
        "-xzf".as_ref(),
        archive.as_os_str(),
        "-C".as_ref(),
        folder.as_os_str(),
        "watcher".as_ref(),
    ];

    Process::new(arguments)
        .run()
        .await
        .and_then(|result| Ok(result.ensure_successful()?))
        .map(drop)
        .map_err(|error| UpdateError::NotReplaced(io::Error::other(error.to_string())))
}

/// Runs a command that only prints. The child inherits `standalone::PREPARED`, so it leaves the data folder alone.
async fn starts(binary: &Path) -> bool {
    match Process::new([binary.as_os_str(), "list".as_ref()]).run().await {
        Ok(result) => result.successful(),
        Err(error) => {
            tracing::warn!(%error, "the downloaded version could not be run");
            false
        }
    }
}

/// Not `watcher install`: its `launchctl bootout` stops this process and its children, leaving nothing to load the agent.
fn restart_soon() {
    drop(task::spawn(async {
        task::sleep(RESTART_DELAY).await;

        let own_id = std::process::id().to_string();
        if let Err(error) = Process::new(["/bin/kill", "-TERM", &own_id]).run().await {
            tracing::error!(%error, "could not restart after the update");
        }
    }));
}

async fn latest_release() -> Result<Version, UpdateError> {
    #[derive(Deserialize)]
    struct Release {
        tag_name: String,
    }

    let body = download(LATEST_RELEASE, MAX_ANSWER_BYTES).await?;
    let release: Release = serde_json::from_slice(&body).map_err(|_| UpdateError::NoRelease)?;

    release
        .tag_name
        .strip_prefix('v')
        .and_then(Version::parse)
        .ok_or(UpdateError::NoRelease)
}

async fn download(address: &str, max_bytes: usize) -> Result<Vec<u8>, UpdateError> {
    let whole = async {
        let response = request(address).await?;

        feed_document::read_body(response, max_bytes).await.map_err(|error| {
            tracing::warn!(address, %error, "update download stopped");
            UpdateError::Unreachable
        })
    };

    tokio::time::timeout(MAX_DOWNLOAD_TIME, whole)
        .await
        .unwrap_or(Err(UpdateError::Unreachable))
}

async fn request(address: &str) -> Result<StreamedResponse, UpdateError> {
    let response = client::get(address)
        .configure_transport(|transport| public_address::guard(transport).https_only(true))
        .accept(if address == LATEST_RELEASE {
            github_releases::ACCEPTED_TYPE
        } else {
            "*/*"
        })
        .timeout(15.seconds())
        .stream()
        .await
        .map_err(|error| {
            tracing::warn!(address, %error, "update request failed");
            UpdateError::Unreachable
        })?;

    match response.status().as_u16() {
        200 => Ok(response),
        status => {
            tracing::warn!(address, status, "update request answered with an error");
            Err(match status {
                403 | 429 => UpdateError::RateLimited,
                404 => UpdateError::NoRelease,
                _ => UpdateError::Unreachable,
            })
        }
    }
}

/// Reads a line as `shasum` writes it: the checksum in hexadecimal, then the file name.
fn published_checksum(line: &[u8]) -> Option<String> {
    String::from_utf8_lossy(line)
        .split_whitespace()
        .next()
        .filter(|checksum| checksum.len() == 64 && checksum.chars().all(|character| character.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase)
}

fn sha256(contents: &[u8]) -> String {
    Sha256::digest(contents)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_by_number() {
        let version = |text: &str| Version::parse(text).unwrap();

        assert!(version("1.10.0") > version("1.9.9"));
        assert!(version("2.0.0") > version("1.99.99"));
        assert_eq!(version("1.2.3").to_string(), "1.2.3");
    }

    #[test]
    fn only_three_plain_numbers_are_a_version() {
        for text in [
            "",
            "1.2",
            "1.2.3.4",
            "1.2.3-rc.1",
            "1.2.+3",
            "1.2.x",
            "../1.2.3",
            "1.2.3/..",
        ] {
            assert_eq!(Version::parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_checksum_is_read_from_the_published_line() {
        let published =
            b"2CF24DBA5FB0A30E26E83B2AC5B9E29E1B161E5C1FA7425E73043362938B9824  watcher-macos-arm64.tar.gz\n";

        assert_eq!(published_checksum(published), Some(sha256(b"hello")));
    }

    #[test]
    fn only_a_whole_checksum_counts() {
        let not_hexadecimal = "../".repeat(22);

        for published in [
            "",
            "2cf24dba  watcher-macos-arm64.tar.gz",
            "<html>",
            &not_hexadecimal[..64],
        ] {
            assert_eq!(published_checksum(published.as_bytes()), None, "{published}");
        }
    }

    #[test]
    fn a_debug_build_is_not_an_installed_app() {
        assert_eq!(installed_binary().unwrap(), None);
    }
}
