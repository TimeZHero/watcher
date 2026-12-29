use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use laravel::console::{Console, command};

use crate::standalone;

const LABEL: &str = "localhost.watcher";
const LOAD_ATTEMPTS: usize = 20;
const LOAD_PAUSE: Duration = Duration::from_millis(500);

/// Keep Watcher running: start it now, at every login, and again if it stops.
#[command("install")]
async fn install(console: &mut Console) -> laravel::Result<u8> {
    let Some((home, agents)) = locations(console) else {
        return Ok(1);
    };

    let installed = home.join("bin/watcher");
    let running = std::env::current_exe()?;
    if running != installed {
        fs::create_dir_all(home.join("bin"))?;
        // Copied aside first: the running agent keeps the old file open until it is replaced
        let staged = home.join("bin/watcher.new");
        fs::copy(&running, &staged)?;
        fs::rename(&staged, &installed)?;
    }

    fs::create_dir_all(&agents)?;
    let agent = agents.join(format!("{LABEL}.plist"));
    fs::write(
        &agent,
        agent_definition(&installed, &home.join("storage/logs/launchd.log")),
    )?;

    let domain = format!("gui/{}", user_id()?);
    // Fails when the agent is not loaded yet, which is the first install
    let _ = Command::new("/bin/launchctl")
        .args(["bootout", &format!("{domain}/{LABEL}")])
        .output();
    // `bootout` returns before the old agent is gone, and until then `bootstrap` is refused
    let loaded = retried(LOAD_ATTEMPTS, LOAD_PAUSE, || {
        let load = Command::new("/bin/launchctl")
            .args(["bootstrap", &domain])
            .arg(&agent)
            .output()?;

        Ok(load.status.success())
    })?;
    if !loaded {
        tracing::error!("launch agent could not be loaded");
        console.error("launchctl refused to load the agent.");
        return Ok(1);
    }

    tracing::info!("launch agent installed");
    console.success(format!(
        "Watcher is running at http://localhost:{} and starts at every login.",
        standalone::PORT
    ));
    console.info(format!("Data: {}", home.display()));

    Ok(0)
}

/// Stop Watcher and no longer start it at login. Feeds and entries stay where they are.
#[command("uninstall")]
async fn uninstall(console: &mut Console) -> laravel::Result<u8> {
    let Some((home, agents)) = locations(console) else {
        return Ok(1);
    };

    let _ = Command::new("/bin/launchctl")
        .args(["bootout", &format!("gui/{}/{LABEL}", user_id()?)])
        .output();
    let agent = agents.join(format!("{LABEL}.plist"));
    if agent.exists() {
        fs::remove_file(agent)?;
    }

    tracing::info!("launch agent removed");
    console.success("Watcher no longer runs in the background.");
    console.info(format!("Your data is still in {}", home.display()));

    Ok(0)
}

/// Runs `attempt` until it succeeds, at most `attempts` times with `pause` in between.
fn retried(
    attempts: usize,
    pause: Duration,
    mut attempt: impl FnMut() -> std::io::Result<bool>,
) -> std::io::Result<bool> {
    for number in 1..=attempts {
        if attempt()? {
            return Ok(true);
        }
        if number < attempts {
            std::thread::sleep(pause);
        }
    }

    Ok(false)
}

fn locations(console: &mut Console) -> Option<(std::path::PathBuf, std::path::PathBuf)> {
    if !cfg!(target_os = "macos") || !standalone::is_standalone() {
        console.error("This only works with a released binary on macOS.");
        return None;
    }

    let home = standalone::home()?;
    let agents = Path::new(&std::env::var_os("HOME")?).join("Library/LaunchAgents");

    Some((home, agents))
}

fn user_id() -> laravel::Result<String> {
    let output = Command::new("/usr/bin/id").arg("-u").output()?;

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn agent_definition(binary: &Path, log: &Path) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{binary}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <true/>
    <key>ProcessType</key>
    <string>Background</string>
    <key>StandardOutPath</key>
    <string>{log}</string>
    <key>StandardErrorPath</key>
    <string>{log}</string>
</dict>
</plist>
"#,
        binary = escape(&binary.to_string_lossy()),
        log = escape(&log.to_string_lossy()),
    )
}

fn escape(value: &str) -> String {
    value.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_action_refused_at_first_is_tried_until_it_succeeds() {
        let mut calls = 0;

        let succeeded = retried(5, Duration::ZERO, || {
            calls += 1;
            Ok(calls == 3)
        });

        assert!(succeeded.unwrap());
        assert_eq!(calls, 3);
    }

    #[test]
    fn an_action_that_keeps_being_refused_is_given_up() {
        let mut calls = 0;

        let succeeded = retried(4, Duration::ZERO, || {
            calls += 1;
            Ok(false)
        });

        assert!(!succeeded.unwrap());
        assert_eq!(calls, 4);
    }

    #[test]
    fn the_agent_starts_the_installed_binary_and_keeps_it_alive() {
        let definition = agent_definition(
            Path::new("/Users/a&b/Library/Application Support/watcher/bin/watcher"),
            Path::new("/tmp/launchd.log"),
        );

        assert!(definition.contains("<string>/Users/a&amp;b/Library/Application Support/watcher/bin/watcher</string>"));
        assert!(definition.contains("<key>KeepAlive</key>\n    <true/>"));
        assert!(definition.contains("<key>RunAtLoad</key>\n    <true/>"));
    }

    #[test]
    fn markup_in_a_path_cannot_add_to_the_definition() {
        let definition = agent_definition(Path::new("/tmp/</string><string>-x"), Path::new("/tmp/launchd.log"));

        assert!(definition.contains("<string>/tmp/&lt;/string&gt;&lt;string&gt;-x</string>"));
        assert_eq!(definition.matches("<string>").count(), 5);
    }
}
