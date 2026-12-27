//! The count a window repeats (issue #457).
//!
//! A reader scrolling asks for window after window of one query; only `offset`
//! changes, and with it nothing about how many rows match. The database would
//! count them again each time — 168 ms of a 181 ms window on ten million rows.
//! The server remembers the count per source and per query without its paging
//! and sorting, and tells the connector, which then skips its second statement.
//!
//! What drops an entry: [`Server::notify_changed`](crate::Server::notify_changed)
//! for that source, and its age — the server cannot know when a database
//! changes behind its back, so an entry lives `ttl` and no longer. A `ttl` of
//! zero switches the cache off. Only a count that was counted is stored: a hit
//! does not renew the age, and a count taken before a change is not put back
//! after it.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use opengrid_query::ValidatedQuery;

/// How many counts are kept at most; the oldest goes first.
const ENTRIES: usize = 256;

pub(crate) struct CountCache {
    ttl: Duration,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    entries: HashMap<(String, String), (u64, Instant)>,
    /// How often each source changed: a count belongs to the change it was
    /// taken after.
    changes: HashMap<String, u64>,
}

impl CountCache {
    pub(crate) fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            state: Mutex::default(),
        }
    }

    /// What the count depends on: the filter (the row filter of the token is
    /// part of it), the grouping and the aggregates. Not the sort, the page or
    /// the columns selected. A tree's count is its own business: no key.
    fn key(query: &ValidatedQuery) -> Option<String> {
        if query.tree.is_some() {
            return None;
        }
        Some(format!(
            "{:?}|{:?}|{:?}",
            query.filter, query.group, query.aggregate
        ))
    }

    pub(crate) fn get(&self, source: &str, query: &ValidatedQuery) -> Option<u64> {
        if self.ttl.is_zero() {
            return None;
        }
        let key = (source.to_owned(), Self::key(query)?);
        let state = self.state.lock().ok()?;
        let (count, stored) = state.entries.get(&key)?;
        (stored.elapsed() < self.ttl).then_some(*count)
    }

    /// How often `source` changed so far: asked before counting, given to
    /// [`put`](Self::put) with the count.
    pub(crate) fn changes(&self, source: &str) -> u64 {
        self.state
            .lock()
            .ok()
            .and_then(|state| state.changes.get(source).copied())
            .unwrap_or_default()
    }

    /// Stores a count taken when `source` had changed `changes` times; one
    /// that a change has overtaken is dropped.
    pub(crate) fn put(&self, source: &str, query: &ValidatedQuery, count: u64, changes: u64) {
        if self.ttl.is_zero() {
            return;
        }
        let Some(key) = Self::key(query) else { return };
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if state.changes.get(source).copied().unwrap_or_default() != changes {
            return;
        }
        let entries = &mut state.entries;
        let ttl = self.ttl;
        if entries.len() >= ENTRIES {
            entries.retain(|_, (_, stored)| stored.elapsed() < ttl);
        }
        if entries.len() >= ENTRIES {
            let oldest = entries
                .iter()
                .min_by_key(|(_, (_, stored))| *stored)
                .map(|(key, _)| key.clone());
            if let Some(oldest) = oldest {
                entries.remove(&oldest);
            }
        }
        entries.insert((source.to_owned(), key), (count, Instant::now()));
    }

    /// The source changed: its counts are not to be trusted any more.
    pub(crate) fn forget(&self, source: &str) {
        if let Ok(mut state) = self.state.lock() {
            state.entries.retain(|(name, _), _| name != source);
            *state.changes.entry(source.to_owned()).or_default() += 1;
        }
    }
}
