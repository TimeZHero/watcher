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
const PREPARED: &str = "WATCHER_PREPARED";
const DEFAULTS: [(&str, &str); 12] = [
    ("APP_NAME", "Watcher"),
    ("APP_ENV", "production"),
    ("APP_DEBUG", "false"),
    ("APP_URL", "http://localhost:4747"),
    // Loopback only: nothing signs the user in, so the app must not be reachable from the network
    ("SERVER_HOST", "127.0.0.1"),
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
    if let Some(home) = std::env::var_os("WATCHER_HOME") {
        return Some(PathBuf::from(home));
    }

    let account = PathBuf::from(std::env::var_os("HOME")?);

    Some(if cfg!(target_os = "macos") {
        account.join("Library/Application Support/watcher")
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map_or_else(|| account.join(".local/share"), PathBuf::from)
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
    unpack(&home)?;

    std::env::set_current_dir(&home)?;
    // SAFETY: no other thread exists yet; the runtime starts after `prepare` returns.
    unsafe {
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
fn unpack(home: &Path) -> io::Result<()> {
    match fs::remove_dir_all(home.join("public/build")) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }

    for (path, contents) in BUNDLED_FILES {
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
