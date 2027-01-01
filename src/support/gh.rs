use std::path::{Path, PathBuf};

use laravel::process::{Process, ProcessResult};

/// Where Homebrew and the official installer put it: launchd starts the app with a `PATH` that has neither.
const LOCATIONS: [&str; 2] = ["/opt/homebrew/bin/gh", "/usr/local/bin/gh"];

/// GitHub's own command-line tool, used when the Mac happens to have it. Nothing may require it.
pub struct Gh {
    program: PathBuf,
}

/// Which workflow run a file must come from.
pub struct Origin<'a> {
    pub repository: &'a str,
    pub workflow: &'a str,
    pub tag: &'a str,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Attested {
    Yes,
    No,
    /// The tool could not tell: offline, or its sign-in no longer works.
    Unknown,
}

impl Gh {
    pub fn at(program: PathBuf) -> Self {
        Self { program }
    }

    /// The tool, if it is installed and signed in: it verifies nothing without an account.
    pub async fn find() -> Option<Self> {
        let program = LOCATIONS.map(PathBuf::from).into_iter().find(|path| path.is_file())?;
        let gh = Self::at(program);

        // Prints the token, hence `quietly`: only the exit code is wanted
        let is_signed_in = gh
            .command(&["auth", "token", "--hostname", "github.com"])
            .quietly()
            .run()
            .await
            .is_ok_and(|result| result.successful());

        is_signed_in.then_some(gh)
    }

    /// Whether GitHub holds a build attestation for a file with this checksum. Its signature is checked
    /// only by `verify`, which needs the file.
    pub async fn is_attested(&self, repository: &str, checksum: &str) -> Attested {
        let address = format!("repos/{repository}/attestations/sha256:{checksum}");

        match self.run(&["api", "--silent", &address]).await {
            Some(result) if result.successful() => Attested::Yes,
            Some(result) if result.see_in_error_output("HTTP 404") => Attested::No,
            _ => Attested::Unknown,
        }
    }

    /// Whether the file was built by that workflow, for that tag.
    pub async fn verify(&self, file: &Path, origin: &Origin<'_>) -> bool {
        let workflow = format!("{}/{}", origin.repository, origin.workflow);
        let source = format!("refs/tags/{}", origin.tag);

        self.run(&[
            "attestation",
            "verify",
            &file.to_string_lossy(),
            "--repo",
            origin.repository,
            "--signer-workflow",
            &workflow,
            "--source-ref",
            &source,
        ])
        .await
        .is_some_and(|result| result.successful())
    }

    async fn run(&self, arguments: &[&str]) -> Option<ProcessResult> {
        match self.command(arguments).run().await {
            Ok(result) => {
                if result.failed() {
                    tracing::warn!(command = arguments[0], error = %result.error_output(), "gh reported a failure");
                }
                Some(result)
            }
            Err(error) => {
                tracing::warn!(command = arguments[0], %error, "gh could not be run");
                None
            }
        }
    }

    /// Without the app's environment, which holds its key. `HOME` is where the tool finds its sign-in.
    fn command(&self, arguments: &[&str]) -> Process {
        let line = std::iter::once(self.program.as_os_str()).chain(arguments.iter().map(|argument| argument.as_ref()));

        Process::new(line)
            .without_inheriting_env()
            .env("HOME", std::env::var("HOME").unwrap_or_default())
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .env("GH_PROMPT_DISABLED", "1")
    }
}
