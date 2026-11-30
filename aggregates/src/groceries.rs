//! The groceries: what a user has to buy to cook their list. What there is
//! to buy is no event: it is worked out from the list and its recipes as
//! they stand ([`items`]). The events are what the user says of it, item by
//! item.

pub mod items;

use bitcode::{Decode, Encode};

/// How many events a stream takes before what its user says goes to the
/// next one ([`stream_id`]): a stream holds 65 535 versions, and nobody
/// reads one that long at every tap.
pub const STREAM_FULL: u16 = 30_000;

/// What sets a user's id apart from which of their streams it is, in the id
/// of one that is not their first.
const NTH: char = ':';

/// The `nth` stream of the groceries of `user_id`: the id of the user, then
/// one stream after another as they fill, each starting with what the one
/// before it left ([`Continued`]).
pub fn stream_id(user_id: &str, nth: u32) -> String {
    match nth {
        0 => user_id.to_owned(),
        nth => format!("{user_id}{NTH}{nth}"),
    }
}

/// The id of the user the groceries of the stream `stream_id` are.
pub fn owner_of(stream_id: &str) -> &str {
    match stream_id.split_once(NTH) {
        Some((user_id, _)) => user_id,
        None => stream_id,
    }
}

/// What one user says of their groceries, under the id of the user
/// ([`stream_id`]). A user who never said anything has no stream.
///
/// An item is named by `item_id`, which says what it is of and in what
/// unit, whatever the list. What is said of it is said of the amount the
/// list then called for (`needed`, `None` when its recipes give none), and
/// holds for as long as the list calls for that much.
#[evento::aggregate(name = "imkitchen/Groceries")]
pub enum Groceries {
    /// The item is in the basket.
    Checked {
        item_id: String,
        needed: Option<f64>,
    },
    /// The item is to buy again.
    Unchecked { item_id: String },
    /// The user buys `quantity` of the item rather than what the list
    /// calls for; `None` for what the list calls for again.
    Adjusted {
        item_id: String,
        needed: Option<f64>,
        quantity: Option<f64>,
    },
    /// The stream before this one is full: what it left said of the items,
    /// said again as the first event of this one.
    Continued { marks: Vec<Mark> },
    /// Gone for good, with the account of its user: nothing is said of any
    /// item, and nothing more is. Written on every stream of theirs.
    Deleted,
}

/// What a user says of one item. Persisted in events: its fields are
/// frozen as the variants are.
#[derive(Debug, Clone, PartialEq, Default, Encode, Decode)]
pub struct Mark {
    pub item_id: String,
    /// How much the list called for when it was said.
    pub needed: Option<f64>,
    /// In the basket.
    pub checked: bool,
    /// How much the user buys, when it is not what the list calls for.
    pub quantity: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_says_whose_groceries_it_holds() {
        assert_eq!(stream_id("u1", 0), "u1");
        assert_eq!(stream_id("u1", 2), "u1:2");
        assert_eq!(owner_of("u1"), "u1");
        assert_eq!(owner_of(&stream_id("u1", 2)), "u1");
    }
}
