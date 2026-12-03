//! How a list is searched: the api, admin and app each keep rows of their
//! own, and all search them the same way.
//!
//! A searched table has a `search` column, what its rows are found by
//! without case or accents ([`key`]), under Turso's full-text index cut in
//! runs of three characters; where each row has an owner, the index holds
//! `owner_id` too, and a search asks for its owner's rows:
//!
//! ```sql
//! CREATE INDEX recipes_fts ON recipes
//!     USING fts(owner_id, search) WITH (tokenizer = 'ngram', min_gram = 3, max_gram = 3);
//! ```
//!
//! What was typed is found anywhere in a word, as a `LIKE` found it. The
//! index answers from three characters on; a shorter search reads the
//! column with `LIKE` ([`Search`] says which).

use timada_core::db::{fts_query, search_key};
use timada_core::like_contains;

/// What `text` is found by: lowercased and without accents, and without
/// the characters a phrase for the index cannot hold.
pub fn key(text: &str) -> String {
    search_key(text).chars().filter(|c| !unsaid(*c)).collect()
}

/// A character a phrase for the index cannot hold: what ends it.
fn unsaid(c: char) -> bool {
    matches!(c, '"' | '\\')
}

/// What a list is searched by: the parameter of its statement
/// ([`Search::param`]) and the condition that reads it
/// ([`Search::condition`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Search {
    /// Nothing was searched for.
    None,
    /// A `LIKE` pattern, for a search too short for the index.
    Pattern(String),
    /// A phrase for an index over `search`.
    Phrase(String),
    /// A phrase for an index over `owner_id` and `search`, and the owner
    /// it is asked for.
    PhraseOf(String),
}

impl Search {
    /// `q` among every row of a table.
    pub fn everywhere(q: Option<&str>) -> Self {
        let Some(q) = q else { return Self::None };
        match fts_query(&key(q)) {
            Some(phrase) => Self::Phrase(phrase),
            None => Self::Pattern(like_contains(&key(q))),
        }
    }

    /// `q` among the rows of `owner_id`, in a table whose index holds the
    /// owner of each row: it answers with their rows and not with
    /// everyone's. The statement compares the owner all the same, which a
    /// short search counts on.
    pub fn of(owner_id: &str, q: Option<&str>) -> Self {
        match Self::everywhere(q) {
            Self::Phrase(phrase) => {
                let owner_id: String = owner_id.chars().filter(|c| !unsaid(*c)).collect();
                Self::PhraseOf(format!("+owner_id:\"{owner_id}\" +search:{phrase}"))
            }
            other => other,
        }
    }

    /// The value of the parameter [`Search::condition`] reads.
    pub fn param(&self) -> Option<&str> {
        match self {
            Self::None => None,
            Self::Pattern(text) | Self::Phrase(text) | Self::PhraseOf(text) => Some(text),
        }
    }

    /// Whether the full-text index answers: its statement then names no
    /// other index, and sorts the few rows found.
    pub fn is_phrase(&self) -> bool {
        matches!(self, Self::Phrase(_) | Self::PhraseOf(_))
    }

    /// The condition of a statement whose parameter `?place` is
    /// [`Search::param`], over the columns of its table.
    pub fn condition(&self, place: usize) -> String {
        match self {
            Self::None => format!("?{place} IS NULL"),
            Self::Pattern(_) => format!("search LIKE ?{place} ESCAPE '\\'"),
            Self::Phrase(_) => format!("fts_match(search, ?{place})"),
            Self::PhraseOf(_) => format!("fts_match(owner_id, search, ?{place})"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: &str = "01JD3N4P5R6S7T8V9W0X1Y2Z3A";

    #[test]
    fn a_key_is_folded_and_holds_what_a_phrase_can_say() {
        assert_eq!(key("Crème \"Brûlée\"\\"), "creme brulee");
        assert_eq!(key("Tarte\nPomme"), "tarte\npomme");
    }

    #[test]
    fn a_long_search_is_a_phrase_and_a_short_one_a_pattern() {
        assert_eq!(Search::everywhere(None), Search::None);
        assert_eq!(
            Search::everywhere(Some("Thé")),
            Search::Phrase("\"the\"".into())
        );
        assert_eq!(
            Search::everywhere(Some("\"é_")),
            Search::Pattern("%e\\_%".into())
        );
    }

    #[test]
    fn the_search_of_an_owner_asks_for_their_rows() {
        assert_eq!(
            Search::of(OWNER, Some("thé")),
            Search::PhraseOf(format!("+owner_id:\"{OWNER}\" +search:\"the\""))
        );
        // A short search reads the rows, which the statement narrows.
        assert_eq!(
            Search::of(OWNER, Some("7t")),
            Search::Pattern("%7t%".into())
        );
        assert_eq!(Search::of(OWNER, None), Search::None);
        // An id cannot end the phrase it is in.
        assert_eq!(
            Search::of("a\" b", Some("the")).param(),
            Some("+owner_id:\"a b\" +search:\"the\"")
        );
    }
}
