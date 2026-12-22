use laravel::config::Section;

/// Identifies the code a release was built from, using the image's build arguments.
#[derive(Debug, Clone, Section)]
pub struct Deployment {
    #[env("APP_NAME")]
    pub application_name: Option<String>,
    #[env("COMMIT_SHA")]
    pub commit: Option<String>,
    #[env("GIT_TAG")]
    pub tag: Option<String>,
    #[env("BRANCH")]
    pub branch: Option<String>,
}

impl Deployment {
    /// `package@version` for a tagged build, the bare commit SHA otherwise.
    pub fn release(&self) -> Option<String> {
        let tag = self.tag.as_deref().filter(|tag| !tag.is_empty());

        match tag {
            Some(tag) => {
                let package = slug(self.application_name.as_deref().unwrap_or("laravel"));
                let version = tag.trim_start_matches('v');

                Some(format!("{package}@{version}"))
            }
            None => self.commit.clone().filter(|commit| !commit.is_empty()),
        }
    }
}

fn slug(value: &str) -> String {
    value
        .to_lowercase()
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deployment(tag: Option<&str>, commit: Option<&str>) -> Deployment {
        Deployment {
            application_name: Some("My App".to_owned()),
            commit: commit.map(str::to_owned),
            tag: tag.map(str::to_owned),
            branch: None,
        }
    }

    #[test]
    fn a_tagged_release_is_named_package_at_version() {
        assert_eq!(
            deployment(Some("v1.4.0"), Some("abc123")).release().as_deref(),
            Some("my-app@1.4.0")
        );
    }

    #[test]
    fn an_untagged_release_is_the_commit_sha() {
        assert_eq!(deployment(None, Some("abc123")).release().as_deref(), Some("abc123"));
        assert_eq!(
            deployment(Some(""), Some("abc123")).release().as_deref(),
            Some("abc123")
        );
    }
}
