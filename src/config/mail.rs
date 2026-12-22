use laravel::config::mail::{Mail, MailerConfig};
use laravel::config::{self, Env, Section};

use crate::smtp;

#[config::section]
fn mail(env: &Env) -> Mail {
    let mut mail = Mail::from_env(env);

    mail.add_mailer(smtp::MAILER, MailerConfig::custom(smtp::MAILER));

    mail
}

/// Where the temporary SMTP transport delivers. Remove together with `src/smtp.rs`.
#[derive(Debug, Clone, Section)]
pub struct Smtp {
    #[env("MAIL_HOST")]
    pub host: Option<String>,
    #[env("MAIL_PORT")]
    pub port: Option<u16>,
}
