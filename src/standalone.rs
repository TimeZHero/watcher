//! A release binary is self-contained: it carries the built pages, keeps its data in one
//! folder of the user's account and listens on a fixed loopback port. Debug builds run from
//! the project folder and skip all of this.

use std::fs::{self, Permissions};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

include!(concat!(env!("OUT_DIR"), "/bundled_files.rs"));

pub const PORT: u16 = 4747;
/// The name launchd knows the installed app by.
pub const AGENT_LABEL: &str = "localhost.watcher";
const PREPARED: &str = "WATCHER_PREPARED";
/// What the lack of a sign-in rests on, so the environment a release is started from cannot change it:
/// production checks the request's host, and loopback keeps other machines out.
const FORCED: [(&str, &str); 3] = [
    ("APP_ENV", "production"),
    ("APP_DEBUG", "false"),
    ("SERVER_HOST", "127.0.0.1"),
];
const DEFAULTS: [(&str, &str); 9] = [
    ("APP_NAME", "Watcher"),
    ("APP_URL", "http://localhost:4747"),
    ("SERVER_PORT", "4747"),
    (
        "DATABASE_URL",
        "sqlite://storage/app/database.sqlite?mode=rwc&journal_mode=wal&busy_timeout=5000",
    ),
    ("SESSION_DRIVER", "database"),
    ("CACHE_STORE", "database"),
    ("QUEUE_CONNECTION", "sync"),
    // A file, never stdout: `mcp:serve` owns stdout
    ("LOG_CHANNEL", "daily"),
    ("LOG_DAILY_DAYS", "7"),
];

pub fn is_standalone() -> bool {
    !cfg!(debug_assertions)
}

/// Where a release binary keeps its database, key, logs and unpacked pages.
pub fn home() -> Option<PathBuf> {
    data_folder(
        std::env::var_os("WATCHER_HOME").map(PathBuf::from),
        std::env::var_os("HOME").map(PathBuf::from),
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from),
        cfg!(target_os = "macos"),
    )
}

fn data_folder(
    chosen: Option<PathBuf>,
    account: Option<PathBuf>,
    data_home: Option<PathBuf>,
    is_macos: bool,
) -> Option<PathBuf> {
    if chosen.is_some() {
        return chosen;
    }

    let account = account?;

    Some(if is_macos {
        account.join("Library/Application Support/watcher")
    } else {
        data_home
            .unwrap_or_else(|| account.join(".local/share"))
            .join("watcher")
    })
}

/// Makes the data folder ready and moves the process into it, before the application boots.
/// Must run first thing in `main`, while the process still has a single thread.
pub fn prepare() -> io::Result<()> {
    if !is_standalone() || std::env::var_os(PREPARED).is_some() {
        return Ok(());
    }

    let home = home().ok_or_else(|| io::Error::other("neither WATCHER_HOME nor HOME is set"))?;
    fs::create_dir_all(home.join("storage/app"))?;
    fs::create_dir_all(home.join("storage/logs"))?;
    fs::set_permissions(&home, Permissions::from_mode(0o700))?;
    unpack(&home, BUNDLED_FILES)?;

    std::env::set_current_dir(&home)?;
    // SAFETY: no other thread exists yet; the runtime starts after `prepare` returns.
    unsafe {
        for (name, value) in FORCED {
            std::env::set_var(name, value);
        }
        for (name, value) in DEFAULTS {
            if std::env::var_os(name).is_none() {
                std::env::set_var(name, value);
            }
        }
        std::env::set_var("APP_BASE_PATH", &home);
        std::env::set_var(PREPARED, "1");
    }

    let command = std::env::args().nth(1).unwrap_or_default();
    if !has_key(&home) {
        fs::write(home.join(".env"), "APP_KEY=\n")?;
        fs::set_permissions(home.join(".env"), Permissions::from_mode(0o600))?;
        run_own(&["key:generate", "--force"])?;
    }
    if !command.starts_with("migrate") && !command.starts_with("key:") {
        run_own(&["migrate", "--force"])?;
    }

    Ok(())
}

/// Replaces the pages of an older release: built files carry a hash in their name, so they pile up otherwise.
fn unpack(home: &Path, files: &[(&str, &[u8])]) -> io::Result<()> {
    match fs::remove_dir_all(home.join("public/build")) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }

    for (path, contents) in files {
        let target = home.join(path);
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(target, contents)?;
    }

    Ok(())
}

fn has_key(home: &Path) -> bool {
    fs::read_to_string(home.join(".env")).is_ok_and(|environment| {
        environment
            .lines()
            .any(|line| line.strip_prefix("APP_KEY=").is_some_and(|key| !key.trim().is_empty()))
    })
}

/// Runs one of this binary's own commands to completion. Its output never reaches stdout,
/// which belongs to the MCP protocol when the parent is `mcp:serve`.
fn run_own(arguments: &[&str]) -> io::Result<()> {
    let status = Command::new(std::env::current_exe()?)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()?;

    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("`watcher {}` failed", arguments.join(" "))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own per test, removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("watcher-test-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();

            Self(folder)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_chosen_data_folder_wins() {
        let folder = data_folder(Some("/data".into()), Some("/Users/me".into()), None, true);

        assert_eq!(folder, Some(PathBuf::from("/data")));
    }

    #[test]
    fn the_data_folder_follows_the_platform() {
        let account = Some(PathBuf::from("/home/me"));

        assert_eq!(
            data_folder(None, account.clone(), None, true),
            Some(PathBuf::from("/home/me/Library/Application Support/watcher"))
        );
        assert_eq!(
            data_folder(None, account.clone(), None, false),
            Some(PathBuf::from("/home/me/.local/share/watcher"))
        );
        assert_eq!(
            data_folder(None, account, Some("/xdg".into()), false),
            Some(PathBuf::from("/xdg/watcher"))
        );
    }

    #[test]
    fn without_an_account_there_is_no_data_folder() {
        assert_eq!(data_folder(None, None, Some("/xdg".into()), false), None);
    }

    #[test]
    fn a_debug_build_is_not_standalone_and_prepares_nothing() {
        assert!(!is_standalone());
        assert!(prepare().is_ok());
    }

    #[test]
    fn unpacking_replaces_the_pages_of_an_older_release() {
        let scratch = Scratch::new("unpack");
        let stale = scratch.0.join("public/build/assets/app-old.js");
        fs::create_dir_all(stale.parent().unwrap()).unwrap();
        fs::write(&stale, "old").unwrap();

        unpack(
            &scratch.0,
            &[
                ("public/build/assets/app-new.js", b"new"),
                ("resources/views/app.html", b"<html>"),
            ],
        )
        .unwrap();

        assert!(!stale.exists());
        assert_eq!(
            fs::read(scratch.0.join("public/build/assets/app-new.js")).unwrap(),
            b"new"
        );
        assert_eq!(fs::read(scratch.0.join("resources/views/app.html")).unwrap(), b"<html>");
    }

    #[test]
    fn unpacking_into_an_empty_folder_works() {
        let scratch = Scratch::new("unpack-empty");

        unpack(&scratch.0, &[("public/favicon.svg", b"<svg/>")]).unwrap();

        assert!(scratch.0.join("public/favicon.svg").exists());
    }

    #[test]
    fn only_a_filled_in_key_counts() {
        let scratch = Scratch::new("key");
        assert!(!has_key(&scratch.0));

        fs::write(scratch.0.join(".env"), "APP_NAME=Watcher\nAPP_KEY=\n").unwrap();
        assert!(!has_key(&scratch.0));

        fs::write(scratch.0.join(".env"), "APP_NAME=Watcher\nAPP_KEY=base64:abc\n").unwrap();
        assert!(has_key(&scratch.0));
    }

    #[test]
    fn a_release_is_always_production_on_loopback() {
        assert!(FORCED.contains(&("SERVER_HOST", "127.0.0.1")));
        assert!(FORCED.contains(&("APP_ENV", "production")));
        assert!(FORCED.contains(&("APP_DEBUG", "false")));
        assert!(
            DEFAULTS
                .iter()
                .all(|(name, _)| FORCED.iter().all(|(forced, _)| forced != name))
        );
    }
}
