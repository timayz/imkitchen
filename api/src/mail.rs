//! The mails of the api: the one-time codes that prove an address, and the
//! messages written to imkitchen, to who answers them
//! ([`crate::contact::mail`]).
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
//! client to show the one it can. A message written to imkitchen is mailed
//! in the language of who wrote it, the one to answer in.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use anyhow::Context as _;
use evento::metadata::Event;
use evento::subscription::{Context, SubscriptionBuilder};
use imkitchen_design::{Color, Tokens};
use lettre::message::{Mailbox, MultiPart};
use lettre::transport::smtp;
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

/// A message written to imkitchen, as it is mailed to who answers them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactMail {
    /// Who it is mailed to: `name <address>` or an address.
    pub to: String,
    /// Who wrote, as they name themselves.
    pub name: String,
    /// Where they are answered: what a reply to the mail goes to.
    pub email: String,
    pub message: String,
    /// The language they read, as its tag.
    pub language: String,
}

/// What sends the mails.
#[async_trait::async_trait]
pub trait Mailer: Send + Sync {
    async fn send_code(&self, mail: &CodeMail) -> Result<(), MailError>;
    async fn send_contact(&self, mail: &ContactMail) -> Result<(), MailError>;
}

/// Who the messages written to imkitchen are mailed to, as the configuration
/// says: nobody when it names no address.
pub fn contact_to(config: &MailConfig) -> anyhow::Result<Option<&str>> {
    let Some(to) = config.contact_to.as_deref().filter(|to| !to.is_empty()) else {
        return Ok(None);
    };
    to.parse::<Mailbox>()
        .context("mail.contact_to is not `name <address>` or an address")?;
    Ok(Some(to))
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
        self.transport.send(message).await.map_err(refusal)?;
        Ok(())
    }

    async fn send_contact(&self, mail: &ContactMail) -> Result<(), MailError> {
        let message = contact_message(&self.from, mail)?;
        self.transport.send(message).await.map_err(refusal)?;
        Ok(())
    }
}

/// What the server's refusal means for the mail it was handed.
fn refusal(err: smtp::Error) -> MailError {
    match err.is_permanent() {
        true => MailError::Undeliverable(err.to_string()),
        false => MailError::NotSent(err.to_string()),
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

/// The mail of a message written to imkitchen as the server is handed it:
/// from the api, as every mail is, with the sender to reply to.
fn contact_message(from: &Mailbox, mail: &ContactMail) -> Result<Message, MailError> {
    let to = mail
        .to
        .parse::<Mailbox>()
        .map_err(|err| MailError::Undeliverable(err.to_string()))?;
    let written = Written::contact(mail);
    let mut message = Message::builder().from(from.clone()).to(to);
    // Nothing proves the address is one: without it the mail still says
    // where they asked to be answered.
    if let Ok(address) = mail.email.parse() {
        message = message.reply_to(Mailbox::new(Some(one_line(&mail.name)), address));
    }
    message
        .subject(written.subject)
        .multipart(MultiPart::alternative_plain_html(
            written.text,
            written.html,
        ))
        .map_err(|err| MailError::NotSent(err.to_string()))
}

/// `text` on one line, for a header: a name is kept as it was written,
/// line breaks included.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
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
            html: html(
                locale,
                &subject,
                &lead,
                Shown::Code(code),
                &format!("{lasts} {ignore}"),
            ),
            subject: subject.into_owned(),
        }
    }

    /// A message written to imkitchen, in the language of who wrote it.
    fn contact(mail: &ContactMail) -> Self {
        let locale = Locale::from_tag(&mail.language).unwrap_or_default();
        let name = one_line(&mail.name);
        let sentence = |key: &str| {
            locale
                .sentence(&format!("mails.contact.{key}"))
                .expect("api/locales words every mail")
                .replace("%{name}", &name)
                .replace("%{email}", &mail.email)
        };
        let subject = sentence("subject");
        let lead = sentence("lead");
        let answer = sentence("answer");
        let message = &mail.message;
        Self {
            text: format!("{lead}\n\n{message}\n\n{answer}\n"),
            html: html(locale, &subject, &lead, Shown::Message(message), &answer),
            subject,
        }
    }
}

/// What a mail is about, set apart from its sentences.
enum Shown<'a> {
    /// A one-time code, to read and type.
    Code(&'a str),
    /// What someone wrote, line by line as they wrote it.
    Message(&'a str),
}

/// The colours a mail is drawn with, in light or in dark.
struct Palette {
    ground: Color,
    surface: Color,
    quiet: Color,
    sun_soft: Color,
    ink: Color,
    ink_muted: Color,
    tomato: Color,
}

/// What the HTML of a mail is drawn with: the colours, the fonts and the
/// corners of the design (`design/tokens.toml`). A mail client loads no
/// font, so a family stands for what follows it.
struct Look {
    light: Palette,
    /// For a mail client that follows the system: the others draw the
    /// light colours, or darken them their own way.
    dark: Palette,
    serif: String,
    sans: String,
    /// The corners of what is set apart in the card, and of the card.
    radius: u16,
    radius_card: u16,
}

static LOOK: LazyLock<Look> = LazyLock::new(|| {
    let tokens = Tokens::load();
    let palette = |colors: &imkitchen_design::Entries<Color>| {
        let color = |name: &str| {
            *colors
                .get(name)
                .unwrap_or_else(|| panic!("no colour `{name}` in the design"))
        };
        Palette {
            ground: color("ground"),
            surface: color("surface"),
            quiet: color("quiet"),
            sun_soft: color("sun-soft"),
            ink: color("ink"),
            ink_muted: color("ink-muted"),
            tomato: color("tomato"),
        }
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
    let radius = |name: &str| {
        *tokens
            .radius
            .get(name)
            .unwrap_or_else(|| panic!("no radius `{name}` in the design"))
    };
    Look {
        light: palette(&tokens.color.light),
        dark: palette(&tokens.color.dark),
        serif: font("serif"),
        sans: font("sans"),
        radius: radius("md"),
        radius_card: radius("lg"),
    }
});

/// The HTML of a mail: the name of imkitchen, a card with no edge that
/// holds what the mail says, and a line about imkitchen under it.
///
/// Laid out with tables and every style on its element, as mail clients
/// ask. The dark colours are in the one stylesheet a mail has, by class:
/// a client that reads none keeps the light ones.
fn html(locale: Locale, subject: &str, lead: &str, shown: Shown<'_>, note: &str) -> String {
    let Look {
        light,
        dark,
        serif,
        sans,
        radius,
        radius_card,
    } = &*LOOK;
    let Palette {
        ground,
        surface,
        quiet,
        sun_soft,
        ink,
        ink_muted,
        tomato,
    } = light;
    let lang = locale.as_str();
    let (subject, lead, note) = (escape(subject), escape(lead), escape(note));
    let tagline = escape(
        &locale
            .sentence("mails.tagline")
            .expect("api/locales words every mail"),
    );
    // A code is what its mail is for: its sentence is a title, and the
    // code is on the tint of the sun, large enough to read at a glance. A
    // message is read: its sentence says who wrote, in the text.
    let (lead, shown) = match shown {
        Shown::Code(code) => (
            format!(
                r#"<p class="ik-ink" style="margin:0 0 20px;font-family:{serif};font-size:24px;line-height:30px;font-weight:400;color:{ink}">{lead}</p>"#
            ),
            format!(
                r#"<p class="ik-code" style="margin:0 0 24px;padding:20px 16px;background:{sun_soft};border-radius:{radius}px;font-size:36px;line-height:44px;font-weight:700;letter-spacing:0.12em;text-align:center;color:{ink}">{}</p>"#,
                escape(code)
            ),
        ),
        Shown::Message(message) => (
            format!(
                r#"<p class="ik-ink" style="margin:0 0 16px;font-size:17px;line-height:26px;color:{ink}">{lead}</p>"#
            ),
            format!(
                r#"<p class="ik-message" style="margin:0 0 24px;padding:16px 20px;background:{quiet};border-radius:{radius}px;font-size:17px;line-height:26px;color:{ink}">{}</p>"#,
                escape(message).replace('\n', "<br>\n")
            ),
        ),
    };
    let Palette {
        ground: dark_ground,
        surface: dark_surface,
        quiet: dark_quiet,
        sun_soft: dark_sun_soft,
        ink: dark_ink,
        ink_muted: dark_ink_muted,
        tomato: dark_tomato,
    } = dark;
    format!(
        r#"<!doctype html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<meta name="supported-color-schemes" content="light dark">
<title>{subject}</title>
<style>
@media (prefers-color-scheme: dark) {{
.ik-ground {{ background: {dark_ground} !important; }}
.ik-card {{ background: {dark_surface} !important; }}
.ik-ink {{ color: {dark_ink} !important; }}
.ik-muted {{ color: {dark_ink_muted} !important; }}
.ik-brand {{ color: {dark_tomato} !important; }}
.ik-code {{ background: {dark_sun_soft} !important; color: {dark_ink} !important; }}
.ik-message {{ background: {dark_quiet} !important; color: {dark_ink} !important; }}
}}
</style>
</head>
<body class="ik-ground" style="margin:0;padding:0;background:{ground};font-family:{sans}">
<table role="presentation" class="ik-ground" width="100%" cellpadding="0" cellspacing="0" border="0" style="background:{ground}">
<tr>
<td align="center" style="padding:32px 16px">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="max-width:480px">
<tr>
<td class="ik-brand" style="padding:0 8px 20px;font-family:{serif};font-size:26px;line-height:32px;font-weight:400;color:{tomato}">imkitchen</td>
</tr>
<tr>
<td class="ik-card" style="padding:32px 24px;background:{surface};border-radius:{radius_card}px;font-family:{sans}">
{lead}
{shown}
<p class="ik-muted" style="margin:0;font-size:15px;line-height:22px;color:{ink_muted}">{note}</p>
</td>
</tr>
<tr>
<td class="ik-muted" style="padding:20px 8px 0;font-family:{sans};font-size:13px;line-height:18px;color:{ink_muted}">imkitchen · {tagline}</td>
</tr>
</table>
</td>
</tr>
</table>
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
    fn a_mail_is_drawn_with_the_design_in_light_and_in_dark() {
        let tokens = Tokens::load();
        let color = |colors: &imkitchen_design::Entries<Color>, name: &str| {
            colors.get(name).unwrap().to_string()
        };
        let code = Written::of(&mail(ChallengePurpose::SignIn, Some("fr"))).html;
        let message = Written::contact(&contact("en")).html;
        for html in [&code, &message] {
            // The light colours on the elements, the dark ones in the one
            // stylesheet, for a client that follows the system.
            let ground = color(&tokens.color.light, "ground");
            assert!(html.contains(&format!("background:{ground}")), "{html}");
            let (_, dark) = html.split_once("prefers-color-scheme: dark").unwrap();
            let (dark, _) = dark.split_once("</style>").unwrap();
            for name in ["ground", "surface", "ink", "ink-muted", "tomato"] {
                let named = color(&tokens.color.dark, name);
                assert!(dark.contains(&named), "{name} in {dark}");
            }
            assert!(html.contains(r#"<meta name="color-scheme" content="light dark">"#));
        }
        // A code on the tint of the sun, and under the card what imkitchen
        // is, in the language of the mail.
        let sun = color(&tokens.color.light, "sun-soft");
        assert!(code.contains(&format!("background:{sun}")), "{code}");
        assert!(
            code.contains("imkitchen · Votre livre de cuisine"),
            "{code}"
        );
        assert!(
            message.contains("imkitchen · Your own cookbook"),
            "{message}"
        );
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

    fn contact(language: &str) -> ContactMail {
        ContactMail {
            to: "The kitchen <hello@imkitchen.test>".to_owned(),
            name: "Alice\nBcc: eve@example.com".to_owned(),
            email: "alice@example.com".to_owned(),
            message: "Hello!\nIs <b>this</b> yours?".to_owned(),
            language: language.to_owned(),
        }
    }

    #[test]
    fn a_message_is_mailed_in_its_language_with_its_sender_to_reply_to() {
        let from: Mailbox = "imkitchen <no-reply@imkitchen.test>".parse().unwrap();

        let french = Written::contact(&contact("fr"));
        assert_eq!(french.subject, "Message de Alice Bcc: eve@example.com");
        assert_eq!(
            french.text,
            "Alice Bcc: eve@example.com (alice@example.com) a écrit à imkitchen :\n\n\
             Hello!\nIs <b>this</b> yours?\n\n\
             Répondez à ce mail pour lui répondre.\n"
        );
        assert!(french.html.contains(r#"<html lang="fr">"#));
        assert!(
            french
                .html
                .contains("Hello!<br>\nIs &lt;b&gt;this&lt;/b&gt; yours?")
        );
        // A language the api does not speak: English.
        let english = Written::contact(&contact("de"));
        assert_eq!(english.subject, "Message from Alice Bcc: eve@example.com");
        for locale in Locale::ALL {
            let written = Written::contact(&contact(locale.as_str()));
            for said in [&written.subject, &written.text, &written.html] {
                assert!(!said.contains("%{"), "{locale:?}: {said}");
            }
        }

        let message = contact_message(&from, &contact("en")).unwrap();
        let sent = String::from_utf8(message.formatted()).unwrap();
        let headers = sent.split("\r\n\r\n").next().unwrap();
        assert!(headers.contains("From: imkitchen <no-reply@imkitchen.test>\r\n"));
        assert!(headers.contains("To: \"The kitchen\" <hello@imkitchen.test>\r\n"));
        let reply_to = headers
            .lines()
            .find(|line| line.starts_with("Reply-To: "))
            .expect("who to reply to");
        assert!(reply_to.ends_with(" <alice@example.com>"), "{reply_to}");
        // What they named themselves adds no header of its own.
        assert!(!headers.contains("\r\nBcc:"), "{headers}");
        assert!(sent.contains("multipart/alternative"), "{sent}");

        // An address that is not one: mailed all the same, with no reply.
        let unknown = ContactMail {
            email: "not an address".to_owned(),
            ..contact("en")
        };
        let message = contact_message(&from, &unknown).unwrap();
        let sent = String::from_utf8(message.formatted()).unwrap();
        assert!(!sent.contains("Reply-To"), "{sent}");

        let nowhere = ContactMail {
            to: "not an address".to_owned(),
            ..contact("en")
        };
        assert!(matches!(
            contact_message(&from, &nowhere),
            Err(MailError::Undeliverable(_))
        ));
    }

    #[test]
    fn the_messages_are_mailed_to_the_address_of_the_configuration() {
        let config = |contact_to: Option<&str>| MailConfig {
            smtp_url: crate::config::Secret::new("smtp://localhost:1025"),
            from: "imkitchen <no-reply@imkitchen.test>".to_owned(),
            contact_to: contact_to.map(str::to_owned),
        };
        for to in ["hello@imkitchen.test", "The kitchen <hello@imkitchen.test>"] {
            assert_eq!(contact_to(&config(Some(to))).unwrap(), Some(to));
        }
        // To nobody: no address, or an empty one as an environment gives it.
        assert_eq!(contact_to(&config(None)).unwrap(), None);
        assert_eq!(contact_to(&config(Some(""))).unwrap(), None);
        let err = contact_to(&config(Some("the kitchen"))).unwrap_err();
        assert!(err.to_string().contains("mail.contact_to"), "{err}");
    }

    #[test]
    fn what_is_written_cannot_be_read_as_html() {
        assert_eq!(
            escape(r#"<a href="x">l'eau & le feu</a>"#),
            "&lt;a href=&quot;x&quot;&gt;l&#39;eau &amp; le feu&lt;/a&gt;"
        );
    }
}
