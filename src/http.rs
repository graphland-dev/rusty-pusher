//! The REST API, health checks, metrics and the WebSocket handshake.

use crate::{
    app::App,
    app_manager::By,
    config::Options,
    conn::{self, Shared},
    limiter::{Quota, Verdict},
    metrics::process_usage,
    debugger::{self, Entry},
    namespace,
    server::{Listener, Plain, Server, Tls},
    session::Session,
    util,
};
pub use crate::namespace::to_json;
use anyhow::{Context, Result};
use base64::{Engine, prelude::BASE64_STANDARD};
use bytes::Bytes;
use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use hyper::{
    Method, Request, Response, StatusCode,
    body::Incoming,
    header::{
        ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN, CONNECTION,
        CONTENT_TYPE, HeaderName, HeaderValue, SEC_WEBSOCKET_ACCEPT, SEC_WEBSOCKET_KEY, SEC_WEBSOCKET_PROTOCOL,
        SEC_WEBSOCKET_VERSION, UPGRADE,
    },
};
use percent_encoding::percent_decode_str;
use serde::Deserialize;
use serde_json::{Map, Value, json, value::RawValue};
use sha1::{Digest, Sha1};
use std::{collections::{BTreeMap, HashMap}, convert::Infallible, sync::Arc};

pub type Reply = Response<Full<Bytes>>;

pub struct Cors([(HeaderName, HeaderValue); 3]);

impl Cors {
    pub fn new(o: &Options) -> Result<Self> {
        let value = |text: &str| HeaderValue::from_str(text).with_context(|| format!("invalid CORS setting `{text}`"));
        Ok(Self([
            (ACCESS_CONTROL_ALLOW_ORIGIN, value(&o.cors_origin)?),
            (ACCESS_CONTROL_ALLOW_METHODS, value(&o.cors_methods)?),
            (ACCESS_CONTROL_ALLOW_HEADERS, value(&o.cors_headers)?),
        ]))
    }
}

/// An error response: the status and its explanation.
pub struct Failure(StatusCode, String);

impl Failure {
    pub fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self(status, message.into())
    }
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, message)
    }
}

impl From<anyhow::Error> for Failure {
    fn from(error: anyhow::Error) -> Self {
        tracing::error!("request failed: {error:#}");
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "A server error has occurred.")
    }
}

pub fn text(status: StatusCode, body: impl Into<Bytes>) -> Reply {
    let mut reply = Response::new(Full::new(body.into()));
    *reply.status_mut() = status;
    reply
}

pub fn json_reply(status: StatusCode, body: String) -> Reply {
    let mut reply = text(status, body);
    reply.headers_mut().insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    reply
}

pub async fn handle(server: Arc<Server>, request: Request<Incoming>, kind: Listener) -> Result<Reply, Infallible> {
    let target = server.debugger.is_some().then(|| (request.method().clone(), request.uri().path().to_owned()));
    let result = match kind {
        Listener::Api => route(&server, request).await,
        Listener::Metrics => route_metrics(&server, &request),
    };
    let mut reply = result.unwrap_or_else(|Failure(status, error)| {
        if let (Some(debugger), Some((method, path))) = (&server.debugger, target)
            && let Some((_, app)) = path.split_once("/apps/")
        {
            let app = decode(app.split('/').next().unwrap_or_default());
            let text = format!("{method} {path}\n{} {error}", status.as_u16());
            debugger.record(Entry { kind: "api_error", app: &app, text: &text, ..Default::default() });
        }
        json_reply(status, json!({"error": error, "code": status.as_u16()}).to_string())
    });
    if reply.status() != StatusCode::SWITCHING_PROTOCOLS {
        for (name, value) in &server.cors.0 {
            reply.headers_mut().insert(name, value.clone());
        }
    }
    Ok(reply)
}

fn decode(part: &str) -> String {
    percent_decode_str(part).decode_utf8_lossy().into_owned()
}

fn ready(server: &Server) -> Result<Reply, Failure> {
    if server.is_closing() {
        let message = "The server is closing. Choose another server. :)";
        return Err(Failure::new(StatusCode::INTERNAL_SERVER_ERROR, message));
    }
    Ok(text(StatusCode::OK, "OK"))
}

async fn route(server: &Arc<Server>, request: Request<Incoming>) -> Result<Reply, Failure> {
    let not_found = || Ok(text(StatusCode::NOT_FOUND, ""));
    let path = request.uri().path().to_owned();
    let Some(path) = path.strip_prefix(server.options.path_prefix.as_str()) else { return not_found() };
    let segments: Vec<&str> = path.split('/').skip(1).collect();
    let get = request.method() == Method::GET;
    let post = request.method() == Method::POST;

    match segments[..] {
        [""] if get => return Ok(text(StatusCode::OK, "OK")),
        ["ready"] if get => return ready(server),
        _ if !server.options.serves_requests => return not_found(),
        _ => {}
    }

    match segments[..] {
        ["debugger", ref path @ ..] => debugger::route(server, path, request).await,
        ["accept-traffic"] if get => accept_traffic(server),
        ["app", key] if get && is_websocket(&request) => upgrade(server, decode(key), request),
        ["apps", app_id, "channels"] if get => {
            let api = Api::read(server, app_id, request).await?;
            channels(server, api).await
        }
        ["apps", app_id, "channels", channel] if get => {
            let api = Api::read(server, app_id, request).await?;
            channel_info(server, api, &decode(channel)).await
        }
        ["apps", app_id, "channels", channel, "users"] if get => {
            let api = Api::read(server, app_id, request).await?;
            channel_users(server, api, &decode(channel)).await
        }
        ["apps", app_id, "events"] if post => {
            let api = Api::authenticate(server, app_id, request).await?;
            events(server, api).await
        }
        ["apps", app_id, "batch_events"] if post => {
            let api = Api::authenticate(server, app_id, request).await?;
            batch_events(server, api).await
        }
        ["apps", app_id, "users", user, "terminate_connections"] if post => {
            let api = Api::authenticate(server, app_id, request).await?;
            server.terminate_user(&api.app.id, &decode(user));
            Ok(api.reply(server, r#"{"ok":true}"#.to_owned()))
        }
        _ => not_found(),
    }
}

fn route_metrics(server: &Server, request: &Request<Incoming>) -> Result<Reply, Failure> {
    let path = request.uri().path().strip_prefix(server.options.path_prefix.as_str());
    if request.method() != Method::GET {
        return Ok(text(StatusCode::NOT_FOUND, ""));
    }
    match path {
        Some("/") => Ok(text(StatusCode::OK, "OK")),
        Some("/ready") => ready(server),
        Some("/usage") => {
            let usage = process_usage();
            let body = json!({"memory": {
                "free": usage.total.saturating_sub(usage.memory),
                "used": usage.memory,
                "total": usage.total,
                "percent": usage.memory as f64 / usage.total as f64 * 100.0,
            }});
            Ok(json_reply(StatusCode::OK, body.to_string()))
        }
        Some("/metrics") if server.options.metrics_enabled => {
            if parse_query(request.uri().query().unwrap_or_default()).get("json").is_some_and(|v| !v.is_empty()) {
                return Ok(json_reply(StatusCode::OK, server.metrics.as_json().to_string()));
            }
            let mut reply = text(StatusCode::OK, server.metrics.as_text());
            reply.headers_mut().insert(CONTENT_TYPE, HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8"));
            Ok(reply)
        }
        _ => Ok(text(StatusCode::NOT_FOUND, "")),
    }
}

fn accept_traffic(server: &Server) -> Result<Reply, Failure> {
    ready(server)?;
    let usage = process_usage();
    let percent = usage.memory as f64 / usage.total as f64 * 100.0;
    if percent > server.options.memory_threshold {
        let message = "Low on memory here. Choose another server. :)";
        return Err(Failure::new(StatusCode::INTERNAL_SERVER_ERROR, message));
    }
    let body = json!({"memory": {"usedSize": usage.memory, "totalSize": usage.total, "percentUsage": percent}});
    Ok(json_reply(StatusCode::OK, body.to_string()))
}

// --- WebSocket handshake ---

fn is_websocket(request: &Request<Incoming>) -> bool {
    let has = |name, token: &str| {
        request.headers().get_all(name).iter().any(|value| {
            value.to_str().is_ok_and(|v| v.split(',').any(|t| t.trim().eq_ignore_ascii_case(token)))
        })
    };
    has(UPGRADE, "websocket") && has(CONNECTION, "upgrade") && request.headers().contains_key(SEC_WEBSOCKET_KEY)
}

fn upgrade(server: &Arc<Server>, app_key: String, mut request: Request<Incoming>) -> Result<Reply, Failure> {
    let headers = request.headers();
    if headers.get(SEC_WEBSOCKET_VERSION).is_none_or(|v| v != "13") {
        let mut reply = text(StatusCode::UPGRADE_REQUIRED, "");
        reply.headers_mut().insert(SEC_WEBSOCKET_VERSION, HeaderValue::from_static("13"));
        return Ok(reply);
    }
    let mut hash = Sha1::new();
    hash.update(headers[SEC_WEBSOCKET_KEY].as_bytes());
    hash.update(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    let accept = BASE64_STANDARD.encode(hash.finalize());
    // Browsers fail the connection unless one of the protocols they asked for is confirmed.
    let protocol = headers
        .get(SEC_WEBSOCKET_PROTOCOL)
        .and_then(|v| v.to_str().ok()?.split(',').next())
        .and_then(|p| HeaderValue::from_str(p.trim()).ok());

    let mut reply = text(StatusCode::SWITCHING_PROTOCOLS, "");
    let out = reply.headers_mut();
    out.insert(CONNECTION, HeaderValue::from_static("Upgrade"));
    out.insert(UPGRADE, HeaderValue::from_static("websocket"));
    out.insert(SEC_WEBSOCKET_ACCEPT, HeaderValue::from_str(&accept).expect("base64 is a valid header value"));
    if let Some(protocol) = protocol {
        out.insert(SEC_WEBSOCKET_PROTOCOL, protocol);
    }

    let upgraded = hyper::upgrade::on(&mut request);
    let session = Session::new(server.clone(), app_key);
    tokio::spawn(async move {
        let Ok(upgraded) = upgraded.await else { return };
        // Recover the concrete stream. Plain ones can be written to from any thread.
        match upgraded.downcast::<Plain>() {
            Ok(parts) => {
                let stream = Arc::new(parts.io.into_inner());
                session.outbox().set_socket(stream.clone());
                tokio::spawn(conn::run(Shared(stream.clone()), Shared(stream), parts.read_buf, session));
            }
            Err(upgraded) => {
                let Ok(parts) = upgraded.downcast::<Tls>() else { unreachable!("unknown stream type") };
                let (r, w) = tokio::io::split(parts.io.into_inner());
                tokio::spawn(conn::run(r, w, parts.read_buf, session));
            }
        }
    });
    Ok(reply)
}

// --- REST API ---

/// An authenticated API request.
struct Api {
    app: Arc<App>,
    query: BTreeMap<String, String>,
    body: Bytes,
    quota: Option<Quota>,
}

/// Decode a query string. Repeated parameters are joined with commas, which is how they are signed.
pub fn parse_query(query: &str) -> BTreeMap<String, String> {
    let mut params = BTreeMap::new();
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        let [name, value] = [name, value].map(|part| decode(&part.replace('+', " ")));
        params
            .entry(name)
            .and_modify(|current: &mut String| {
                current.push(',');
                current.push_str(&value);
            })
            .or_insert(value);
    }
    params
}

/// https://pusher.com/docs/channels/library_auth_reference/rest-api/#authentication
fn signature_is_valid(app: &App, method: &str, path: &str, query: &BTreeMap<String, String>, body: &[u8]) -> bool {
    let mut params = query.clone();
    let Some(signature) = params.remove("auth_signature") else { return false };
    let has_digest = params.remove("body_md5").is_some();
    for ignored in ["appId", "appKey", "channelName"] {
        params.remove(ignored);
    }
    params.entry("auth_key".to_owned()).or_insert_with(|| app.key.clone());
    if has_digest || !body.is_empty() {
        params.insert("body_md5".to_owned(), util::md5_hex(body));
    }
    let params: Vec<_> = params.iter().map(|(k, v)| format!("{k}={v}")).collect();
    let signed = format!("{method}\n{path}\n{}", params.join("&"));
    util::secure_eq(&util::hmac_hex(&app.secret, signed.as_bytes()), &signature)
}

impl Api {
    async fn authenticate(server: &Server, app_id: &str, request: Request<Incoming>) -> Result<Self, Failure> {
        let (head, body) = request.into_parts();
        let limit = server.options.request_limit_bytes;
        let body = match Limited::new(body, limit).collect().await {
            Ok(body) => body.to_bytes(),
            Err(error) if error.is::<LengthLimitError>() => {
                return Err(Failure::new(StatusCode::PAYLOAD_TOO_LARGE, "The payload size is too big."));
            }
            Err(_) => return Err(Failure::bad_request("The received data is incorrect.")),
        };

        let app_id = decode(app_id);
        let app = server.find_app(By::Id, &app_id).await?;
        let app = app.ok_or_else(|| Failure::new(StatusCode::NOT_FOUND, format!("The app {app_id} could not be found.")))?;

        let query = parse_query(head.uri.query().unwrap_or_default());
        if !signature_is_valid(&app, head.method.as_str(), head.uri.path(), &query, &body) {
            return Err(Failure::new(StatusCode::UNAUTHORIZED, "The secret authentication failed"));
        }
        Ok(Self { app, query, body, quota: None })
    }

    /// Authenticate a request that counts towards the read limit.
    async fn read(server: &Server, app_id: &str, request: Request<Incoming>) -> Result<Self, Failure> {
        let mut api = Self::authenticate(server, app_id, request).await?;
        api.take(server, "backend:request_read", 1, api.app.max_read_requests).await?;
        Ok(api)
    }

    async fn take(&mut self, server: &Server, key: &str, points: usize, limit: i64) -> Result<(), Failure> {
        self.quota = match server.limiter.consume(&self.app.id, key, points, limit).await {
            Verdict::Unlimited => None,
            Verdict::Allowed(quota) => Some(quota),
            Verdict::Exceeded => return Err(Failure::new(StatusCode::TOO_MANY_REQUESTS, "Too many requests.")),
        };
        Ok(())
    }

    fn reply(&self, server: &Server, body: String) -> Reply {
        if let Some(metrics) = server.metrics.app(&self.app.id) {
            metrics.http(self.body.len(), body.len());
        }
        let mut reply = json_reply(StatusCode::OK, body);
        if let Some(Quota { limit, remaining, retry_after }) = self.quota {
            let headers = reply.headers_mut();
            let mut set = |name, value: String| {
                headers.insert(HeaderName::from_static(name), HeaderValue::from_str(&value).expect("numbers are valid"))
            };
            set("retry-after", retry_after.to_string());
            set("x-ratelimit-limit", limit.to_string());
            set("x-ratelimit-remaining", remaining.to_string());
        }
        reply
    }
}

/// Subscribers of each channel, on all nodes.
pub async fn channel_counts(server: &Server, app_id: &str) -> HashMap<String, usize> {
    let mut counts = server.existing_namespace(app_id).map(|ns| ns.channel_counts()).unwrap_or_default();
    if let Some(cluster) = &server.cluster {
        for (channel, count) in cluster.channel_counts(app_id).await {
            *counts.entry(channel).or_default() += count;
        }
    }
    counts
}

async fn channels(server: &Server, api: Api) -> Result<Reply, Failure> {
    let counts = channel_counts(server, &api.app.id).await;
    let prefix = api.query.get("filter_by_prefix").map_or("", String::as_str);
    let channels: Map<String, Value> = counts
        .into_iter()
        .filter(|(channel, count)| *count > 0 && channel.starts_with(prefix))
        .map(|(channel, count)| (channel, json!({"subscription_count": count, "occupied": true})))
        .collect();
    Ok(api.reply(server, json!({"channels": channels}).to_string()))
}

pub async fn members(server: &Server, app_id: &str, channel: &str) -> namespace::Members {
    let mut members = server.existing_namespace(app_id).map(|ns| ns.members(channel)).unwrap_or_default();
    if let Some(cluster) = &server.cluster {
        members.extend(cluster.members(app_id, channel).await);
    }
    members
}

async fn channel_info(server: &Server, api: Api, channel: &str) -> Result<Reply, Failure> {
    let app_id = &api.app.id;
    let mut count = server.existing_namespace(app_id).map_or(0, |ns| ns.subscribers(channel));
    if let Some(cluster) = &server.cluster {
        count += cluster.subscribers(app_id, channel).await;
    }
    let mut info = json!({"subscription_count": count, "occupied": count > 0});
    if util::is_presence_channel(channel) {
        info["user_count"] = match count {
            0 => 0.into(),
            _ => members(server, app_id, channel).await.len().into(),
        };
    }
    Ok(api.reply(server, info.to_string()))
}

async fn channel_users(server: &Server, api: Api, channel: &str) -> Result<Reply, Failure> {
    if !util::is_presence_channel(channel) {
        return Err(Failure::bad_request("The channel must be a presence channel."));
    }
    let with_info = api.query.get("with_user_info").is_some_and(|v| v == "1");
    let members = members(server, &api.app.id, channel).await;
    let users: Vec<Value> = members
        .into_values()
        .map(|member| match member.info.filter(|_| with_info) {
            Some(info) => {
                json!({"id": member.id, "user_info": serde_json::from_str::<Value>(info.get()).unwrap_or_default()})
            }
            None => json!({"id": member.id}),
        })
        .collect();
    Ok(api.reply(server, json!({"users": users}).to_string()))
}

#[derive(Deserialize)]
struct ApiEvent<'a> {
    #[serde(default)]
    name: Option<String>,
    #[serde(borrow, default)]
    data: Option<&'a RawValue>,
    #[serde(default)]
    channel: Option<String>,
    #[serde(default)]
    channels: Option<Vec<String>>,
    #[serde(default)]
    socket_id: Option<String>,
}

/// An event that passed all checks.
struct Event<'a> {
    name: String,
    data: &'a RawValue,
    channels: Vec<String>,
    socket_id: Option<String>,
}

fn incorrect() -> Failure {
    Failure::bad_request("The received data is incorrect")
}

impl<'a> ApiEvent<'a> {
    fn cost(&self) -> usize {
        self.channels.as_ref().map_or(1, Vec::len)
    }

    fn check(self, app: &App) -> Result<Event<'a>, Failure> {
        let channels = self.channels.or_else(|| Some(vec![self.channel.filter(|c| !c.is_empty())?]));
        let name = self.name.filter(|name| !name.is_empty());
        let data = self.data.filter(|data| !matches!(data.get(), "null" | "false" | "0" | r#""""#));
        let (Some(channels), Some(name), Some(data)) = (channels, name, data) else { return Err(incorrect()) };

        if channels.len() as i64 > app.max_event_channels {
            let limit = app.max_event_channels;
            return Err(Failure::bad_request(format!("Cannot broadcast to more than {limit} channels at once")));
        }
        if util::js_len(&name) as i64 > app.max_event_name_length {
            let limit = app.max_event_name_length;
            return Err(Failure::bad_request(format!("Event name is too long. Maximum allowed size is {limit}.")));
        }
        if util::exceeds_kb(Some(data), app.max_event_payload_kb) {
            let message = format!("The event data should be less than {} KB.", app.max_event_payload_kb);
            return Err(Failure::new(StatusCode::PAYLOAD_TOO_LARGE, message));
        }
        Ok(Event { name, data, channels, socket_id: self.socket_id })
    }
}

impl Event<'_> {
    async fn broadcast(&self, server: &Server, app: &App) {
        for channel in &self.channels {
            if let Some(debugger) = &server.debugger {
                let socket_id = self.socket_id.as_deref().unwrap_or_default();
                debugger.record(Entry { kind: "api_event", app: &app.id, socket_id, channel, event: &self.name, text: self.data.get() });
            }
            // Cached before it is sent, so that nobody joining in between can miss it.
            if util::is_caching_channel(channel) {
                let cached = to_json(&json!({"event": self.name, "data": self.data}));
                let ttl = server.options.channel_cache_ttl;
                server.cache.set(&Server::cache_key(&app.id, channel), cached, ttl).await;
            }
            let message = namespace::message(&self.name, channel, Some(self.data), None);
            server.send(&app.id, channel, &message, self.socket_id.as_deref());
        }
    }
}

/// Send the JSON of an event on behalf of the debugger, which is not limited in how many.
pub async fn send_event(server: &Server, app: &App, event: &str) -> Result<(), Failure> {
    let event: ApiEvent = serde_json::from_str(event).map_err(|_| incorrect())?;
    event.check(app)?.broadcast(server, app).await;
    Ok(())
}

async fn events(server: &Server, mut api: Api) -> Result<Reply, Failure> {
    let body = api.body.clone();
    let event: ApiEvent = serde_json::from_slice(&body).map_err(|_| incorrect())?;
    api.take(server, "backend:events", event.cost().max(1), api.app.max_backend_events).await?;
    event.check(&api.app)?.broadcast(server, &api.app).await;
    Ok(api.reply(server, r#"{"ok":true}"#.to_owned()))
}

async fn batch_events(server: &Server, mut api: Api) -> Result<Reply, Failure> {
    #[derive(Deserialize)]
    struct Batch<'a> {
        #[serde(borrow)]
        batch: Vec<ApiEvent<'a>>,
    }
    let body = api.body.clone();
    let Batch { batch } = serde_json::from_slice(&body).map_err(|_| incorrect())?;
    let cost = batch.iter().map(ApiEvent::cost).sum();
    api.take(server, "backend:events", cost, api.app.max_backend_events).await?;

    if batch.len() as i64 > api.app.max_event_batch_size {
        let limit = api.app.max_event_batch_size;
        return Err(Failure::bad_request(format!("Cannot batch-send more than {limit} messages at once")));
    }
    // All or nothing: one invalid event rejects the whole batch.
    let events = batch.into_iter().map(|e| e.check(&api.app)).collect::<Result<Vec<_>, _>>()?;
    for event in events {
        event.broadcast(server, &api.app).await;
    }
    Ok(api.reply(server, r#"{"ok":true}"#.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_the_pusher_docs_example() {
        // https://pusher.com/docs/channels/library_auth_reference/rest-api/#worked-authentication-example
        let app = json!({"id": "3", "key": "278d425bdf160c739803", "secret": "7ad3773142a6692b25b8"});
        let app = App::from_value(&app, &crate::app::tests::defaults()).unwrap();
        let body = br#"{"name":"foo","channels":["project-3"],"data":"{\"some\":\"data\"}"}"#;
        let query = "auth_key=278d425bdf160c739803&auth_timestamp=1353088179&auth_version=1.0&body_md5=ec365a775a4cd0599faeb73354201b6f&auth_signature=da454824c97ba181a32ccc17a72625ba02771f50b50e1e7430e47a1f3f457e6c";
        let query = parse_query(query);
        assert!(signature_is_valid(&app, "POST", "/apps/3/events", &query, body));
        assert!(!signature_is_valid(&app, "POST", "/apps/3/events", &query, b"{}"));
        assert!(!signature_is_valid(&app, "GET", "/apps/3/events", &query, body));
        assert!(!signature_is_valid(&app, "POST", "/apps/3/events", &BTreeMap::new(), body));
    }

    #[test]
    fn queries() {
        let q = parse_query("a=1&b=x%20y+z&a=2&c");
        assert_eq!((q["a"].as_str(), q["b"].as_str(), q["c"].as_str()), ("1,2", "x y z", ""));
    }
}
