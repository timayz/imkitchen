//! Several aggregates loaded together rather than one after the other: what
//! a command or a subscription that looks at many of them waits for is the
//! slowest of the loads, not their sum.

use std::collections::HashSet;

use futures_util::future::{BoxFuture, try_join_all};

/// How many loads are out at once: more would be a burst of rounds of the
/// cluster for one request.
const AT_ONCE: usize = 16;

/// `ids`, each once, in the order they first come: what is read of several
/// meals that may name the same recipe.
pub fn distinct(ids: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let ids = ids.iter().filter(|id| seen.insert(*id));
    ids.cloned().collect()
}

/// What each of `loads` answers, in their order. They are handed over as
/// they are, not started: they run [`AT_ONCE`] at a time, one batch after
/// the other.
pub async fn all<T>(loads: Vec<BoxFuture<'_, anyhow::Result<T>>>) -> anyhow::Result<Vec<T>> {
    let mut answers = Vec::with_capacity(loads.len());
    let mut loads = loads.into_iter().peekable();
    while loads.peek().is_some() {
        let batch: Vec<_> = loads.by_ref().take(AT_ONCE).collect();
        answers.extend(try_join_all(batch).await?);
    }
    Ok(answers)
}
