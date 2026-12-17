//! Connects several nodes through Redis or NATS pub/sub.
//!
//! The channels and messages are the ones soketi uses, so both servers can share a deployment, for
//! example while migrating. Three channels are involved: broadcasts, requests and responses. A node
//! asks for data by publishing a request, then collects one response from every other node.

use crate::{
    config::{AdapterDriver, Options},
    metrics::Metrics,
    namespace::{Member, Members, Namespace, to_json},
    redis,
    server::Server,
};
use anyhow::{Context, Result};
use dashmap::DashMap;
use fred::{
    clients::{Client, SubscriberClient},
    interfaces::{ClusterInterface, EventInterface, PubsubInterface},
};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, value::RawValue};
use std::{
    collections::HashMap,
    sync::{Arc, Weak},
    time::{Duration, Instant},
};
use tokio::sync::{broadcast::error::RecvError, mpsc};

/// Messages waiting to be published. When the broker cannot keep up, new ones are dropped.
const PUBLISH_BUFFER: usize = 64 * 1024;
const HEARTBEAT: Duration = Duration::from_secs(2);
const NODE_TIMEOUT: Duration = Duration::from_secs(7);

/// Request types, numbered as in soketi. Not all of them are sent by this server, but it answers all.
mod kind {
    pub const SOCKETS: u8 = 0;
    pub const CHANNELS: u8 = 1;
    pub const CHANNEL_SOCKETS: u8 = 2;
    pub const CHANNEL_MEMBERS: u8 = 3;
    pub const SOCKETS_COUNT: u8 = 4;
    pub const CHANNEL_MEMBERS_COUNT: u8 = 5;
    pub const CHANNEL_SOCKETS_COUNT: u8 = 6;
    pub const SOCKET_EXISTS_IN_CHANNEL: u8 = 7;
    pub const CHANNELS_WITH_SOCKETS_COUNT: u8 = 8;
    pub const TERMINATE_USER_CONNECTIONS: u8 = 9;
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Topic {
    Broadcast,
    Request,
    Response,
    Nodes,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Broadcast<'a> {
    uuid: &'a str,
    app_id: String,
    channel: String,
    /// The message for the clients, as JSON text.
    data: String,
    excepting_id: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RequestOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    channel: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ws_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    user_id: Option<Value>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request {
    request_id: String,
    app_id: String,
    r#type: u8,
    #[serde(default)]
    opts: RequestOptions,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Response {
    request_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    members: Option<Vec<(Value, Option<Box<RawValue>>)>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    channels_with_sockets_count: Option<Vec<(String, usize)>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    channels: Option<Vec<(String, Vec<String>)>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sockets: Option<Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    exists: Option<bool>,
}

#[derive(Serialize, Deserialize)]
struct Heartbeat<'a> {
    uuid: &'a str,
    /// A new node asks everyone to introduce themselves right away.
    #[serde(default)]
    hello: bool,
    #[serde(default)]
    bye: bool,
}

enum Backend {
    Redis { publisher: Client, subscriber: SubscriberClient },
    Nats { client: async_nats::Client, nodes_number: Option<usize> },
}

pub struct Cluster {
    node: String,
    base: String,
    backend: Backend,
    queue: mpsc::Sender<(Topic, String)>,
    pending: DashMap<String, mpsc::UnboundedSender<Response>>,
    /// Other nodes and when they were last heard of. Only used with NATS, which has no equivalent
    /// of `PUBSUB NUMSUB`.
    peers: DashMap<String, Instant>,
    timeout: Duration,
    metrics: Arc<Metrics>,
}

impl Cluster {
    pub async fn connect(o: &Options, metrics: Arc<Metrics>) -> Result<Option<Arc<Self>>> {
        let (name, backend) = match o.adapter {
            AdapterDriver::Local => return Ok(None),
            AdapterDriver::Redis => {
                let publisher = redis::connect(&o.adapter_redis_pub).await?;
                let subscriber = redis::connect_subscriber(&o.adapter_redis_sub).await?;
                ("redis-adapter", Backend::Redis { publisher, subscriber })
            }
            AdapterDriver::Nats => {
                let mut options = async_nats::ConnectOptions::new()
                    .connection_timeout(o.nats.timeout)
                    .ping_interval(Duration::from_secs(30));
                if let Some(user) = &o.nats.user {
                    options = options.user_and_password(user.clone(), o.nats.pass.clone().unwrap_or_default());
                }
                if let Some(token) = &o.nats.token {
                    options = options.token(token.clone());
                }
                let client = options
                    .connect(&o.nats.servers)
                    .await
                    .with_context(|| format!("cannot connect to NATS at {:?}", o.nats.servers))?;
                ("nats-adapter", Backend::Nats { client, nodes_number: o.nats.nodes_number })
            }
        };

        let base = match o.adapter_prefix.as_str() {
            "" => name.to_owned(),
            prefix => format!("{prefix}#{name}"),
        };
        let (queue, waiting) = mpsc::channel(PUBLISH_BUFFER);
        let cluster = Arc::new(Self {
            node: uuid::Uuid::new_v4().to_string(),
            base,
            backend,
            queue,
            pending: DashMap::new(),
            peers: DashMap::new(),
            timeout: o.adapter_requests_timeout,
            metrics,
        });
        tokio::spawn(publish_loop(Arc::downgrade(&cluster), waiting));
        Ok(Some(cluster))
    }

    fn name(&self, topic: Topic) -> String {
        match topic {
            Topic::Broadcast => self.base.clone(),
            Topic::Request => format!("{}#comms#req", self.base),
            Topic::Response => format!("{}#comms#res", self.base),
            Topic::Nodes => format!("{}#comms#nodes", self.base),
        }
    }

    fn topic(&self, name: &str) -> Option<Topic> {
        match name.strip_prefix(self.base.as_str())? {
            "" => Some(Topic::Broadcast),
            "#comms#req" => Some(Topic::Request),
            "#comms#res" => Some(Topic::Response),
            "#comms#nodes" => Some(Topic::Nodes),
            _ => None,
        }
    }

    /// Subscribe and start handling messages. Returns once the subscriptions are active.
    pub async fn listen(self: &Arc<Self>, server: &Arc<Server>) -> Result<()> {
        let (this, server) = (self.clone(), server.clone());
        match &self.backend {
            Backend::Redis { subscriber, .. } => {
                let mut messages = subscriber.message_rx();
                subscriber.manage_subscriptions();
                let channels = [Topic::Broadcast, Topic::Request, Topic::Response].map(|t| self.name(t));
                subscriber.subscribe(channels.to_vec()).await.context("cannot subscribe to the Redis channels")?;
                tokio::spawn(async move {
                    loop {
                        match messages.recv().await {
                            Ok(message) => {
                                if let (Some(topic), Some(text)) =
                                    (this.topic(&message.channel), message.value.as_str())
                                {
                                    this.handle(topic, &text, &server);
                                }
                            }
                            Err(RecvError::Lagged(n)) => {
                                tracing::error!("cannot keep up with the other nodes; {n} messages were lost");
                            }
                            Err(RecvError::Closed) => return,
                        }
                    }
                });
            }
            Backend::Nats { client, nodes_number } => {
                for topic in [Topic::Broadcast, Topic::Request, Topic::Response, Topic::Nodes] {
                    let mut messages = client.subscribe(self.name(topic)).await?;
                    let (this, server) = (this.clone(), server.clone());
                    tokio::spawn(async move {
                        while let Some(message) = messages.next().await {
                            if let Ok(text) = std::str::from_utf8(&message.payload) {
                                this.handle(topic, text, &server);
                            }
                        }
                    });
                }
                client.flush().await?;
                if nodes_number.is_none() {
                    self.beat(true, false);
                    let weak = Arc::downgrade(self);
                    tokio::spawn(async move {
                        loop {
                            tokio::time::sleep(HEARTBEAT).await;
                            let Some(cluster) = weak.upgrade() else { return };
                            cluster.peers.retain(|_, seen| seen.elapsed() < NODE_TIMEOUT);
                            cluster.beat(false, false);
                        }
                    });
                    // Give the others a moment to answer before accepting clients.
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
            }
        }
        Ok(())
    }

    fn beat(&self, hello: bool, bye: bool) {
        self.enqueue(Topic::Nodes, to_json(&Heartbeat { uuid: &self.node, hello, bye }));
    }

    /// Tell the other nodes not to wait for answers from this one anymore.
    pub async fn leave(&self) {
        match &self.backend {
            Backend::Redis { subscriber, .. } => {
                let _ = subscriber.unsubscribe_all().await;
            }
            Backend::Nats { client, .. } => {
                let bye = to_json(&Heartbeat { uuid: &self.node, hello: false, bye: true });
                let _ = client.publish(self.name(Topic::Nodes), bye.into()).await;
                let _ = client.flush().await;
            }
        }
    }

    fn enqueue(&self, topic: Topic, payload: String) {
        if self.queue.try_send((topic, payload)).is_err() {
            tracing::error!("the message broker is too slow or unreachable; dropping a message to the other nodes");
        }
    }

    /// Have the other nodes deliver `message` to their subscribers of `channel`.
    pub fn broadcast(&self, app_id: &str, channel: &str, message: &str, except: Option<&str>) {
        let broadcast = Broadcast {
            uuid: &self.node,
            app_id: app_id.to_owned(),
            channel: channel.to_owned(),
            data: message.to_owned(),
            excepting_id: except.map(str::to_owned),
        };
        self.enqueue(Topic::Broadcast, to_json(&broadcast));
    }

    /// Number of nodes, including this one.
    async fn nodes(&self) -> Result<usize> {
        match &self.backend {
            Backend::Nats { nodes_number: Some(n), .. } => Ok(*n),
            Backend::Nats { .. } => Ok(1 + self.peers.len()),
            Backend::Redis { publisher, .. } => {
                let channel = self.name(Topic::Request);
                let count = |counts: HashMap<String, usize>| counts.values().sum::<usize>();
                // In a Redis Cluster, every server only knows about its own subscribers.
                let servers = publisher.cached_cluster_state().map(|s| s.unique_primary_nodes()).unwrap_or_default();
                if servers.is_empty() {
                    return Ok(count(publisher.pubsub_numsub(channel).await?));
                }
                let mut total = 0;
                for server in servers {
                    total += count(publisher.with_cluster_node(server).pubsub_numsub(channel.clone()).await?);
                }
                Ok(total)
            }
        }
    }

    /// Ask every other node, returning whatever arrived before the timeout.
    async fn request(&self, app_id: &str, r#type: u8, opts: RequestOptions) -> Vec<Response> {
        let others = match self.nodes().await {
            Ok(nodes) => nodes.saturating_sub(1),
            Err(error) => {
                tracing::error!(%error, "cannot count the other nodes; using local data only");
                return Vec::new();
            }
        };
        if others == 0 {
            return Vec::new();
        }

        let started = Instant::now();
        let metrics = self.metrics.app(app_id);
        let metrics = metrics.as_deref();
        let request_id = uuid::Uuid::new_v4().to_string();
        let (tx, mut rx) = mpsc::unbounded_channel();
        self.pending.insert(request_id.clone(), tx);
        // Also forgets the request when this future is dropped halfway.
        let _guard = Forget(&self.pending, &request_id);

        let request = Request { request_id: request_id.clone(), app_id: app_id.to_owned(), r#type, opts };
        self.enqueue(Topic::Request, to_json(&request));
        metrics.inspect(|m| m.node_request_sent());

        let mut responses = Vec::with_capacity(others);
        let collect = async {
            while responses.len() < others {
                let Some(response) = rx.recv().await else { return };
                metrics.inspect(|m| m.node_response_received());
                responses.push(response);
            }
        };
        let complete = tokio::time::timeout(self.timeout, collect).await.is_ok();
        if !complete {
            tracing::warn!(r#type, "only {} of {others} nodes answered in time", responses.len());
        }
        metrics.inspect(|m| m.node_request_resolved(started.elapsed(), complete));
        responses
    }

    async fn total(&self, app_id: &str, r#type: u8, opts: RequestOptions) -> usize {
        self.request(app_id, r#type, opts).await.iter().filter_map(|r| r.total_count).sum()
    }

    /// Connections of the app on the other nodes.
    pub async fn connections(&self, app_id: &str) -> usize {
        self.total(app_id, kind::SOCKETS_COUNT, RequestOptions::default()).await
    }

    /// Subscribers of the channel on the other nodes.
    pub async fn subscribers(&self, app_id: &str, channel: &str) -> usize {
        self.total(app_id, kind::CHANNEL_SOCKETS_COUNT, in_channel(channel)).await
    }

    /// Presence members of the channel on the other nodes.
    pub async fn members(&self, app_id: &str, channel: &str) -> Members {
        let responses = self.request(app_id, kind::CHANNEL_MEMBERS, in_channel(channel)).await;
        responses
            .into_iter()
            .flat_map(|r| r.members.unwrap_or_default())
            .map(|(id, info)| Member { id, info })
            .map(|member| (member.key(), member))
            .collect()
    }

    /// Subscribers per channel on the other nodes.
    pub async fn channel_counts(&self, app_id: &str) -> Vec<(String, usize)> {
        let responses = self.request(app_id, kind::CHANNELS_WITH_SOCKETS_COUNT, RequestOptions::default()).await;
        responses.into_iter().flat_map(|r| r.channels_with_sockets_count.unwrap_or_default()).collect()
    }

    pub fn terminate_user(&self, app_id: &str, user: &str) {
        // No answer is needed, so there is no reason to wait for one.
        let request = Request {
            request_id: uuid::Uuid::new_v4().to_string(),
            app_id: app_id.to_owned(),
            r#type: kind::TERMINATE_USER_CONNECTIONS,
            opts: RequestOptions { user_id: Some(user.into()), ..Default::default() },
        };
        self.enqueue(Topic::Request, to_json(&request));
        if let Some(metrics) = self.metrics.app(app_id) {
            metrics.node_request_sent();
        }
    }

    fn handle(&self, topic: Topic, text: &str, server: &Server) {
        match topic {
            Topic::Broadcast => {
                // Borrowing `uuid` is fine: it never contains characters that JSON escapes.
                let Ok(message) = serde_json::from_str::<Broadcast>(text) else { return };
                if message.uuid == self.node {
                    return;
                }
                if let Some(ns) = server.existing_namespace(&message.app_id) {
                    ns.broadcast(&message.channel, &message.data, message.excepting_id.as_deref());
                }
            }
            Topic::Response => {
                let Ok(response) = serde_json::from_str::<Response>(text) else { return };
                if let Some(waiting) = self.pending.get(&response.request_id) {
                    let _ = waiting.send(response);
                }
            }
            Topic::Request => {
                let Ok(request) = serde_json::from_str::<Request>(text) else { return };
                if self.pending.contains_key(&request.request_id) {
                    return; // Our own request.
                }
                let ns = server.existing_namespace(&request.app_id);
                let response = answer(&request, ns.as_deref());
                self.enqueue(Topic::Response, to_json(&response));
                if let Some(metrics) = self.metrics.app(&request.app_id) {
                    metrics.node_request_received();
                }
            }
            Topic::Nodes => {
                let Ok(beat) = serde_json::from_str::<Heartbeat>(text) else { return };
                if beat.uuid == self.node {
                    return;
                }
                if beat.bye {
                    self.peers.remove(beat.uuid);
                    return;
                }
                self.peers.insert(beat.uuid.to_owned(), Instant::now());
                if beat.hello {
                    self.beat(false, false);
                }
            }
        }
    }
}

struct Forget<'a>(&'a DashMap<String, mpsc::UnboundedSender<Response>>, &'a str);

impl Drop for Forget<'_> {
    fn drop(&mut self) {
        self.0.remove(self.1);
    }
}

fn in_channel(channel: &str) -> RequestOptions {
    RequestOptions { channel: Some(channel.to_owned()), ..Default::default() }
}

/// Describe the local state. `ns` is `None` when the app has no connections here.
fn answer(request: &Request, ns: Option<&Namespace>) -> Response {
    let mut response = Response { request_id: request.request_id.clone(), ..Default::default() };
    let channel = request.opts.channel.as_deref().unwrap_or_default();
    let socket = |id: String| serde_json::json!({"id": id, "subscribedChannels": {}, "presence": {}});

    match request.r#type {
        kind::SOCKETS => response.sockets = Some(ns.map(|n| n.socket_ids()).unwrap_or_default().into_iter().map(socket).collect()),
        kind::CHANNEL_SOCKETS => {
            response.sockets = Some(ns.map(|n| n.channel_sockets(channel)).unwrap_or_default().into_iter().map(socket).collect());
        }
        kind::CHANNELS => {
            let names = ns.map(|n| n.channel_counts()).unwrap_or_default().into_keys();
            response.channels = Some(
                names.map(|name| { let ids = ns.map(|n| n.channel_sockets(&name)).unwrap_or_default(); (name, ids) }).collect(),
            );
        }
        kind::CHANNEL_MEMBERS => {
            let members = ns.map(|n| n.members(channel)).unwrap_or_default();
            response.members = Some(members.into_values().map(|m| (m.id, m.info)).collect());
        }
        kind::SOCKETS_COUNT => response.total_count = Some(ns.map_or(0, |n| n.connections())),
        kind::CHANNEL_MEMBERS_COUNT => response.total_count = Some(ns.map_or(0, |n| n.members(channel).len())),
        kind::CHANNEL_SOCKETS_COUNT => response.total_count = Some(ns.map_or(0, |n| n.subscribers(channel))),
        kind::SOCKET_EXISTS_IN_CHANNEL => {
            let id = request.opts.ws_id.as_deref().unwrap_or_default();
            response.exists = Some(ns.is_some_and(|n| n.channel_sockets(channel).iter().any(|s| s == id)));
        }
        kind::CHANNELS_WITH_SOCKETS_COUNT => {
            response.channels_with_sockets_count = Some(ns.map(|n| n.channel_counts()).unwrap_or_default().into_iter().collect());
        }
        kind::TERMINATE_USER_CONNECTIONS => {
            if let (Some(ns), Some(user)) = (ns, request.opts.user_id.as_ref().and_then(crate::util::value_to_string)) {
                ns.terminate_user(&user);
            }
        }
        _ => {}
    }
    response
}

/// Publishes in order, batching whatever has piled up into one round trip.
async fn publish_loop(cluster: Weak<Cluster>, mut queue: mpsc::Receiver<(Topic, String)>) {
    let mut batch = Vec::new();
    while queue.recv_many(&mut batch, 256).await > 0 {
        let Some(cluster) = cluster.upgrade() else { return };
        let result: Result<()> = async {
            match &cluster.backend {
                Backend::Redis { publisher, .. } => {
                    let pipeline = publisher.pipeline();
                    for (topic, payload) in batch.drain(..) {
                        let () = pipeline.publish(cluster.name(topic), payload).await?;
                    }
                    let _: Vec<i64> = pipeline.all().await?;
                }
                Backend::Nats { client, .. } => {
                    for (topic, payload) in batch.drain(..) {
                        if let Err(error) = client.publish(cluster.name(topic), payload.into()).await {
                            tracing::error!(%error, "cannot publish to NATS");
                        }
                    }
                }
            }
            Ok(())
        }
        .await;
        if let Err(error) = result {
            tracing::error!(%error, "cannot publish to the other nodes");
        }
        batch.clear();
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_format_matches_soketi() {
        let message = r##"{"uuid":"u","appId":"a","channel":"c","data":"{\"event\":\"e\"}","exceptingId":null}"##;
        let parsed: Broadcast = serde_json::from_str(message).unwrap();
        assert_eq!(to_json(&parsed), message);

        let request: Request = serde_json::from_str(r#"{"requestId":"r","appId":"a","type":4}"#).unwrap();
        assert_eq!(to_json(&answer(&request, None)), r#"{"requestId":"r","totalCount":0}"#);

        let request: Request =
            serde_json::from_str(r#"{"requestId":"r","appId":"a","type":3,"opts":{"channel":"presence-a"}}"#).unwrap();
        assert_eq!(to_json(&answer(&request, None)), r#"{"requestId":"r","members":[]}"#);

        let response: Response =
            serde_json::from_str(r#"{"requestId":"r","members":[[1,{"name":"x"}],["2",null]]}"#).unwrap();
        let members = response.members.unwrap();
        assert_eq!(members[0].0, 1);
        assert_eq!(members[0].1.as_ref().unwrap().get(), r#"{"name":"x"}"#);
        assert!(members[1].1.is_none());
    }
}
