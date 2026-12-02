//! Users, their sign-in methods and their sessions: the aggregates of
//! `timada-identity`, as the api writes them. And what a device that signed
//! in is named, the same to the api and to app ([`device`]).

pub use timada_identity::aggregator::*;
pub use timada_identity::invitation::AccountInvitation;
// What the events' fields are made of.
pub use timada_identity::{ChallengePurpose, SignInMethod};
// The id of the stream of a session, from the hash of its token.
pub use timada_identity::session_id;

/// What a device names itself as, read from its `User-Agent`: the
/// application that signed in, and the system it runs on. Each is left out
/// when the device does not say it in a way known here.
pub fn device(user_agent: Option<&str>) -> (Option<&'static str>, Option<&'static str>) {
    let Some(agent) = user_agent else {
        return (None, None);
    };
    let says = |word: &str| agent.contains(word);
    // The browsers name each other: the most particular word first.
    let app = if agent.starts_with("imkitchen") {
        Some("imkitchen")
    } else if says("Edg/") || says("EdgA/") || says("EdgiOS/") {
        Some("Edge")
    } else if says("OPR/") {
        Some("Opera")
    } else if says("Firefox/") || says("FxiOS/") {
        Some("Firefox")
    } else if says("Chrome/") || says("CriOS/") {
        Some("Chrome")
    } else if says("Safari/") {
        Some("Safari")
    } else {
        None
    };
    // Android says Linux too, and an iPhone Mac OS X.
    let system = if says("Android") {
        Some("Android")
    } else if says("iPhone") || says("iPad") || says("iOS") {
        Some("iOS")
    } else if says("Windows") {
        Some("Windows")
    } else if says("CrOS") {
        Some("ChromeOS")
    } else if says("Mac OS X") || says("Macintosh") {
        Some("macOS")
    } else if says("Linux") {
        Some("Linux")
    } else {
        None
    };
    (app, system)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_is_named_from_what_it_says() {
        for (agent, named) in [
            (
                "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0",
                (Some("Firefox"), Some("Linux")),
            ),
            (
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
                 Chrome/140.0.0.0 Safari/537.36 Edg/140.0.0.0",
                (Some("Edge"), Some("Windows")),
            ),
            (
                "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) \
                 Chrome/140.0.0.0 Mobile Safari/537.36",
                (Some("Chrome"), Some("Android")),
            ),
            (
                "Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) AppleWebKit/605.1.15 \
                 (KHTML, like Gecko) Version/18.5 Mobile/15E148 Safari/604.1",
                (Some("Safari"), Some("iOS")),
            ),
            (
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 \
                 (KHTML, like Gecko) Version/18.5 Safari/605.1.15",
                (Some("Safari"), Some("macOS")),
            ),
            (
                "imkitchen-mobile/2.0.0 (Android 15)",
                (Some("imkitchen"), Some("Android")),
            ),
            (
                "imkitchen-mobile/2.0.0 (iOS 18.5)",
                (Some("imkitchen"), Some("iOS")),
            ),
            ("curl/8.14.1", (None, None)),
        ] {
            assert_eq!(device(Some(agent)), named, "{agent}");
        }
        assert_eq!(device(None), (None, None));
    }
}
