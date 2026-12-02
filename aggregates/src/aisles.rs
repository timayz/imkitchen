//! The aisles: the groups a user sorts their groceries into, those of the
//! store they shop at, in the order they walk it. Like everything of a
//! user, they are theirs alone.
//!
//! What a user says of their aisles lasts across lists: an item put in an
//! aisle is there on every list that calls for it, whatever the amount.
//! That is what sets it apart from what they say of the groceries of one
//! list ([`crate::groceries`]), which holds for the amount the list then
//! called for, and why it has a stream of its own.

/// The aisles of one user, under the id of the user. A user who made none
/// has no stream.
///
/// An aisle is named by `aisle_id`, which the api makes. What is put in
/// one is named by `name`: the name of the item as it is compared
/// (`crate::groceries::items::Item::placed_as`), whatever it is counted in,
/// so flour by weight and flour by the cup are in the same aisle.
#[evento::aggregate(name = "imkitchen/Aisles")]
pub enum Aisles {
    /// A new aisle, after those there are.
    Made { aisle_id: String, name: String },
    /// The aisle goes by another name.
    Renamed { aisle_id: String, name: String },
    /// The aisle is no more: what was in it is in no aisle.
    Removed { aisle_id: String },
    /// The aisles in the order the user walks them. One that is not named
    /// comes after those that are, where it was among the others.
    Ordered { aisle_ids: Vec<String> },
    /// What goes by `name` is in the aisle, and in no other.
    Placed { name: String, aisle_id: String },
    /// What goes by `name` is in no aisle.
    TakenOut { name: String },
    /// Gone for good, with the account of their user: there is no aisle,
    /// and none is made.
    Deleted,
}
