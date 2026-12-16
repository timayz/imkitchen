//! Which rows of a read model are as their streams leave them.
//!
//! A row of `recipes` or of `plats` is written by a subscription, a moment
//! after the events it folds: read alone, it may be behind a command that
//! was just answered. What the subscription has not folded yet is what
//! comes after its cursor, and that is one read of the store, however many
//! rows are asked for. So many rows are read as their streams leave them
//! in a number of reads that does not grow with them: the cursor, the
//! events after it, the rows; and the stream of each aggregate one of
//! those events is of, a recipe written within the moment.
//!
//! The events are read before the rows: an event that is not among them
//! was folded by then, and is in the row read after.

use std::collections::HashSet;
use std::sync::Arc;

use evento::cursor::Args;
use evento::{Aggregate, EventFilter, Executor, TenantFilter};

/// How many events after the cursor are looked at. A subscription further
/// behind than that is catching up, over a store it was just started on:
/// none of its rows is counted on.
const TAIL: u16 = 300;

/// The aggregates whose rows are behind their streams.
pub struct Behind(Option<HashSet<String>>);

impl Behind {
    /// Whether the row of `id` may be behind its stream: the aggregate is
    /// then read from the stream itself.
    pub fn is(&self, id: &str) -> bool {
        self.0.as_ref().is_none_or(|ids| ids.contains(id))
    }

    /// The aggregates known to be behind, in no order: none when the
    /// subscription is catching up, and which are is not known.
    pub fn known(&self) -> impl Iterator<Item = &str> {
        self.0.iter().flatten().map(String::as_str)
    }
}

/// The aggregates `A` whose rows, kept by the subscription `key`, are
/// behind their streams as `executor` reads them: those with an event the
/// subscription has not said it folded. Ask before reading the rows.
pub async fn behind<A: Aggregate, E: Executor>(executor: &E, key: &str) -> anyhow::Result<Behind> {
    let cursor = executor.get_subscriber_cursor(key.to_owned()).await?;
    let filters: Arc<[EventFilter]> = Arc::new([EventFilter::by_type::<A>()]);
    let after = executor
        .read(
            Some(filters),
            None,
            TenantFilter::All,
            Args::forward(TAIL, cursor),
            None,
        )
        .await?;
    if after.page_info.has_next_page {
        return Ok(Behind(None));
    }
    let ids = after.edges.into_iter().map(|edge| edge.node.aggregate_id);
    Ok(Behind(Some(ids.collect())))
}
