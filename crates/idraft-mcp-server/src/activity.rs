//! What agents did recently and which agents are around.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;

/// How many calls the activity feed keeps.
pub const FEED_LEN: usize = 200;
/// An agent counts as connected if it sent a request this recently.
pub const PRESENCE_WINDOW: Duration = Duration::from_secs(120);

/// One agent call, as shown in the agent panel.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ActivityEntry {
    /// Milliseconds since the Unix epoch.
    pub at_ms: u64,
    pub client: String,
    pub tool: String,
    pub params: Value,
    pub ok: bool,
    pub error_code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClientPresence {
    pub client: String,
    pub last_seen_ms: u64,
    pub connected: bool,
}

#[derive(Debug, Clone, Copy)]
struct Seen {
    wall: SystemTime,
    mono: Instant,
}

#[derive(Debug, Default)]
struct State {
    feed: VecDeque<ActivityEntry>,
    seen: BTreeMap<String, Seen>,
}

/// Agent activity feed plus last-seen times per client.
#[derive(Debug, Default)]
pub struct Activity {
    state: Mutex<State>,
}

pub(crate) fn epoch_ms(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Activity {
    /// Stamps `entry` with `wall`, stores it and returns the stamped copy.
    pub(crate) fn record(
        &self,
        mut entry: ActivityEntry,
        wall: SystemTime,
        mono: Instant,
    ) -> ActivityEntry {
        entry.at_ms = epoch_ms(wall);
        let mut s = self.state.lock().expect("activity lock poisoned");
        s.seen.insert(entry.client.clone(), Seen { wall, mono });
        if s.feed.len() == FEED_LEN {
            s.feed.pop_front();
        }
        s.feed.push_back(entry.clone());
        entry
    }

    /// The last [`FEED_LEN`] agent calls, oldest first.
    pub fn recent(&self) -> Vec<ActivityEntry> {
        let s = self.state.lock().expect("activity lock poisoned");
        s.feed.iter().cloned().collect()
    }

    /// Every client seen since start, with whether it is connected at `now`.
    pub fn clients(&self, now: SystemTime) -> Vec<ClientPresence> {
        let s = self.state.lock().expect("activity lock poisoned");
        s.seen
            .iter()
            .map(|(client, seen)| ClientPresence {
                client: client.clone(),
                last_seen_ms: epoch_ms(seen.wall),
                connected: now
                    .duration_since(seen.wall)
                    .map_or(true, |d| d < PRESENCE_WINDOW),
            })
            .collect()
    }

    /// When `client` last sent a request (monotonic clock).
    pub(crate) fn last_seen(&self, client: &str) -> Option<Instant> {
        let s = self.state.lock().expect("activity lock poisoned");
        s.seen.get(client).map(|seen| seen.mono)
    }
}
