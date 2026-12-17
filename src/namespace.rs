//! The connections, channels and signed-in users of one app on this node.
//!
//! Every change to a channel, and the events describing it, happens under that channel's lock. That
//! is what guarantees a presence member list never disagrees with the join/leave events around it.

use crate::{
    conn::{Conn, Outbox, Pushed, flush_all},
    frame,
    metrics::AppMetrics,
};
use ahash::RandomState;
use bytes::Bytes;
use dashmap::DashMap;
use indexmap::IndexMap;
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{Value, value::RawValue};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
};

const USER_CHANNEL: &str = "#server-to-user-";

/// A presence member. `id` keeps its JSON type: `1` and `"1"` are different users on the wire.
#[derive(Clone, Debug)]
pub struct Member {
    pub id: Value,
    pub info: Option<Box<RawValue>>,
}

impl Member {
    pub fn key(&self) -> String {
        self.id.to_string()
    }
}

/// Distinct members keyed by [`Member::key`], in join order.
pub type Members = IndexMap<String, Member, RandomState>;

struct Subscriber {
    conn: Arc<Conn>,
    /// While a presence join waits for other nodes, events are held back here so that the client
    /// sees them after `subscription_succeeded`.
    held: Option<Mutex<Vec<Bytes>>>,
}

#[derive(Default)]
struct Channel {
    subscribers: HashMap<u64, Subscriber, RandomState>,
    members: IndexMap<String, (Member, usize), RandomState>,
}

impl Channel {
    /// Queue a frame for every subscriber. The order of messages is settled here, under the
    /// channel's lock, while writing them can wait until it was released.
    fn enqueue(&self, frame: &Bytes, except: Option<u64>) -> Queued {
        let mut queued = Queued { count: 0, unflushed: Vec::with_capacity(self.subscribers.len()) };
        for (key, sub) in &self.subscribers {
            if Some(*key) == except {
                continue;
            }
            match &sub.held {
                None => queued.add(&sub.conn, frame),
                Some(held) => held.lock().push(frame.clone()),
            }
        }
        queued
    }

    /// Returns how many connections the frame was sent to.
    fn broadcast(&self, frame: &Bytes, except: Option<u64>) -> usize {
        self.enqueue(frame, except).flush()
    }

    fn members(&self) -> Members {
        self.members.iter().map(|(k, (m, _))| (k.clone(), m.clone())).collect()
    }
}

#[must_use]
#[derive(Default)]
struct Queued {
    count: usize,
    unflushed: Vec<Arc<Outbox>>,
}

impl Queued {
    fn add(&mut self, conn: &Conn, frame: &Bytes) {
        let pushed = conn.enqueue(frame.clone());
        self.count += (pushed != Pushed::Dropped) as usize;
        if pushed == Pushed::Unflushed {
            self.unflushed.push(conn.outbox.clone());
        }
    }

    fn flush(self) -> usize {
        flush_all(self.unflushed);
        self.count
    }
}

pub struct Joined {
    /// False when the connection was already subscribed.
    pub is_new: bool,
    pub subscribers: usize,
    /// Whether this is the user's first connection to the channel on this node.
    pub new_member: bool,
}

pub struct Left {
    pub subscribers: usize,
    /// Set when the user has no other connection to the channel on this node.
    pub gone_member: Option<Member>,
}

pub struct Namespace {
    pub metrics: Option<Arc<AppMetrics>>,
    count: AtomicUsize,
    conns: DashMap<String, Arc<Conn>, RandomState>,
    channels: DashMap<String, Channel, RandomState>,
    users: DashMap<String, HashMap<u64, Arc<Conn>>, RandomState>,
}

impl Namespace {
    pub fn new(metrics: Option<Arc<AppMetrics>>) -> Self {
        Self {
            metrics,
            count: AtomicUsize::new(0),
            conns: DashMap::default(),
            channels: DashMap::default(),
            users: DashMap::default(),
        }
    }

    pub fn connections(&self) -> usize {
        self.count.load(Relaxed)
    }

    /// Register a connection, unless `limit` connections exist already (`elsewhere` counts those on
    /// other nodes).
    pub fn connect(&self, conn: &Arc<Conn>, limit: Option<usize>, elsewhere: usize) -> bool {
        let before = self.count.fetch_add(1, Relaxed);
        if limit.is_some_and(|limit| before + elsewhere >= limit) {
            self.count.fetch_sub(1, Relaxed);
            return false;
        }
        self.conns.insert(conn.socket_id.clone(), conn.clone());
        true
    }

    pub fn disconnect(&self, conn: &Conn) {
        if self.conns.remove(&conn.socket_id).is_some() {
            self.count.fetch_sub(1, Relaxed);
        }
    }

    pub fn each_conn(&self, f: impl Fn(&Conn)) {
        self.conns.iter().for_each(|c| f(&c));
    }

    pub fn socket_ids(&self) -> Vec<String> {
        self.conns.iter().map(|c| c.key().clone()).collect()
    }

    /// Subscribe a connection and confirm it, atomically. `None` means the presence channel is full.
    ///
    /// With `hold`, the confirmation and the `member_added` event are left to [`Self::release`].
    pub fn join(
        &self,
        conn: &Arc<Conn>,
        name: &str,
        member: Option<&Member>,
        max_members: usize,
        hold: bool,
    ) -> Option<Joined> {
        let mut channel = self.channels.entry(name.to_owned()).or_default();
        let is_new = !channel.subscribers.contains_key(&conn.key);
        let mut new_member = false;

        if let Some(member) = member.filter(|_| is_new) {
            let key = member.key();
            let members = channel.members.len();
            match channel.members.get_mut(&key) {
                Some((current, connections)) => {
                    *current = member.clone();
                    *connections += 1;
                }
                None if members >= max_members => {
                    let empty = channel.subscribers.is_empty();
                    drop(channel);
                    if empty {
                        self.channels.remove_if(name, |_, c| c.subscribers.is_empty());
                    }
                    return None;
                }
                None => {
                    channel.members.insert(key, (member.clone(), 1));
                    new_member = true;
                }
            }
        }

        if is_new {
            let held = hold.then(Default::default);
            channel.subscribers.insert(conn.key, Subscriber { conn: conn.clone(), held });
        }

        if !hold {
            let confirmation = match member {
                Some(_) => presence_succeeded(name, &channel.members()),
                None => message("pusher_internal:subscription_succeeded", name, None, None),
            };
            self.count_sent(confirmation.len(), conn.send_text(&confirmation) as usize);
            if let Some(member) = member.filter(|_| new_member) {
                let event = member_added(name, member);
                self.count_sent(event.len(), channel.broadcast(&frame::text(&event), Some(conn.key)));
            }
        }

        Some(Joined { is_new, subscribers: channel.subscribers.len(), new_member })
    }

    /// Finish a presence join started with `hold`, now that the members on other nodes are known.
    pub fn release(&self, conn: &Conn, name: &str, remote: &Members) {
        let Some(mut channel) = self.channels.get_mut(name) else { return };
        let mut members = channel.members();
        for (key, member) in remote {
            members.entry(key.clone()).or_insert_with(|| member.clone());
        }
        let Some(sub) = channel.subscribers.get_mut(&conn.key) else { return };
        let confirmation = presence_succeeded(name, &members);
        self.count_sent(confirmation.len(), conn.send_text(&confirmation) as usize);
        for frame in sub.held.take().map(Mutex::into_inner).unwrap_or_default() {
            self.count_sent(frame.len(), conn.send(frame) as usize);
        }
    }

    /// Unsubscribe a connection. With `announce`, a departed member is announced immediately;
    /// otherwise the caller first checks the other nodes.
    pub fn leave(&self, conn: &Conn, name: &str, member: Option<&Member>, announce: bool) -> Option<Left> {
        let mut channel = self.channels.get_mut(name)?;
        channel.subscribers.remove(&conn.key)?;

        let mut gone_member = None;
        if let Some(key) = member.map(Member::key)
            && let Some((_, connections)) = channel.members.get_mut(&key)
        {
            *connections -= 1;
            if *connections == 0 {
                gone_member = channel.members.shift_remove(&key).map(|(member, _)| member);
            }
        }

        if let Some(member) = gone_member.as_ref().filter(|_| announce) {
            let event = member_removed(name, member);
            self.count_sent(event.len(), channel.broadcast(&frame::text(&event), None));
        }

        let subscribers = channel.subscribers.len();
        drop(channel);
        if subscribers == 0 {
            self.channels.remove_if(name, |_, c| c.subscribers.is_empty());
        }
        Some(Left { subscribers, gone_member })
    }

    /// Deliver an encoded Pusher message to the local subscribers of a channel.
    pub fn broadcast(&self, channel: &str, message: &str, except: Option<&str>) {
        if let Some(user) = channel.strip_prefix(USER_CHANNEL) {
            let mut queued = Queued::default();
            if let Some(conns) = self.users.get(user) {
                let frame = frame::text(message);
                conns.values().for_each(|conn| queued.add(conn, &frame));
            }
            return self.count_sent(message.len(), queued.flush());
        }
        // Resolved before locking the channel, so that two maps are never locked at once.
        let except = except.and_then(|id| self.conns.get(id).map(|c| c.key));
        let queued = self.channels.get(channel).map(|c| c.enqueue(&frame::text(message), except));
        self.count_sent(message.len(), queued.map_or(0, Queued::flush));
    }

    pub fn subscribers(&self, channel: &str) -> usize {
        self.channels.get(channel).map_or(0, |c| c.subscribers.len())
    }

    pub fn members(&self, channel: &str) -> Members {
        self.channels.get(channel).map(|c| c.members()).unwrap_or_default()
    }

    pub fn channel_counts(&self) -> HashMap<String, usize> {
        self.channels.iter().map(|c| (c.key().clone(), c.subscribers.len())).collect()
    }

    pub fn channel_sockets(&self, channel: &str) -> Vec<String> {
        self.channels
            .get(channel)
            .map(|c| c.subscribers.values().map(|s| s.conn.socket_id.clone()).collect())
            .unwrap_or_default()
    }

    pub fn add_user(&self, user: &str, conn: &Arc<Conn>) {
        self.users.entry(user.to_owned()).or_default().insert(conn.key, conn.clone());
    }

    pub fn remove_user(&self, user: &str, conn: &Conn) {
        if let Some(mut conns) = self.users.get_mut(user) {
            conns.remove(&conn.key);
        }
        self.users.remove_if(user, |_, conns| conns.is_empty());
    }

    pub fn terminate_user(&self, user: &str) {
        if let Some(conns) = self.users.get(user) {
            for conn in conns.values() {
                let message = error(None, 4009, "You got disconnected by the app.");
                self.count_sent(message.len(), conn.send_text(&message) as usize);
                conn.close(4009);
            }
        }
    }

    pub fn count_sent(&self, bytes: usize, messages: usize) {
        if let Some(metrics) = self.metrics.as_ref().filter(|_| messages > 0) {
            metrics.ws_sent(bytes, messages);
        }
    }

    #[cfg(test)]
    fn is_empty(&self) -> bool {
        self.conns.is_empty() && self.channels.is_empty() && self.users.is_empty() && self.connections() == 0
    }
}

/// `{event, channel, data}` where `data` is itself JSON encoded as a string, as Pusher does.
fn event_with_json(event: &str, channel: &str, data: &impl Serialize) -> String {
    #[derive(Serialize)]
    struct Event<'a> {
        event: &'a str,
        channel: &'a str,
        data: String,
    }
    to_json(&Event { event, channel, data: to_json(data) })
}

pub fn to_json(value: &impl Serialize) -> String {
    serde_json::to_string(value).expect("plain data always serializes")
}

/// An event as clients receive it, with its data passed through untouched.
pub fn message(event: &str, channel: &str, data: Option<&RawValue>, user_id: Option<&Value>) -> String {
    #[derive(Serialize)]
    struct Event<'a> {
        event: &'a str,
        channel: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        data: Option<&'a RawValue>,
        #[serde(skip_serializing_if = "Option::is_none")]
        user_id: Option<&'a Value>,
    }
    to_json(&Event { event, channel, data, user_id })
}

fn presence_succeeded(channel: &str, members: &Members) -> String {
    #[derive(Serialize)]
    struct Presence<'a> {
        ids: Vec<&'a Value>,
        hash: IndexMap<String, &'a RawValue>,
        count: usize,
    }
    #[derive(Serialize)]
    struct Data<'a> {
        presence: Presence<'a>,
    }
    let id_text = |id: &Value| id.as_str().map_or_else(|| id.to_string(), str::to_owned);
    let presence = Presence {
        ids: members.values().map(|m| &m.id).collect(),
        hash: members.values().filter_map(|m| Some((id_text(&m.id), m.info.as_deref()?))).collect(),
        count: members.len(),
    };
    event_with_json("pusher_internal:subscription_succeeded", channel, &Data { presence })
}

pub fn member_added(channel: &str, member: &Member) -> String {
    #[derive(Serialize)]
    struct Data<'a> {
        user_id: &'a Value,
        #[serde(skip_serializing_if = "Option::is_none")]
        user_info: Option<&'a RawValue>,
    }
    let data = Data { user_id: &member.id, user_info: member.info.as_deref() };
    event_with_json("pusher_internal:member_added", channel, &data)
}

pub fn member_removed(channel: &str, member: &Member) -> String {
    #[derive(Serialize)]
    struct Data<'a> {
        user_id: &'a Value,
    }
    event_with_json("pusher_internal:member_removed", channel, &Data { user_id: &member.id })
}

pub fn error(channel: Option<&str>, code: u16, message: &str) -> String {
    #[derive(Serialize)]
    struct Data<'a> {
        code: u16,
        message: &'a str,
    }
    #[derive(Serialize)]
    struct Event<'a> {
        event: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        channel: Option<&'a str>,
        data: Data<'a>,
    }
    to_json(&Event { event: "pusher:error", channel, data: Data { code, message } })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn conn(key: u64) -> Arc<Conn> {
        Arc::new(Conn { key, socket_id: format!("{key}.1"), outbox: Default::default() })
    }

    fn member(id: Value) -> Member {
        Member { id, info: None }
    }

    #[test]
    fn presence_counts_users_not_connections() {
        let ns = Namespace::new(None);
        let (a, b, c) = (conn(1), conn(2), conn(3));
        for x in [&a, &b, &c] {
            assert!(ns.connect(x, None, 0));
        }
        let (one, text_one) = (member(json!(1)), member(json!("1")));

        assert!(ns.join(&a, "presence-x", Some(&one), 1, false).unwrap().new_member);
        // The same user may open more connections even when the channel is full; others may not.
        assert!(!ns.join(&b, "presence-x", Some(&one), 1, false).unwrap().new_member);
        assert!(ns.join(&c, "presence-x", Some(&text_one), 1, false).is_none());
        assert!(ns.join(&c, "presence-y", Some(&one), 0, false).is_none());
        assert_eq!(ns.channel_counts().len(), 1, "a refused join must not leave a channel behind");

        // Subscribing again must not inflate the counters.
        assert!(!ns.join(&a, "presence-x", Some(&one), 1, false).unwrap().is_new);

        assert!(ns.leave(&a, "presence-x", Some(&one), true).unwrap().gone_member.is_none());
        let left = ns.leave(&b, "presence-x", Some(&one), true).unwrap();
        assert!(left.gone_member.is_some() && left.subscribers == 0);
        assert!(ns.leave(&b, "presence-x", Some(&one), true).is_none());

        for x in [&a, &b, &c] {
            ns.disconnect(x);
            ns.disconnect(x);
        }
        assert!(ns.is_empty());
    }

    #[test]
    fn connection_limit_counts_other_nodes() {
        let ns = Namespace::new(None);
        assert!(ns.connect(&conn(1), Some(3), 1));
        assert!(ns.connect(&conn(2), Some(3), 1));
        assert!(!ns.connect(&conn(3), Some(3), 1));
        assert_eq!(ns.connections(), 2);
    }
}
