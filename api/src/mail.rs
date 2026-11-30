//! Mails the one-time codes that prove an address.
//!
//! The command that issues a code mails nothing: it records the intent, and
//! [`code_mails_subscription`] sees it on every node. The node that writes
//! its claim on the challenge first is the one that mails; it derives the
//! code from the nonce the event carries, under the secret the nodes share,
//! and records how the send went. A server that refuses the address for good
//! leaves the challenge undeliverable, and the person may ask again at once;
//! one that does not answer is tried again later, for as long as the code
//! lives. The send runs off the subscription's cursor, so a mail server
//! that is down holds nothing else up; a node that stops in between loses
//! the mail, and the person asks for another code.
//!
//! A mail is written in the language its code was asked in, which the
//! challenge keeps for the node that mails: the sentences are those of
//! `api/locales`, under `mails`. It goes out as text and as HTML, for a
//! client to show the one it can.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use anyhow::Context as _;
use evento::metadata::Event;
use evento::subscription::{Context, SubscriptionBuilder};
use imkitchen_design::{Color, Tokens};
use lettre::message::{Mailbox, MultiPart};
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use timada_core::{Claimant, Sending, unix_now};
use timada_identity::aggregator::CodeIssued;
use timada_identity::{CODE_TTL_SECS, ChallengePurpose, CodeMail, CodeVerifier, Command};

use crate::cluster::Executor;
use crate::config::MailConfig;
use crate::locale::Locale;

/// The cursor identity of the subscription, in the store. One per node.
pub const CODE_MAILS_SUBSCRIPTION: &str = "imkitchen-api/code-mails";

/// Why a mail did not go out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailError {
    /// The server refused the address for good, or it is not one.
    Undeliverable(String),
    /// Worth another try: the server did not answer, or not for good.
    NotSent(String),
}

/// What sends the mails.
#[async_trait::async_trait]
pub trait Mailer: Send + Sync {
    async fn send_code(&self, mail: &CodeMail) -> Result<(), MailError>;
}

/// The configured SMTP server.
pub struct Smtp {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
}

impl Smtp {
    pub fn new(config: &MailConfig) -> anyhow::Result<Self> {
        Ok(Self {
            transport: AsyncSmtpTransport::<Tokio1Executor>::from_url(config.smtp_url.expose())
                .context("mail.smtp_url is not an SMTP URL")?
                .build(),
            from: config
                .from
                .parse()
                .context("mail.from is not `name <address>`")?,
        })
    }
}

#[async_trait::async_trait]
impl Mailer for Smtp {
    async fn send_code(&self, mail: &CodeMail) -> Result<(), MailError> {
        let message = message(&self.from, mail)?;
        match self.transport.send(message).await {
            Ok(_) => Ok(()),
            Err(err) if err.is_permanent() => Err(MailError::Undeliverable(err.to_string())),
            Err(err) => Err(MailError::NotSent(err.to_string())),
        }
    }
}

/// The mail of a code as the server is handed it: the text, and the HTML
/// next to it for a client that shows it.
fn message(from: &Mailbox, mail: &CodeMail) -> Result<Message, MailError> {
    let to = mail
        .email
        .parse::<Mailbox>()
        .map_err(|err| MailError::Undeliverable(err.to_string()))?;
    let written = Written::of(mail);
    Message::builder()
        .from(from.clone())
        .to(to)
        .subject(written.subject)
        .multipart(MultiPart::alternative_plain_html(
            written.text,
            written.html,
        ))
        .map_err(|err| MailError::NotSent(err.to_string()))
}

/// The language a code is mailed in: the one it was asked in, English when
/// the api does not speak it or none was said.
fn locale(mail: &CodeMail) -> Locale {
    mail.language
        .as_deref()
        .and_then(Locale::from_tag)
        .unwrap_or_default()
}

/// What a mail says, in its language: the text for a client that shows
/// nothing else, and the same sentences as HTML.
struct Written {
    subject: String,
    text: String,
    html: String,
}

impl Written {
    fn of(mail: &CodeMail) -> Self {
        let locale = locale(mail);
        let purpose = match mail.purpose {
            ChallengePurpose::Register => "register",
            ChallengePurpose::SignIn => "sign_in",
            ChallengePurpose::ResetPassword => "reset_password",
        };
        let sentence = |key: &str| {
            locale
                .sentence(&format!("mails.code.{key}"))
                .expect("api/locales words every mail")
        };
        let subject = sentence(&format!("{purpose}.subject"));
        let lead = sentence(&format!("{purpose}.lead"));
        let minutes = (CODE_TTL_SECS / 60).to_string();
        let lasts = sentence("lasts").replace("%{minutes}", &minutes);
        let ignore = sentence("ignore");
        let code = &mail.code;
        Self {
            text: format!("{lead} {code}\n\n{lasts} {ignore}\n"),
            html: html(locale, &subject, &lead, code, &format!("{lasts} {ignore}")),
            subject: subject.into_owned(),
        }
    }
}

/// What the HTML of a mail is drawn with: the light colours and the fonts
/// of the design (`design/tokens.toml`). A mail client loads no font, so a
/// family stands for what follows it.
struct Look {
    paper: Color,
    surface: Color,
    sunken: Color,
    line: Color,
    ink: Color,
    ink_muted: Color,
    accent: Color,
    serif: String,
    sans: String,
    radius: u16,
}

static LOOK: LazyLock<Look> = LazyLock::new(|| {
    let tokens = Tokens::load();
    let color = |name: &str| {
        *tokens
            .color
            .light
            .get(name)
            .unwrap_or_else(|| panic!("no colour `{name}` in the design"))
    };
    let font = |name: &str| {
        let font = tokens
            .font
            .get(name)
            .unwrap_or_else(|| panic!("no font `{name}` in the design"));
        std::iter::once(&font.family)
            .chain(&font.fallback)
            // In a `style="…"`: a name of several words is quoted with '.
            .map(|family| match family.contains(' ') {
                true => format!("'{family}'"),
                false => family.clone(),
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    Look {
        paper: color("paper"),
        surface: color("surface"),
        sunken: color("sunken"),
        line: color("line"),
        ink: color("ink"),
        ink_muted: color("ink-muted"),
        accent: color("accent"),
        serif: font("serif"),
        sans: font("sans"),
        radius: *tokens
            .radius
            .get("md")
            .expect("no radius `md` in the design"),
    }
});

/// The HTML of a mail: every style is on its element, as mail clients ask.
fn html(locale: Locale, subject: &str, lead: &str, code: &str, note: &str) -> String {
    let Look {
        paper,
        surface,
        sunken,
        line,
        ink,
        ink_muted,
        accent,
        serif,
        sans,
        radius,
    } = &*LOOK;
    let lang = locale.as_str();
    let (subject, lead, code, note) = (escape(subject), escape(lead), escape(code), escape(note));
    format!(
        r#"<!doctype html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{subject}</title>
</head>
<body style="margin:0;padding:24px 16px;background:{paper};color:{ink};font-family:{sans}">
<div style="max-width:480px;margin:0 auto;padding:32px 24px;background:{surface};border:1px solid {line};border-radius:{radius}px">
<p style="margin:0 0 24px;font-family:{serif};font-size:20px;line-height:28px;font-weight:600;color:{accent}">imkitchen</p>
<p style="margin:0 0 16px;font-size:16px;line-height:24px">{lead}</p>
<p style="margin:0 0 24px;padding:16px;background:{sunken};border-radius:{radius}px;font-family:ui-monospace, Menlo, Consolas, monospace;font-size:32px;line-height:40px;font-weight:600;letter-spacing:0.2em;text-align:center">{code}</p>
<p style="margin:0;font-size:14px;line-height:20px;color:{ink_muted}">{note}</p>
</div>
</body>
</html>
"#
    )
}

/// `text` as HTML shows it, between tags or in an attribute.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// What a send needs, shared by the handler and the sends it starts.
#[derive(Clone)]
struct Mails {
    identity: Arc<Command<Executor>>,
    mailer: Arc<dyn Mailer>,
    /// What this node signs its claims with.
    node: Arc<str>,
}

/// Follows the challenges and mails their codes, writing through
/// `executor`. Every node runs it; the node that claims a code's mail first
/// is the one that sends it. `node` names this one among them.
pub fn code_mails_subscription(
    executor: &Executor,
    mailer: Arc<dyn Mailer>,
    codes: Arc<dyn CodeVerifier>,
    node: &str,
) -> SubscriptionBuilder<Executor> {
    SubscriptionBuilder::new(CODE_MAILS_SUBSCRIPTION)
        .data(Mails {
            identity: Arc::new(Command::new(executor.clone(), codes)),
            mailer,
            node: node.into(),
        })
        .handler(on_code_issued())
        .retry(5)
}

#[evento::subscription]
async fn on_code_issued<E: evento::Executor>(
    context: &Context<'_, E>,
    event: Event<CodeIssued>,
) -> anyhow::Result<()> {
    // A code of the past, met again by a cursor that starts over.
    if event.data.expires_at <= unix_now() {
        return Ok(());
    }
    let mails: Mails = context.extract();
    let challenge_id = event.aggregate_id.clone();
    let issued_version = event.version;
    tokio::spawn(async move {
        if let Err(err) = deliver(&mails, &challenge_id, issued_version).await {
            tracing::error!(err = format!("{err:#}"), challenge_id, "cannot mail a code");
        }
    });
    Ok(())
}

/// Claims the mail of the code `CodeIssued` at `issued_version` recorded,
/// sends it and records how it went, again after each failure worth a retry
/// until the challenge says to stop: the code was used, replaced or expired,
/// another node took the send, or the tries ran out.
async fn deliver(mails: &Mails, challenge_id: &str, issued_version: u16) -> anyhow::Result<()> {
    let identity = &mails.identity;
    loop {
        let now = unix_now();
        let claimant = Claimant {
            node: &mails.node,
            now,
        };
        let Some(mail) = identity
            .claim_code_mail(challenge_id, issued_version, claimant)
            .await?
        else {
            return Ok(());
        };
        let reason = match mails.mailer.send_code(&mail).await {
            Ok(()) => {
                identity
                    .record_code_mail_sent(challenge_id, issued_version)
                    .await?;
                return Ok(());
            }
            Err(MailError::Undeliverable(reason)) => {
                tracing::info!(reason, "a code's address was refused");
                identity
                    .record_code_mail_undeliverable(challenge_id, issued_version, &reason)
                    .await?;
                return Ok(());
            }
            Err(MailError::NotSent(reason)) => reason,
        };
        tracing::warn!(reason, "a code was not mailed");
        identity
            .record_code_mail_not_sent(challenge_id, issued_version, &mails.node, &reason, now)
            .await?;
        let retry_at = match identity.load_email_challenge_by_id(challenge_id).await? {
            Some(challenge) if challenge.issued_version == issued_version => match challenge.mail {
                Sending::Deferred { retry_at, .. } => retry_at,
                _ => return Ok(()),
            },
            _ => return Ok(()),
        };
        tokio::time::sleep(Duration::from_secs(retry_at.saturating_sub(unix_now()))).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PURPOSES: [ChallengePurpose; 3] = [
        ChallengePurpose::Register,
        ChallengePurpose::SignIn,
        ChallengePurpose::ResetPassword,
    ];

    fn mail(purpose: ChallengePurpose, language: Option<&str>) -> CodeMail {
        CodeMail {
            email: "alice@example.com".to_owned(),
            purpose,
            language: language.map(str::to_owned),
            code: "123456".to_owned(),
        }
    }

    #[test]
    fn a_mail_is_written_in_the_language_its_code_was_asked_in() {
        let french = Written::of(&mail(ChallengePurpose::SignIn, Some("fr")));
        assert_eq!(french.subject, "Votre code imkitchen pour vous connecter");
        assert_eq!(
            french.text,
            "Votre code pour vous connecter : 123456\n\n\
             Il est valable 10 minutes. Si vous ne l'avez pas demandé, ignorez ce mail : \
             rien ne se passe sans le code.\n"
        );
        assert!(french.html.contains(r#"<html lang="fr">"#));
        assert!(french.html.contains("Votre code pour vous connecter :"));
        assert!(french.html.contains("Si vous ne l&#39;avez pas demandé"));

        // A language the api does not speak, or none: English.
        for language in [Some("en"), Some("de"), None] {
            let english = Written::of(&mail(ChallengePurpose::SignIn, language));
            assert_eq!(english.subject, "Your imkitchen code to sign in");
            assert!(english.text.starts_with("Your code to sign in: 123456\n"));
            assert!(english.html.contains(r#"<html lang="en">"#));
        }
    }

    #[test]
    fn every_mail_is_worded_in_every_language() {
        let mut subjects = Vec::new();
        for locale in Locale::ALL {
            for purpose in PURPOSES {
                let written = Written::of(&mail(purpose, Some(locale.as_str())));
                for body in [&written.text, &written.html] {
                    assert!(body.contains("123456"), "{purpose:?} in {locale:?}");
                    assert!(!body.contains("%{"), "{purpose:?} in {locale:?}");
                }
                subjects.push(written.subject);
            }
        }
        let said = subjects.len();
        subjects.sort();
        subjects.dedup();
        assert_eq!(subjects.len(), said, "a subject of its own each");
    }

    #[test]
    fn a_mail_holds_its_text_next_to_its_html() {
        let from: Mailbox = "imkitchen <no-reply@imkitchen.test>".parse().unwrap();
        let message = message(&from, &mail(ChallengePurpose::Register, Some("fr"))).unwrap();
        let sent = String::from_utf8(message.formatted()).unwrap();
        assert!(sent.contains("multipart/alternative"), "{sent}");
        let text = sent.find("text/plain").expect("a text part");
        let html = sent.find("text/html").expect("an HTML part");
        // The last part is the one a client prefers.
        assert!(text < html, "{sent}");

        let nowhere = CodeMail {
            email: "not an address".to_owned(),
            ..mail(ChallengePurpose::Register, None)
        };
        assert!(matches!(
            super::message(&from, &nowhere),
            Err(MailError::Undeliverable(_))
        ));
    }

    #[test]
    fn what_is_written_cannot_be_read_as_html() {
        assert_eq!(
            escape(r#"<a href="x">l'eau & le feu</a>"#),
            "&lt;a href=&quot;x&quot;&gt;l&#39;eau &amp; le feu&lt;/a&gt;"
        );
    }
}
