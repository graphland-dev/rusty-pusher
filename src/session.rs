//! The Pusher protocol, from the point of view of one connection.
//!
//! The future handling a message can be dropped at any `await` when the connection ends. Methods
//! therefore record what they changed in `self` before awaiting, and [`Session::cleanup`] undoes it.

use crate::{
    app::{App, WebhookEvent},
    app_manager::By,
    conn::{Conn, Outbox},
    debugger::Entry,
    frame,
    limiter::Verdict,
    namespace::{self, Left, Member, Members, Namespace, to_json},
    server::Server,
    util,
    webhooks::EventData,
};
use bytes::Bytes;
use futures_util::{StreamExt, stream};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, value::RawValue};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
};
use tokio::task::JoinHandle;

static PONG: LazyLock<Bytes> = LazyLock::new(|| frame::text(PONG_TEXT));
const PONG_TEXT: &str = r#"{"event":"pusher:pong","data":{}}"#;

/// Unlike a plain `Option`, keeps an explicit `null` apart from a missing field.
fn raw<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

#[derive(Deserialize)]
struct ClientMessage<'a> {
    event: String,
    #[serde(default)]
    channel: Option<String>,
    #[serde(borrow, default, deserialize_with = "raw")]
    data: Option<&'a RawValue>,
}

impl<'a> ClientMessage<'a> {
    fn data<T: Deserialize<'a>>(&self) -> Option<T> {
        serde_json::from_str(self.data?.get()).ok()
    }
}

#[derive(Deserialize)]
struct Subscribe {
    channel: String,
    #[serde(default)]
    auth: Option<String>,
    #[serde(default)]
    channel_data: Option<String>,
}

#[derive(Deserialize)]
struct ChannelData {
    #[serde(default)]
    user_id: Value,
    #[serde(default, deserialize_with = "raw")]
    user_info: Option<Box<RawValue>>,
}

/// Why a subscription was refused.
struct Refusal {
    r#type: Option<&'static str>,
    error: String,
    status: u16,
}

impl Refusal {
    fn new(r#type: &'static str, status: u16, error: impl Into<String>) -> Self {
        Self { r#type: Some(r#type), error: error.into(), status }
    }
}

/// Present once the connection was accepted.
struct Active {
    conn: Arc<Conn>,
    app: Arc<App>,
    ns: Arc<Namespace>,
}

pub struct Session {
    server: Arc<Server>,
    app_key: String,
    outbox: Arc<Outbox>,
    active: Option<Arc<Active>>,
    /// Joined channels, with the identity used in presence channels.
    channels: HashMap<String, Option<Member>>,
    user: Option<String>,
    /// Closes the connection unless the user authenticates in time.
    auth_timer: Option<JoinHandle<()>>,
}

impl Session {
    pub fn new(server: Arc<Server>, app_key: String) -> Self {
        Self {
            server,
            app_key,
            outbox: Arc::default(),
            active: None,
            channels: HashMap::new(),
            user: None,
            auth_timer: None,
        }
    }

    pub fn outbox(&self) -> &Arc<Outbox> {
        &self.outbox
    }

    /// Decide whether the connection is welcome. When it is not, the reason and a close frame are
    /// queued and `false` is returned.
    pub async fn open(&mut self) -> bool {
        match self.accept().await {
            Ok(()) => {
                self.record(Entry { kind: "connected", ..Default::default() });
                true
            }
            Err((code, message)) => {
                // During a shutdown clients try again immediately, which would crowd out everything else.
                if code != 4200 {
                    let text = format!("{code} {message}\nkey: {}", self.app_key);
                    self.record(Entry { kind: "refused", text: &text, ..Default::default() });
                }
                self.outbox.reject(code, &namespace::error(None, code, &message));
                false
            }
        }
    }

    async fn accept(&mut self) -> Result<(), (u16, String)> {
        let server = self.server.clone();
        let closing = || (4200, "Server is closing. Please reconnect shortly.".to_owned());
        if server.is_closing() {
            return Err(closing());
        }

        let app = server.find_app(By::Key, &self.app_key).await.map_err(|error| {
            tracing::error!(%error, "cannot load an app");
            // Codes 4100-4199 make clients retry after a while, which suits an outage.
            (4100, "A server error has occurred. Please reconnect shortly.".to_owned())
        })?;
        let app = app.ok_or_else(|| (4001, format!("App key {} does not exist.", self.app_key)))?;
        if !app.enabled {
            return Err((4003, "The app is not enabled.".to_owned()));
        }

        let limit = usize::try_from(app.max_connections).ok().filter(|limit| *limit > 0);
        let elsewhere = match (&server.cluster, limit) {
            (Some(cluster), Some(_)) => cluster.connections(&app.id).await,
            _ => 0,
        };
        let ns = server.namespace(&app.id);
        let conn = Arc::new(Conn {
            key: server.next_key(),
            socket_id: format!("{}.{}", random_number(), random_number()),
            outbox: self.outbox.clone(),
        });
        if !ns.connect(&conn, limit, elsewhere) {
            return Err((4100, "The current concurrent connections quota has been reached.".to_owned()));
        }
        if let Some(metrics) = &ns.metrics {
            metrics.connected();
        }
        self.active = Some(Arc::new(Active { conn: conn.clone(), app: app.clone(), ns: ns.clone() }));

        // The shutdown only reaches connections that were registered before it started.
        if server.is_closing() {
            return Err(closing());
        }

        let data = format!(r#"{{"socket_id":"{}","activity_timeout":30}}"#, conn.socket_id);
        self.reply(&to_json(&serde_json::json!({"event": "pusher:connection_established", "data": data})));

        if app.enable_user_authentication {
            let delay = server.options.user_auth_timeout;
            self.auth_timer = Some(tokio::spawn(async move {
                tokio::time::sleep(delay).await;
                let message = namespace::error(None, 4009, "Connection not authorized within timeout.");
                ns.count_sent(message.len(), conn.send_text(&message) as usize);
                conn.close(4009);
            }));
        }
        Ok(())
    }

    /// Tell the debugger about this connection.
    fn record(&self, entry: Entry) {
        let Some(debugger) = &self.server.debugger else { return };
        match &self.active {
            Some(active) => debugger.record(Entry { app: &active.app.id, socket_id: &active.conn.socket_id, ..entry }),
            None => debugger.record(entry),
        }
    }

    fn reply(&self, message: &str) {
        if let Some(active) = &self.active {
            active.ns.count_sent(message.len(), active.conn.send_text(message) as usize);
        }
    }

    pub async fn on_message(&mut self, data: &[u8]) {
        let Some(active) = self.active.clone() else { return };
        if let Some(metrics) = &active.ns.metrics {
            metrics.ws_received(data.len());
        }
        // Like the original, ignore anything that is not a Pusher message.
        let Some(message) = std::str::from_utf8(data).ok().and_then(|s| serde_json::from_str::<ClientMessage>(s).ok())
        else {
            return tracing::debug!("ignoring a malformed message");
        };

        match message.event.as_str() {
            "pusher:ping" => {
                active.ns.count_sent(PONG_TEXT.len(), active.conn.send(PONG.clone()) as usize);
            }
            "pusher:subscribe" => {
                if let Some(request) = message.data::<Subscribe>() {
                    self.subscribe(&active, request).await;
                }
            }
            "pusher:unsubscribe" => {
                if let Some(request) = message.data::<Subscribe>() {
                    self.unsubscribe(&active, &request.channel).await;
                }
            }
            "pusher:signin" => self.sign_in(&active, &message),
            event if util::is_client_event(event) => self.client_event(&active, &message).await,
            event => tracing::debug!(event, "no handler for this event"),
        }
    }

    async fn subscribe(&mut self, active: &Arc<Active>, request: Subscribe) {
        let channel = request.channel.clone();
        if let Err(refusal) = self.try_subscribe(active, request).await {
            #[derive(Serialize)]
            struct Data {
                #[serde(skip_serializing_if = "Option::is_none")]
                r#type: Option<&'static str>,
                error: String,
                status: u16,
            }
            #[derive(Serialize)]
            struct Event {
                event: &'static str,
                channel: String,
                data: Data,
            }
            let Refusal { r#type, error, status } = refusal;
            self.record(Entry { kind: "subscription_error", channel: &channel, text: &error, ..Default::default() });
            let data = Data { r#type, error, status };
            self.reply(&to_json(&Event { event: "pusher:subscription_error", channel, data }));
        }
    }

    async fn try_subscribe(&mut self, active: &Arc<Active>, request: Subscribe) -> Result<(), Refusal> {
        let Active { conn, app, ns } = &**active;
        let server = self.server.clone();
        let Subscribe { channel, auth, channel_data } = request;

        if util::js_len(&channel) as i64 > app.max_channel_name_length {
            let limit = app.max_channel_name_length;
            let error = format!("The channel name is longer than the allowed {limit} characters.");
            return Err(Refusal::new("LimitReached", 4009, error));
        }

        let full = || Refusal::new("LimitReached", 4100, "The maximum members per presence channel limit was reached");
        let max_members = usize::try_from(app.max_presence_members).unwrap_or(0);
        let member = match util::is_presence_channel(&channel) {
            false => None,
            true => {
                let data: ChannelData = channel_data
                    .as_deref()
                    .and_then(|data| serde_json::from_str(data).ok())
                    .ok_or_else(|| Refusal::new("ServerError", 4302, "A server error has occured."))?;
                let member = Member { id: data.user_id, info: data.user_info };

                let mut members = ns.members(&channel);
                if let Some(cluster) = &server.cluster {
                    members.extend(cluster.members(&app.id, &channel).await);
                }
                if members.len() >= max_members && !members.contains_key(&member.key()) {
                    return Err(full());
                }
                if util::exceeds_kb(member.info.as_deref(), app.max_presence_member_kb) {
                    let limit = app.max_presence_member_kb;
                    let error = format!("The maximum size for a channel member is {limit} KB.");
                    return Err(Refusal::new("LimitReached", 4301, error));
                }
                Some(member)
            }
        };

        if util::requires_auth(&channel) {
            let signed = match (&member, &channel_data) {
                (Some(_), Some(data)) => format!("{}:{channel}:{data}", conn.socket_id),
                _ => format!("{}:{channel}", conn.socket_id),
            };
            if !util::token_is_valid(&app.key, &app.secret, &signed, auth.as_deref().unwrap_or_default()) {
                return Err(Refusal::new("AuthError", 401, "The connection is unauthorized."));
            }
        }
        if !util::is_valid_channel_name(&channel) {
            let error = "The channel name is not allowed. Read channel conventions: https://pusher.com/docs/channels/using_channels/channels/#channel-naming-conventions";
            return Err(Refusal { r#type: None, error: error.to_owned(), status: 4009 });
        }

        // Subscribing again under another identity replaces the previous one.
        if let Some(Some(current)) = self.channels.get(&channel)
            && member.as_ref().is_some_and(|m| m.key() != current.key())
        {
            self.unsubscribe(active, &channel).await;
        }

        // Other nodes have to be asked for their members before a presence join can be confirmed.
        let hold = member.is_some() && server.cluster.is_some();
        let joined = ns.join(conn, &channel, member.as_ref(), max_members, hold).ok_or_else(full)?;
        self.channels.entry(channel.clone()).or_insert_with(|| member.clone());
        let text = channel_data.as_deref().unwrap_or_default();
        self.record(Entry { kind: "subscribed", channel: &channel, text, ..Default::default() });
        if util::requires_auth(&channel) {
            self.authenticated();
        }

        let remote = match &server.cluster {
            Some(cluster) if hold => cluster.members(&app.id, &channel).await,
            _ => Members::default(),
        };
        if hold {
            ns.release(conn, &channel, &remote);
        }

        if joined.is_new && joined.subscribers == 1 && app.wants(WebhookEvent::ChannelOccupied) {
            let elsewhere = match &server.cluster {
                Some(cluster) => cluster.subscribers(&app.id, &channel).await,
                None => 0,
            };
            if elsewhere == 0 {
                let data = EventData::new(WebhookEvent::ChannelOccupied, &channel);
                server.webhooks.send(&server, app, WebhookEvent::ChannelOccupied, data);
            }
        }
        if let Some(member) = member.filter(|m| joined.new_member && !remote.contains_key(&m.key())) {
            if hold {
                server.send(&app.id, &channel, &namespace::member_added(&channel, &member), Some(&conn.socket_id));
            }
            let data = EventData { user_id: Some(&member.id), ..EventData::new(WebhookEvent::MemberAdded, &channel) };
            server.webhooks.send(&server, app, WebhookEvent::MemberAdded, data);
        }

        if util::is_caching_channel(&channel) {
            self.send_cached_event(active, &channel).await;
        }
        Ok(())
    }

    /// Catch up with the last event of a caching channel.
    async fn send_cached_event(&self, active: &Active, channel: &str) {
        #[derive(Deserialize)]
        struct Cached<'a> {
            event: String,
            #[serde(borrow)]
            data: &'a RawValue,
        }
        let cached = self.server.cache.get(&Server::cache_key(&active.app.id, channel)).await;
        match cached.as_deref().and_then(|text| serde_json::from_str::<Cached>(text).ok()) {
            Some(Cached { event, data }) => self.reply(&namespace::message(&event, channel, Some(data), None)),
            None => {
                self.reply(&namespace::message("pusher:cache_miss", channel, None, None));
                let data = EventData::new(WebhookEvent::CacheMiss, channel);
                self.server.webhooks.send(&self.server, &active.app, WebhookEvent::CacheMiss, data);
            }
        }
    }

    async fn unsubscribe(&mut self, active: &Arc<Active>, channel: &str) {
        if let Some(left) = self.leave(active, channel) {
            self.record(Entry { kind: "unsubscribed", channel, ..Default::default() });
            after_leave(&self.server, &active.app, channel, left).await;
        }
    }

    fn leave(&mut self, active: &Active, channel: &str) -> Option<Left> {
        let member = self.channels.remove(channel)?;
        active.ns.leave(&active.conn, channel, member.as_ref(), self.server.cluster.is_none())
    }

    async fn client_event(&mut self, active: &Active, message: &ClientMessage<'_>) {
        let Active { conn, app, .. } = active;
        let channel = message.channel.as_deref();
        let refuse = |text: &str| {
            let channel_name = channel.unwrap_or_default();
            self.record(Entry { kind: "client_error", channel: channel_name, event: &message.event, text, ..Default::default() });
            self.reply(&namespace::error(channel, 4301, text));
        };

        if !app.enable_client_messages {
            return refuse("The app does not have client messaging enabled.");
        }
        if util::js_len(&message.event) as i64 > app.max_event_name_length {
            let limit = app.max_event_name_length;
            return refuse(&format!("Event name is too long. Maximum allowed size is {limit}."));
        }
        if util::exceeds_kb(message.data, app.max_event_payload_kb) {
            return refuse(&format!("The event data should be less than {} KB.", app.max_event_payload_kb));
        }
        let Some((channel, member)) = channel.and_then(|c| Some((c, self.channels.get(c)?))) else { return };

        let key = format!("frontend:events:{}", conn.socket_id);
        if self.server.limiter.consume(&app.id, &key, 1, app.max_client_events).await == Verdict::Exceeded {
            return refuse("The rate limit for sending client events exceeded the quota.");
        }

        let text = message.data.map_or("", RawValue::get);
        self.record(Entry { kind: "client_event", channel, event: &message.event, text, ..Default::default() });
        let user_id = member.as_ref().map(|m| &m.id).filter(|id| util::truthy(id) || id.is_string());
        let user_id = user_id.filter(|id| id.as_str() != Some(""));
        let event = namespace::message(&message.event, channel, message.data, user_id);
        self.server.send(&app.id, channel, &event, Some(&conn.socket_id));

        let data = EventData {
            event: Some(&message.event),
            data: message.data,
            socket_id: Some(&conn.socket_id),
            user_id,
            ..EventData::new(WebhookEvent::ClientEvent, channel)
        };
        self.server.webhooks.send(&self.server, app, WebhookEvent::ClientEvent, data);
    }

    fn sign_in(&mut self, active: &Active, message: &ClientMessage) {
        let Active { conn, app, ns } = active;
        if !app.enable_user_authentication {
            return;
        }
        #[derive(Deserialize)]
        struct SignIn {
            #[serde(default)]
            auth: String,
            user_data: String,
        }
        let refuse = |text: &str| {
            self.record(Entry { kind: "client_error", event: "pusher:signin", text, ..Default::default() });
            self.reply(&namespace::error(None, 4009, text));
            conn.close(4009);
        };

        let Some(request) = message.data::<SignIn>() else { return refuse("Connection not authorized.") };
        let signed = format!("{}::user::{}", conn.socket_id, request.user_data);
        if !util::token_is_valid(&app.key, &app.secret, &signed, &request.auth) {
            return refuse("Connection not authorized.");
        }
        let id = serde_json::from_str::<Value>(&request.user_data)
            .ok()
            .and_then(|user| Some(&user["id"]).filter(|id| **id != 0).and_then(util::value_to_string))
            .filter(|id| !id.is_empty() && id != "false");
        let Some(id) = id else { return refuse(r#"The returned user data must contain the "id" field."#) };

        self.authenticated();
        if let Some(previous) = self.user.replace(id.clone()) {
            ns.remove_user(&previous, conn);
        }
        ns.add_user(&id, conn);
        self.record(Entry { kind: "signed_in", text: &request.user_data, ..Default::default() });
        let data = message.data.map_or("null", RawValue::get);
        self.reply(&format!(r#"{{"event":"pusher:signin_success","data":{data}}}"#));
    }

    fn authenticated(&mut self) {
        if let Some(timer) = self.auth_timer.take() {
            timer.abort();
        }
    }

    /// Leave everything. All local state is updated before the other nodes are consulted.
    pub async fn cleanup(&mut self) {
        self.authenticated();
        if self.active.is_some() {
            self.record(Entry { kind: "disconnected", ..Default::default() });
        }
        let Some(active) = self.active.take() else { return };
        let Active { conn, app, ns } = &*active;

        if let Some(user) = self.user.take() {
            ns.remove_user(&user, conn);
        }
        let channels: Vec<String> = self.channels.keys().cloned().collect();
        let left: Vec<_> = channels
            .into_iter()
            .filter_map(|channel| self.leave(&active, &channel).map(|left| (channel, left)))
            .collect();
        ns.disconnect(conn);
        if let Some(metrics) = &ns.metrics {
            metrics.disconnected();
        }

        let server = &self.server;
        stream::iter(left)
            .for_each_concurrent(16, |(channel, left)| async move {
                after_leave(server, app, &channel, left).await;
            })
            .await;
    }
}

/// Announce what changed for everyone else, taking the other nodes into account.
async fn after_leave(server: &Arc<Server>, app: &Arc<App>, channel: &str, left: Left) {
    if let Some(member) = left.gone_member {
        let remote = match &server.cluster {
            Some(cluster) => cluster.members(&app.id, channel).await,
            None => Members::default(),
        };
        let key = member.key();
        // The user may also have come back to this node while the others were being asked.
        let returned = server.cluster.is_some() && server.namespace(&app.id).members(channel).contains_key(&key);
        if !remote.contains_key(&key) && !returned {
            if server.cluster.is_some() {
                server.send(&app.id, channel, &namespace::member_removed(channel, &member), None);
            }
            let data = EventData { user_id: Some(&member.id), ..EventData::new(WebhookEvent::MemberRemoved, channel) };
            server.webhooks.send(server, app, WebhookEvent::MemberRemoved, data);
        }
    }
    if left.subscribers == 0 && app.wants(WebhookEvent::ChannelVacated) {
        let elsewhere = match &server.cluster {
            Some(cluster) => cluster.subscribers(&app.id, channel).await,
            None => 0,
        };
        if elsewhere == 0 {
            let data = EventData::new(WebhookEvent::ChannelVacated, channel);
            server.webhooks.send(server, app, WebhookEvent::ChannelVacated, data);
        }
    }
}

fn random_number() -> u64 {
    rand::random_range(0..=10_000_000_000)
}
