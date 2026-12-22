//! Temporary SMTP mail transport: delete this module once `laravel-rust` ships its own.
//!
//! Plain SMTP without TLS or authentication, meant for a local catcher such as Mailpit.

use laravel::mail::{Address, Email, SentMessage, Transport};
use lettre::address::Envelope;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};

use crate::config::mail::Smtp;

pub const MAILER: &str = "smtp";

pub struct SmtpTransport {
    mailer: AsyncSmtpTransport<Tokio1Executor>,
}

impl SmtpTransport {
    pub fn new(config: &Smtp) -> Self {
        let host = config.host.as_deref().unwrap_or("127.0.0.1");
        let port = config.port.unwrap_or(1025);

        Self {
            mailer: AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host)
                .port(port)
                .build(),
        }
    }
}

impl Transport for SmtpTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        // The MIME message carries no Bcc header: blind copies exist only in the envelope
        let recipients = email
            .to()
            .iter()
            .chain(email.cc())
            .chain(email.bcc())
            .map(envelope_address)
            .collect::<laravel::Result<Vec<_>>>()?;

        let envelope = Envelope::new(Some(envelope_address(email.from())?), recipients).map_err(failure)?;

        self.mailer
            .send_raw(&envelope, &email.to_mime().await?)
            .await
            .map_err(failure)?;

        Ok(SentMessage::default())
    }
}

fn envelope_address(address: &Address) -> laravel::Result<lettre::Address> {
    address.email().parse().map_err(failure)
}

fn failure(error: impl std::fmt::Display) -> laravel::Error {
    laravel::Error::msg(format!("SMTP delivery failed: {error}"))
}
