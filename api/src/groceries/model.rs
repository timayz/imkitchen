//! The write side of a user's groceries: what its stream says of them, and
//! the commands of the user.
//!
//! The stream is under the id of the user, and starts with the first item
//! they check or adjust. It holds what the user says of the items, not the
//! items: those are worked out from the list (`super::items`).
//!
//! Every check is an event, so a stream fills: past [`STREAM_FULL`] events
//! what the user says goes to the next one ([`stream_id`]), whose first
//! event says again what the full one left ([`Continued`]). The groceries
//! are what the last stream that was started says ([`standing`]).
//!
//! An item is of an amount for each unit its recipes write, and what is
//! said of it is said of each ([`Mark`], by the id of the amount): of how
//! much the list called for in that unit, kept with it ([`Mark::needed`]).
//! It holds while the list calls for that much, and is nothing once it
//! calls for another. So nothing has to follow the list to keep the
//! groceries right, and a list change that leaves an item as it was leaves
//! what was said of it. An item is in the basket when each of its amounts
//! is: one the list calls for more of, or in another unit too, is to buy
//! again.
//!
//! The state folds every event of the stream (`strict()`), so the version
//! it holds, which a write goes out at, is never stale. It is snapshotted
//! in the node's store: a load reads the snapshot and the events written
//! after it, not the stream from its first check. The snapshot is the state
//! as bitcode lays it out: a change to [`GroceriesState`] or to [`Mark`]
//! comes with a `.revision()` on [`projection`], which has the snapshots
//! taken before it folded again.
//!
//! The groceries of a user whose account was deleted are deleted with it
//! ([`delete`]), on every stream of theirs: nothing is said of any item,
//! and nothing more is.

use std::collections::HashMap;

use axum::http::StatusCode;
use evento::metadata::Event;
use evento::{Executor, Projection, ProjectionAggregate, WriteBuilder, WriteError};
use imkitchen_aggregates::groceries::{
    self, Adjusted, Checked, Continued, Deleted, Groceries, STREAM_FULL, Unchecked, stream_id,
};

use super::items::{Amount, Item, same_amount};
use crate::error::{ApiError, ApiResult, SIGNED_OUT};

/// How many times a write that lost to another on the same groceries is
/// made again, over the groceries as the other left them.
const WRITE_ATTEMPTS: u32 = 3;

/// How many streams the groceries of one user may fill: past them, nothing
/// more is taken of what they say.
const STREAMS_MAX: u32 = 16;

/// What a user said of one amount of an item.
#[derive(Debug, Clone, Copy, Default, PartialEq, bitcode::Encode, bitcode::Decode)]
pub struct Mark {
    /// How much the list called for when it was said.
    pub needed: Option<f64>,
    /// In the basket.
    pub checked: bool,
    /// How much the user buys, when it is not what the list calls for.
    pub quantity: Option<f64>,
}

/// The groceries of a user as one of their streams leaves them.
#[evento::projection(
    id = id,
    name = "imkitchen/GroceriesState",
    bitcode::Encode,
    bitcode::Decode
)]
#[derive(Debug, PartialEq)]
pub struct GroceriesState {
    /// The id of the stream: the user's, or the one of a later stream of
    /// theirs.
    pub id: String,
    /// What was said of each amount of an item, by its id. One nothing is
    /// said of any more is not there.
    pub marks: HashMap<String, Mark>,
    /// The account of the user was deleted, and their groceries with it.
    pub deleted: bool,
}

impl GroceriesState {
    /// What the user said of `amount` as the list now calls for it:
    /// nothing when it was said of another quantity.
    pub fn mark(&self, amount: &Amount) -> Mark {
        self.marks
            .get(&amount.id)
            .filter(|mark| same_amount(mark.needed, amount.quantity))
            .copied()
            .unwrap_or_default()
    }

    /// Whether `item` is in the basket as the list now calls for it: each
    /// of its amounts is.
    pub fn checked(&self, item: &Item) -> bool {
        item.amounts.iter().all(|amount| self.mark(amount).checked)
    }

    /// Writes that `item` is in the basket (`checked`) or back among what
    /// is to buy, an event for each of its amounts that is not as said:
    /// answers whether anything was written, nothing for an item that
    /// already is as said.
    fn say(&self, write: &mut WriteBuilder, item: &Item, checked: bool) -> bool {
        if self.checked(item) == checked {
            return false;
        }
        for amount in &item.amounts {
            if self.mark(amount).checked == checked {
                continue;
            }
            if checked {
                write.event(&Checked {
                    item_id: amount.id.to_owned(),
                    needed: amount.quantity,
                });
            } else {
                write.event(&Unchecked {
                    item_id: amount.id.to_owned(),
                });
            }
        }
        true
    }

    /// The mark of `item_id` to say something of at `needed`: the one it
    /// has when it was said of that much, a fresh one otherwise.
    fn mark_at(&mut self, item_id: &str, needed: Option<f64>) -> &mut Mark {
        let mark = self.marks.entry(item_id.to_owned()).or_default();
        if !same_amount(mark.needed, needed) {
            *mark = Mark {
                needed,
                ..Mark::default()
            };
        }
        mark
    }

    /// Forgets the mark of `item_id` when it says nothing any more.
    fn settle(&mut self, item_id: &str) {
        let said = |mark: &Mark| mark.checked || mark.quantity.is_some();
        if !self.marks.get(item_id).is_some_and(said) {
            self.marks.remove(item_id);
        }
    }

    /// What is said of every item, for the next stream to start with, by
    /// item.
    fn carried(&self) -> Vec<groceries::Mark> {
        let mut marks: Vec<groceries::Mark> = self
            .marks
            .iter()
            .map(|(item_id, mark)| groceries::Mark {
                item_id: item_id.to_owned(),
                needed: mark.needed,
                checked: mark.checked,
                quantity: mark.quantity,
            })
            .collect();
        marks.sort_by(|a, b| a.item_id.cmp(&b.item_id));
        marks
    }
}

fn projection<E: Executor>() -> Projection<E, GroceriesState> {
    Projection::new::<Groceries>()
        .handler(on_checked())
        .handler(on_unchecked())
        .handler(on_adjusted())
        .handler(on_continued())
        .handler(on_deleted())
        .revision(1)
        .strict()
}

#[evento::handler]
async fn on_checked(event: Event<Checked>, groceries: &mut GroceriesState) -> anyhow::Result<()> {
    groceries.id = event.aggregate_id.to_owned();
    groceries
        .mark_at(&event.data.item_id, event.data.needed)
        .checked = true;
    Ok(())
}

#[evento::handler]
async fn on_unchecked(
    event: Event<Unchecked>,
    groceries: &mut GroceriesState,
) -> anyhow::Result<()> {
    if let Some(mark) = groceries.marks.get_mut(&event.data.item_id) {
        mark.checked = false;
    }
    groceries.settle(&event.data.item_id);
    Ok(())
}

#[evento::handler]
async fn on_adjusted(event: Event<Adjusted>, groceries: &mut GroceriesState) -> anyhow::Result<()> {
    groceries.id = event.aggregate_id.to_owned();
    groceries
        .mark_at(&event.data.item_id, event.data.needed)
        .quantity = event.data.quantity;
    groceries.settle(&event.data.item_id);
    Ok(())
}

#[evento::handler]
async fn on_continued(
    event: Event<Continued>,
    groceries: &mut GroceriesState,
) -> anyhow::Result<()> {
    groceries.id = event.aggregate_id.to_owned();
    groceries.marks = event
        .data
        .marks
        .iter()
        .map(|mark| {
            let said = Mark {
                needed: mark.needed,
                checked: mark.checked,
                quantity: mark.quantity,
            };
            (mark.item_id.to_owned(), said)
        })
        .collect();
    Ok(())
}

#[evento::handler]
async fn on_deleted(event: Event<Deleted>, groceries: &mut GroceriesState) -> anyhow::Result<()> {
    groceries.id = event.aggregate_id.to_owned();
    groceries.marks.clear();
    groceries.deleted = true;
    Ok(())
}

/// Where the next thing a user says of their groceries is written.
struct Next {
    stream_id: String,
    /// The version of the stream, 0 for one not started.
    version: u16,
    /// The stream is not started and comes after a full one: it starts
    /// with what that one left.
    continues: bool,
}

/// The groceries of a user as their streams leave them, and where to write
/// what they say next: nowhere once every stream they may fill is full, or
/// once they are deleted.
struct Standing {
    said: GroceriesState,
    next: Option<Next>,
}

/// The groceries of `user_id` as the last of their streams that was started
/// leaves them, nothing said of any item for a user who never said
/// anything. A full stream is read from its snapshot, and its events are
/// not: nothing is written after them.
async fn standing<E: Executor>(executor: &E, user_id: &str) -> anyhow::Result<Standing> {
    let mut said = GroceriesState::default();
    for nth in 0..STREAMS_MAX {
        let stream_id = stream_id(user_id, nth);
        let Some(state) = projection().load(&stream_id).execute(executor).await? else {
            let next = Next {
                stream_id,
                version: 0,
                continues: nth > 0,
            };
            return Ok(Standing {
                said,
                next: Some(next),
            });
        };
        let version = state.aggregate_version()?;
        said = state;
        if said.deleted {
            break;
        }
        if version < STREAM_FULL {
            let next = Next {
                stream_id,
                version,
                continues: false,
            };
            return Ok(Standing {
                said,
                next: Some(next),
            });
        }
    }
    Ok(Standing { said, next: None })
}

/// The groceries of `user_id` as their streams leave them: nothing said of
/// any item for a user who never said anything.
pub async fn load<E: Executor>(executor: &E, user_id: &str) -> anyhow::Result<GroceriesState> {
    Ok(standing(executor, user_id).await?.said)
}

/// Puts `item` of the groceries of `user_id` in the basket, or back among
/// what is to buy; as it already is writes nothing.
pub async fn check<E: Executor>(
    executor: &E,
    user_id: &str,
    item: &Item,
    checked: bool,
) -> ApiResult<()> {
    write(executor, user_id, |groceries, write| {
        groceries.say(write, item, checked)
    })
    .await
}

/// Puts each item of `said` of the groceries of `user_id` in the basket
/// (`true`) or back among what is to buy, in one write; those that already
/// are as said are not written, and nothing is when they all are. An item
/// is in `said` once.
pub async fn check_all<E: Executor>(
    executor: &E,
    user_id: &str,
    said: &[(Item, bool)],
) -> ApiResult<()> {
    write(executor, user_id, |groceries, write| {
        let mut written = false;
        for (item, checked) in said {
            written |= groceries.say(write, item, *checked);
        }
        written
    })
    .await
}

/// Has `user_id` buy `quantity` in place of `amount` of an item, `None`
/// for what the list calls for; the same as it stands writes nothing.
pub async fn adjust<E: Executor>(
    executor: &E,
    user_id: &str,
    amount: &Amount,
    quantity: Option<f64>,
) -> ApiResult<()> {
    write(executor, user_id, |groceries, write| {
        if groceries.mark(amount).quantity == quantity {
            return false;
        }
        write.event(&Adjusted {
            item_id: amount.id.to_owned(),
            needed: amount.quantity,
            quantity,
        });
        true
    })
    .await
}

/// Appends what `change` adds to the groceries of `user_id`, at the
/// version they were loaded at, 0 for a user who never said anything;
/// `change` answers `false` when there is nothing to write. A write
/// another one got ahead of is made again over the groceries as they now
/// stand. What comes after a full stream starts the next one, with what
/// the full one left before it.
async fn write<E: Executor>(
    executor: &E,
    user_id: &str,
    change: impl Fn(&GroceriesState, &mut WriteBuilder) -> bool,
) -> ApiResult<()> {
    for _ in 0..WRITE_ATTEMPTS {
        let Standing { said, next } = standing(executor, user_id).await?;
        if said.deleted {
            return Err(ApiError::refused(StatusCode::UNAUTHORIZED, SIGNED_OUT));
        }
        let Some(next) = next else {
            break;
        };
        let mut write = evento::append(&next.stream_id);
        write.original_version(next.version);
        if next.continues {
            write.event(&Continued {
                marks: said.carried(),
            });
        }
        if !change(&said, &mut write) {
            return Ok(());
        }
        match write.commit(executor).await {
            Ok(_) => return Ok(()),
            Err(WriteError::InvalidOriginalVersion) => continue,
            Err(err) => return Err(err.into()),
        }
    }
    Err(ApiError::refused(
        StatusCode::SERVICE_UNAVAILABLE,
        timada_core::WRITE_NOT_TAKEN,
    ))
}

/// Deletes the groceries of `user_id`, whose account was deleted: on every
/// stream of theirs that was started, for those who follow each, and on
/// the first for a user who never said anything too, so that nothing is
/// said afterwards. A stream deleted already is written nothing.
pub async fn delete<E: Executor>(executor: &E, user_id: &str) -> anyhow::Result<()> {
    for nth in 0..STREAMS_MAX {
        let stream_id = stream_id(user_id, nth);
        if !delete_stream(executor, &stream_id, nth == 0).await? {
            break;
        }
    }
    Ok(())
}

/// Deletes the stream `stream_id` of someone's groceries, one that was not
/// started when `unstarted` says so alone. Answers whether the stream was
/// started: whether another may come after it.
async fn delete_stream<E: Executor>(
    executor: &E,
    stream_id: &str,
    unstarted: bool,
) -> anyhow::Result<bool> {
    for _ in 0..WRITE_ATTEMPTS {
        let state = projection().load(stream_id).execute(executor).await?;
        let started = state.is_some();
        let state = state.unwrap_or_default();
        if state.deleted || !(started || unstarted) {
            return Ok(started);
        }
        let mut write = evento::append(stream_id);
        write.original_version(state.aggregate_version()?);
        write.event(&Deleted);
        match write.commit(executor).await {
            Ok(_) => return Ok(started),
            Err(WriteError::InvalidOriginalVersion) => continue,
            Err(err) => return Err(err.into()),
        }
    }
    anyhow::bail!("the groceries {stream_id} kept being written by others")
}
