//! The settings: what a user says of how their list is generated and of the
//! language they read. Like everything of a user, they are theirs alone.

/// The settings of one user, under the id of the user. A stream that says
/// nothing of a setting leaves it as it is by default.
#[evento::aggregate(name = "imkitchen/Settings")]
pub enum Settings {
    /// How the user's list is generated, as a whole.
    ListChanged {
        /// How many people the list is cooked for.
        servings: u32,
        /// How many meals a generated list holds.
        meals: u32,
    },
    /// The language the user reads, as its tag (`en`, `fr`); `None` for
    /// the one of the device they are on.
    LanguageChanged { language: Option<String> },
    /// Gone for good, with the account of their user: they say nothing,
    /// and nothing more is set.
    Deleted,
}

/// How many people the list of a user who said nothing is cooked for.
pub const DEFAULT_SERVINGS: u32 = 4;

/// How many meals the generated list of a user who said nothing holds.
pub const DEFAULT_MEALS: u32 = 7;
