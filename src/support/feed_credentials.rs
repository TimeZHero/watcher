//! What a feed that is not public needs to be sent with every request: a name and password,
//! a bearer token, or a header of the publisher's own. Stored encrypted and never shown again.

use std::fmt;

use laravel::crypt;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

const MAX_USERNAME_CHARACTERS: usize = 255;
const MAX_SECRET_CHARACTERS: usize = 4096;
const MAX_HEADER_NAME_CHARACTERS: usize = 64;

/// Headers the request sets itself, or that would change where it goes or how it is read.
const RESERVED_HEADERS: [&str; 11] = [
    "accept",
    "accept-encoding",
    "connection",
    "content-length",
    "host",
    "if-modified-since",
    "if-none-match",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

#[derive(Clone, Copy, Debug, Deserialize, Enum, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    None,
    Basic,
    Bearer,
    Header,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Credentials {
    Basic { username: String, password: String },
    Bearer { token: String },
    Header { name: String, value: String },
}

/// Credentials as a form or a tool call spells them: a kind and the fields that kind uses.
#[derive(Clone, Default, Deserialize)]
pub struct Parts {
    pub kind: Option<Kind>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub token: Option<String>,
    pub name: Option<String>,
    pub value: Option<String>,
}

/// What to do with the credentials a feed already has.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Change {
    #[default]
    Keep,
    Remove,
    Replace(Credentials),
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum CredentialsError {
    #[error("Enter the {0}.")]
    Missing(&'static str),
    #[error("The {0} is too long.")]
    TooLong(&'static str),
    #[error("The {0} cannot contain line breaks or control characters.")]
    ControlCharacters(&'static str),
    #[error("A header name is made of letters, digits and dashes.")]
    HeaderName,
    #[error("The {0} header is set by Watcher itself.")]
    ReservedHeader(String),
    #[error("Credentials are only sent over https, so the feed address must start with https://.")]
    NotEncrypted,
    #[error("The stored credentials can no longer be read. Enter them again.")]
    Unreadable,
}

impl CredentialsError {
    /// The input the problem is about, as `Parts` names it.
    pub fn field(&self) -> &'static str {
        match self {
            Self::Missing(field) | Self::TooLong(field) | Self::ControlCharacters(field) => match *field {
                "username" => "username",
                "password" => "password",
                "token" => "token",
                "header name" => "name",
                _ => "value",
            },
            Self::HeaderName | Self::ReservedHeader(_) => "name",
            Self::NotEncrypted | Self::Unreadable => "kind",
        }
    }
}

impl fmt::Debug for Credentials {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Credentials({:?}, [redacted])", self.kind())
    }
}

impl Parts {
    /// The change a submitted form asks for: no kind, or the stored kind with every field
    /// left empty, keeps what is stored, since stored secrets are never sent back to be resubmitted.
    pub fn change(self, stored: Option<Kind>) -> Result<Change, CredentialsError> {
        let is_blank = [&self.username, &self.password, &self.token, &self.name, &self.value]
            .into_iter()
            .all(|field| field.as_deref().is_none_or(str::is_empty));

        match self.kind {
            None => Ok(Change::Keep),
            Some(Kind::None) => Ok(Change::Remove),
            Some(kind) if is_blank && stored == Some(kind) => Ok(Change::Keep),
            Some(_) => Ok(self.credentials()?.map_or(Change::Remove, Change::Replace)),
        }
    }

    /// The credentials the parts spell out, checked; `None` when no kind was chosen.
    pub fn credentials(self) -> Result<Option<Credentials>, CredentialsError> {
        let credentials = match self.kind {
            None | Some(Kind::None) => return Ok(None),
            Some(Kind::Basic) => Credentials::Basic {
                username: required(self.username, "username", MAX_USERNAME_CHARACTERS)?,
                password: checked(self.password.unwrap_or_default(), "password", MAX_SECRET_CHARACTERS)?,
            },
            Some(Kind::Bearer) => Credentials::Bearer {
                token: required(self.token, "token", MAX_SECRET_CHARACTERS)?,
            },
            Some(Kind::Header) => Credentials::Header {
                name: header_name(self.name)?,
                value: required(self.value, "header value", MAX_SECRET_CHARACTERS)?,
            },
        };

        Ok(Some(credentials))
    }
}

impl Credentials {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Basic { .. } => Kind::Basic,
            Self::Bearer { .. } => Kind::Bearer,
            Self::Header { .. } => Kind::Header,
        }
    }

    /// Credentials travel only where the connection is encrypted.
    pub fn check_address(url: &str) -> Result<(), CredentialsError> {
        if url.starts_with("https://") {
            Ok(())
        } else {
            Err(CredentialsError::NotEncrypted)
        }
    }

    /// Encrypted with the application key, for the `feeds.credentials` column.
    pub fn seal(&self) -> laravel::Result<String> {
        crypt::encrypt_string(&serde_json::to_string(self)?)
    }

    /// Fails when the application key changed since the credentials were stored.
    pub fn open(sealed: &str) -> Result<Self, CredentialsError> {
        crypt::decrypt_string(sealed)
            .ok()
            .and_then(|opened| serde_json::from_str(&opened).ok())
            .ok_or(CredentialsError::Unreadable)
    }

    pub fn open_stored(sealed: Option<&str>) -> Result<Option<Self>, CredentialsError> {
        sealed.map(Self::open).transpose()
    }
}

fn required(value: Option<String>, field: &'static str, max_characters: usize) -> Result<String, CredentialsError> {
    let value = value.unwrap_or_default();
    if value.trim().is_empty() {
        return Err(CredentialsError::Missing(field));
    }

    checked(value, field, max_characters)
}

fn checked(value: String, field: &'static str, max_characters: usize) -> Result<String, CredentialsError> {
    if value.chars().count() > max_characters {
        return Err(CredentialsError::TooLong(field));
    }
    if value.chars().any(char::is_control) {
        return Err(CredentialsError::ControlCharacters(field));
    }

    Ok(value)
}

fn header_name(name: Option<String>) -> Result<String, CredentialsError> {
    let name = required(name, "header name", MAX_HEADER_NAME_CHARACTERS)?
        .trim()
        .to_ascii_lowercase();

    if !name
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || character == '-' || character == '_')
    {
        return Err(CredentialsError::HeaderName);
    }
    if RESERVED_HEADERS.contains(&name.as_str()) {
        return Err(CredentialsError::ReservedHeader(name));
    }

    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(kind: Kind) -> Parts {
        Parts {
            kind: Some(kind),
            ..Parts::default()
        }
    }

    #[test]
    fn each_kind_is_built_from_its_own_fields() {
        let basic = Parts {
            username: Some("reader".to_owned()),
            ..parts(Kind::Basic)
        };
        let bearer = Parts {
            token: Some("abc".to_owned()),
            ..parts(Kind::Bearer)
        };
        let header = Parts {
            name: Some(" X-API-Key ".to_owned()),
            value: Some("abc".to_owned()),
            ..parts(Kind::Header)
        };

        assert_eq!(
            basic.credentials(),
            Ok(Some(Credentials::Basic {
                username: "reader".to_owned(),
                password: String::new()
            }))
        );
        assert_eq!(
            bearer.credentials(),
            Ok(Some(Credentials::Bearer {
                token: "abc".to_owned()
            }))
        );
        assert_eq!(
            header.credentials(),
            Ok(Some(Credentials::Header {
                name: "x-api-key".to_owned(),
                value: "abc".to_owned()
            }))
        );
        assert_eq!(parts(Kind::None).credentials(), Ok(None));
        assert_eq!(Parts::default().credentials(), Ok(None));
    }

    #[test]
    fn missing_and_unsafe_fields_are_refused() {
        let line_break = Parts {
            token: Some("abc\r\nx-injected: 1".to_owned()),
            ..parts(Kind::Bearer)
        };
        let long = Parts {
            token: Some("x".repeat(MAX_SECRET_CHARACTERS + 1)),
            ..parts(Kind::Bearer)
        };
        let named = |name: &str| Parts {
            name: Some(name.to_owned()),
            value: Some("abc".to_owned()),
            ..parts(Kind::Header)
        };

        assert_eq!(
            parts(Kind::Basic).credentials(),
            Err(CredentialsError::Missing("username"))
        );
        assert_eq!(
            parts(Kind::Bearer).credentials(),
            Err(CredentialsError::Missing("token"))
        );
        assert_eq!(
            parts(Kind::Header).credentials(),
            Err(CredentialsError::Missing("header name"))
        );
        assert_eq!(
            named("x-api-key")
                .credentials()
                .map(|credentials| credentials.is_some()),
            Ok(true)
        );
        assert_eq!(
            line_break.credentials(),
            Err(CredentialsError::ControlCharacters("token"))
        );
        assert_eq!(long.credentials(), Err(CredentialsError::TooLong("token")));
        assert_eq!(named("x api key").credentials(), Err(CredentialsError::HeaderName));
        assert_eq!(
            named("Host").credentials(),
            Err(CredentialsError::ReservedHeader("host".to_owned()))
        );
    }

    #[test]
    fn a_form_left_empty_keeps_what_is_stored() {
        let retyped = Parts {
            token: Some("new".to_owned()),
            ..parts(Kind::Bearer)
        };

        assert_eq!(Parts::default().change(Some(Kind::Bearer)), Ok(Change::Keep));
        assert_eq!(parts(Kind::Bearer).change(Some(Kind::Bearer)), Ok(Change::Keep));
        assert_eq!(parts(Kind::None).change(Some(Kind::Bearer)), Ok(Change::Remove));
        assert_eq!(
            retyped.change(Some(Kind::Bearer)),
            Ok(Change::Replace(Credentials::Bearer {
                token: "new".to_owned()
            }))
        );
        assert_eq!(
            parts(Kind::Basic).change(Some(Kind::Bearer)),
            Err(CredentialsError::Missing("username"))
        );
        assert_eq!(
            parts(Kind::Bearer).change(None),
            Err(CredentialsError::Missing("token"))
        );
    }

    #[test]
    fn errors_name_the_field_they_are_about() {
        assert_eq!(CredentialsError::Missing("header name").field(), "name");
        assert_eq!(CredentialsError::Missing("header value").field(), "value");
        assert_eq!(CredentialsError::TooLong("token").field(), "token");
        assert_eq!(CredentialsError::HeaderName.field(), "name");
        assert_eq!(CredentialsError::NotEncrypted.field(), "kind");
    }

    #[test]
    fn credentials_are_only_for_encrypted_addresses() {
        assert_eq!(Credentials::check_address("https://example.com/feed"), Ok(()));
        assert_eq!(
            Credentials::check_address("http://example.com/feed"),
            Err(CredentialsError::NotEncrypted)
        );
    }

    #[test]
    fn debug_output_never_shows_the_secret() {
        let credentials = Credentials::Bearer {
            token: "very-secret".to_owned(),
        };

        assert_eq!(format!("{credentials:?}"), "Credentials(Bearer, [redacted])");
    }
}
