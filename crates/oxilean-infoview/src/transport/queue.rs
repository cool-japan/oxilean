//! The queue of one client: the messages the hub has for it and its writer (or the in-process
//! client) has not taken yet.
//!
//! The queue is bounded, so a client that stops reading (a suspended `oxilean-tui`, a stalled
//! socket) cannot make the server's memory grow:
//!
//! - **Latest only** for the messages the hub replays (`cursor`, `snapshot`, `diagnostics`): a
//!   new one replaces the queued one of the same type, which nobody has seen yet and which the
//!   new one supersedes. A slow client so holds at most one of each, and gets the latest.
//! - **A limit** for every other message (`connected`, `error`, `file_focused`,
//!   `file_closed`): when [`CLIENT_QUEUE_LIMIT`] messages wait already, the queue is cleared and
//!   closed and the client is disconnected (its writer ends and closes the connection). A
//!   reconnecting client gets the latest state by `ready`.
//!
//! A closed queue takes nothing more; its reader still gets what is queued, then the end.

use crate::protocol::ServerMessage;
use std::collections::VecDeque;
use std::sync::mpsc::{RecvTimeoutError, TryRecvError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The most messages a client's queue holds. Cursors, snapshots and diagnostics replace their
/// queued predecessor, so they take at most three places; the rest is for the messages that
/// are not replaced. A client with this many unread messages is disconnected.
pub const CLIENT_QUEUE_LIMIT: usize = 64;

/// What a push did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pushed {
    /// The message waits in the queue (possibly in place of the older one of its type).
    Queued,
    /// The queue was full: it was cleared and closed, the client is to be dropped.
    Overflow,
    /// The queue was closed before.
    Closed,
}

/// The length of a queue now and the most it held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QueueStats {
    /// Messages waiting now.
    pub len: usize,
    /// The most messages that waited at once.
    pub peak: usize,
    /// Messages replaced by a newer one of their type before they were taken.
    pub replaced: usize,
}

struct State {
    items: VecDeque<Arc<ServerMessage>>,
    closed: bool,
    stats: QueueStats,
}

/// A client's queue (shared by the hub and the client's reader side).
pub struct ClientQueue {
    state: Mutex<State>,
    ready: Condvar,
    /// The planted fault `UnboundedQueue`: neither replacement nor limit.
    unbounded: bool,
}

/// Whether `message` is replaced by a later one of its type (the hub replays only the last of
/// these).
fn latest_only(message: &ServerMessage) -> bool {
    matches!(
        message,
        ServerMessage::Cursor { .. }
            | ServerMessage::Snapshot(_)
            | ServerMessage::Diagnostics { .. }
    )
}

fn same_type(a: &ServerMessage, b: &ServerMessage) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

impl ClientQueue {
    /// An empty, open queue (`unbounded`: the planted fault of the transport gate).
    pub fn new(unbounded: bool) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                items: VecDeque::new(),
                closed: false,
                stats: QueueStats::default(),
            }),
            ready: Condvar::new(),
            unbounded,
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // A thread that panicked while holding the lock leaves plain data behind: go on.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Puts `message` on the queue by the rules of the module documentation.
    pub fn push(&self, message: Arc<ServerMessage>) -> Pushed {
        let mut st = self.lock();
        if st.closed {
            return Pushed::Closed;
        }
        if !self.unbounded {
            if latest_only(&message) {
                let before = st.items.len();
                st.items.retain(|m| !same_type(m, &message));
                st.stats.replaced += before - st.items.len();
            }
            if st.items.len() >= CLIENT_QUEUE_LIMIT {
                st.items.clear();
                st.closed = true;
                st.stats.len = 0;
                drop(st);
                self.ready.notify_all();
                return Pushed::Overflow;
            }
        }
        st.items.push_back(message);
        st.stats.len = st.items.len();
        st.stats.peak = st.stats.peak.max(st.stats.len);
        drop(st);
        self.ready.notify_one();
        Pushed::Queued
    }

    /// Closes the queue: nothing more is taken; the reader gets what is queued, then the end.
    pub fn close(&self) {
        self.lock().closed = true;
        self.ready.notify_all();
    }

    /// Whether the queue is closed.
    pub fn is_closed(&self) -> bool {
        self.lock().closed
    }

    /// The length now, the peak and the replacements.
    pub fn stats(&self) -> QueueStats {
        self.lock().stats
    }

    fn take(st: &mut State) -> Option<Arc<ServerMessage>> {
        let m = st.items.pop_front();
        st.stats.len = st.items.len();
        m
    }

    /// The next message, waiting for one; `None` once the queue is closed and empty.
    pub fn pop(&self) -> Option<Arc<ServerMessage>> {
        let mut st = self.lock();
        loop {
            if let Some(m) = Self::take(&mut st) {
                return Some(m);
            }
            if st.closed {
                return None;
            }
            st = self.ready.wait(st).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// The next message, waiting at most `timeout`: `Ok(Some)`, `Ok(None)` once the queue is
    /// closed and empty, `Err(RecvTimeoutError::Timeout)` when the time ran out.
    pub fn pop_timeout(
        &self,
        timeout: Duration,
    ) -> Result<Option<Arc<ServerMessage>>, RecvTimeoutError> {
        let deadline = Instant::now() + timeout;
        let mut st = self.lock();
        loop {
            if let Some(m) = Self::take(&mut st) {
                return Ok(Some(m));
            }
            if st.closed {
                return Ok(None);
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(RecvTimeoutError::Timeout);
            }
            st = self
                .ready
                .wait_timeout(st, deadline - now)
                .map(|(g, _)| g)
                .unwrap_or_else(|e| e.into_inner().0);
        }
    }

    /// The next message if one waits: `Ok(Some)`, `Ok(None)` once the queue is closed and
    /// empty, `Err(TryRecvError::Empty)` when it is open and empty.
    pub fn try_pop(&self) -> Result<Option<Arc<ServerMessage>>, TryRecvError> {
        let mut st = self.lock();
        match Self::take(&mut st) {
            Some(m) => Ok(Some(m)),
            None if st.closed => Ok(None),
            None => Err(TryRecvError::Empty),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(i: usize) -> Arc<ServerMessage> {
        Arc::new(ServerMessage::Error {
            message: format!("e{i}"),
        })
    }

    fn cursor(line: u32) -> Arc<ServerMessage> {
        Arc::new(ServerMessage::Cursor {
            uri: "file:///a.lean".to_string(),
            position: crate::protocol::Position {
                line,
                character: 0,
                byte: Some(0),
            },
            source: crate::protocol::CursorSource::Editor,
        })
    }

    #[test]
    fn cursors_replace_their_predecessor() {
        let q = ClientQueue::new(false);
        for line in 0..1000 {
            assert_eq!(q.push(cursor(line)), Pushed::Queued);
        }
        let s = q.stats();
        assert_eq!((s.len, s.peak, s.replaced), (1, 1, 999));
        match q.try_pop() {
            Ok(Some(m)) => assert_eq!(*m, *cursor(999)),
            _ => panic!("the latest cursor waits"),
        }
    }

    #[test]
    fn other_messages_overflow_and_close() {
        let q = ClientQueue::new(false);
        for i in 0..CLIENT_QUEUE_LIMIT {
            assert_eq!(q.push(error(i)), Pushed::Queued);
        }
        assert_eq!(q.push(error(0)), Pushed::Overflow);
        assert!(q.is_closed());
        assert_eq!(q.try_pop(), Ok(None));
        assert_eq!(q.push(error(1)), Pushed::Closed);
    }

    #[test]
    fn planted_fault_unbounded_grows() {
        let q = ClientQueue::new(true);
        for line in 0..1000 {
            q.push(cursor(line));
        }
        assert_eq!(q.stats().len, 1000);
    }

    #[test]
    fn a_closed_queue_drains_then_ends() {
        let q = ClientQueue::new(false);
        q.push(error(1));
        q.close();
        assert!(q.pop().is_some());
        assert_eq!(q.pop(), None);
        assert_eq!(q.pop_timeout(Duration::from_millis(1)), Ok(None));
    }
}
