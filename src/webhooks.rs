//! Webhooks: collecting events, queueing them and delivering them.

use crate::{
    app::{App, Webhook, WebhookEvent, WebhookTarget},
    app_manager::By,
    config::{Options, QueueDriver},
    debugger::Entry,
    namespace::to_json,
    redis,
    server::Server,
    util::{hmac_hex, secure_eq},
};
use anyhow::{Context, Result};
use dashmap::DashMap;
use fred::{
    clients::Client,
    interfaces::StreamsInterface,
    types::Value as RedisValue,
};
use futures_util::future::join_all;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};
use serde_json::{Value, value::RawValue};
use std::{
    collections::HashMap,
    sync::{Arc, Weak},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::Semaphore;

const DELIVERY_TIMEOUT: Duration = Duration::from_secs(30);
/// Concurrent jobs per app with the sync driver. A burst of events must not flood the app's
/// endpoint with connections, and a slow endpoint must not delay the webhooks of other apps.
const JOBS_PER_APP: usize = 50;
/// Waits before trying again when no connection could be made.
const RETRIES: [Duration; 3] = [Duration::from_millis(250), Duration::from_secs(1), Duration::from_secs(4)];
/// A job that was picked up this long ago belongs to a worker that died. Must exceed the timeout.
const ABANDONED_AFTER_MS: u64 = 90_000;
/// The original runs one worker for each of its six queues; `concurrency` applies to each.
const ORIGINAL_QUEUES: usize = 6;

#[derive(Serialize)]
pub struct EventData<'a> {
    pub name: &'static str,
    pub channel: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<&'a RawValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub socket_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<&'a Value>,
}

impl<'a> EventData<'a> {
    pub fn new(event: WebhookEvent, channel: &'a str) -> Self {
        Self { name: event.name(), channel, event: None, data: None, socket_id: None, user_id: None }
    }
}

/// A queued delivery, in the format soketi puts on its queues.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub app_key: String,
    pub app_id: String,
    payload: Box<RawValue>,
    original_pusher_signature: String,
}

#[derive(Serialize, Deserialize)]
struct Payload {
    time_ms: u64,
    events: Vec<Box<RawValue>>,
}

enum Queue {
    Sync,
    Redis { client: Client, key: String },
    #[cfg(feature = "aws")]
    Sqs(crate::aws::JobQueue),
}

pub struct Webhooks {
    queue: Queue,
    http: reqwest::Client,
    batching: Option<Duration>,
    /// Events per app, waiting for their batch to be sent.
    batches: DashMap<String, Vec<Box<RawValue>>>,
    /// Per app, for the sync driver. Never removed, as there are only as many as apps.
    permits: DashMap<String, Arc<Semaphore>>,
    processes_queues: bool,
}

impl Webhooks {
    pub async fn connect(o: &Options) -> Result<Self> {
        let queue = match o.queue {
            QueueDriver::Sync => Queue::Sync,
            QueueDriver::Redis => Queue::Redis {
                client: redis::connect(&o.queue_redis).await?,
                key: format!("{}rustypusher:webhooks", o.queue_redis.key_prefix),
            },
            #[cfg(feature = "aws")]
            QueueDriver::Sqs => Queue::Sqs(crate::aws::JobQueue::connect(&o.aws).await?),
            #[cfg(not(feature = "aws"))]
            QueueDriver::Sqs => anyhow::bail!("this build does not include the `aws` feature needed for SQS"),
        };
        if o.queue == QueueDriver::Sync && !o.processes_queues {
            tracing::warn!("webhooks are never sent in `server` mode with the `sync` queue; use `redis` or `sqs`");
        }
        Ok(Self {
            queue,
            http: reqwest::Client::builder().timeout(DELIVERY_TIMEOUT).build()?,
            batching: o.webhook_batching,
            batches: DashMap::new(),
            permits: DashMap::new(),
            processes_queues: o.processes_queues,
        })
    }

    /// Start consuming the queue, if this node should.
    pub async fn work(&self, o: &Options, server: &Arc<Server>) -> Result<()> {
        if !self.processes_queues {
            return Ok(());
        }
        match &self.queue {
            Queue::Sync => {}
            Queue::Redis { client, key } => {
                // The stream is created along with the group, so this is safe on an empty server.
                let created: Result<(), _> = client.xgroup_create(key, GROUP, "0", true).await;
                if let Err(error) = created
                    && !error.details().starts_with("BUSYGROUP")
                {
                    return Err(error).context("cannot create the webhook queue in Redis");
                }
                let worker = RedisWorker {
                    reader: redis::connect_blocking(&o.queue_redis).await?,
                    client: client.clone(),
                    key: key.clone(),
                    consumer: uuid::Uuid::new_v4().to_string(),
                    concurrency: o.queue_concurrency * ORIGINAL_QUEUES,
                    server: Arc::downgrade(server),
                };
                tokio::spawn(worker.run());
            }
            #[cfg(feature = "aws")]
            Queue::Sqs(queue) => queue.work(server),
        }
        Ok(())
    }

    /// Queue an event if any webhook of the app asks for it.
    pub fn send(&self, server: &Arc<Server>, app: &Arc<App>, event: WebhookEvent, data: EventData) {
        if !app.wants(event) {
            return;
        }
        let data = serde_json::value::to_raw_value(&data).expect("plain data always serializes");

        let Some(delay) = self.batching else {
            return self.enqueue(server, app, vec![data]);
        };
        let mut batch = self.batches.entry(app.id.clone()).or_default();
        batch.push(data);
        if batch.len() == 1 {
            // The first event of a batch starts its timer.
            let (server, app) = (server.clone(), app.clone());
            tokio::spawn(async move {
                tokio::time::sleep(delay).await;
                if let Some((_, events)) = server.webhooks.batches.remove(&app.id) {
                    server.webhooks.enqueue(&server, &app, events);
                }
            });
        }
    }

    fn enqueue(&self, server: &Arc<Server>, app: &App, events: Vec<Box<RawValue>>) {
        let time_ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
        let payload = serde_json::value::to_raw_value(&Payload { time_ms, events }).expect("plain data always serializes");
        let job = Job {
            original_pusher_signature: hmac_hex(&app.secret, payload.get().as_bytes()),
            app_key: app.key.clone(),
            app_id: app.id.clone(),
            payload,
        };
        let server = server.clone();

        match &self.queue {
            Queue::Sync if !self.processes_queues => {}
            Queue::Sync => {
                let permits = self.permits.entry(app.id.clone()).or_insert_with(|| Arc::new(Semaphore::new(JOBS_PER_APP))).clone();
                tokio::spawn(async move {
                    let _permit = permits.acquire().await;
                    server.webhooks.process(&server, &job).await;
                });
            }
            Queue::Redis { client, key } => {
                let (client, key) = (client.clone(), key.clone());
                tokio::spawn(async move {
                    let added: Result<(), _> = client.xadd(key, false, None, "*", ("job", to_json(&job))).await;
                    if let Err(error) = added {
                        tracing::error!(%error, "cannot queue a webhook in Redis");
                    }
                });
            }
            #[cfg(feature = "aws")]
            Queue::Sqs(queue) => queue.push(job),
        }
    }

    /// Deliver a job to every webhook of its app that accepts at least one of the events.
    pub async fn process(&self, server: &Server, job: &Job) {
        let app = match server.find_app(By::Key, &job.app_key).await {
            Ok(Some(app)) => app,
            Ok(None) => return,
            Err(error) => return tracing::error!(%error, "cannot load the app of a webhook"),
        };
        let body = job.payload.get();
        // Someone with access to the queue must not be able to forge webhooks.
        if !secure_eq(&hmac_hex(&app.secret, body.as_bytes()), &job.original_pusher_signature) {
            return tracing::warn!(app = app.id, "ignoring a queued webhook with an invalid signature");
        }
        let Ok(payload) = serde_json::from_str::<Payload>(body) else { return };

        join_all(app.webhooks.iter().map(|webhook| async {
            let Some((body, signature)) = select(webhook, &app, &payload, body, &job.original_pusher_signature) else {
                return;
            };
            let content = server.debugger.is_some().then(|| body.clone());
            let result = self.deliver(webhook, &app, body, &signature).await;
            if let Err(error) = &result {
                tracing::warn!(app = app.id, "webhook could not be sent: {error:#}");
            }
            if let (Some(debugger), Some(body)) = (&server.debugger, content) {
                let event = match &webhook.target {
                    WebhookTarget::Url(url) => url,
                    WebhookTarget::Lambda { function, .. } => function,
                };
                match result {
                    Ok(()) => debugger.record(Entry { kind: "webhook", app: &app.id, event, text: &body, ..Default::default() }),
                    Err(error) => {
                        let text = format!("{error:#}\n{body}");
                        debugger.record(Entry { kind: "webhook_error", app: &app.id, event, text: &text, ..Default::default() });
                    }
                }
            }
        }))
        .await;
    }

    async fn deliver(&self, webhook: &Webhook, app: &App, body: String, signature: &str) -> Result<()> {
        let mut headers = vec![
            ("Accept".to_owned(), "application/json".to_owned()),
            ("Content-Type".to_owned(), "application/json".to_owned()),
            ("User-Agent".to_owned(), format!("rustypusher-webhooks/1.0 (Process: {})", std::process::id())),
        ];
        // Custom headers may replace the ones above but never the ones below.
        headers.extend(webhook.headers.iter().cloned());
        headers.push(("X-Pusher-Key".to_owned(), app.key.clone()));
        headers.push(("X-Pusher-Signature".to_owned(), signature.to_owned()));

        match &webhook.target {
            WebhookTarget::Url(url) => {
                let mut map = HeaderMap::new();
                for (name, value) in &headers {
                    map.insert(
                        HeaderName::from_bytes(name.as_bytes()).with_context(|| format!("invalid header name `{name}`"))?,
                        HeaderValue::from_str(value).with_context(|| format!("invalid value for header `{name}`"))?,
                    );
                }
                // Only retried when nothing can have been delivered, so never sent twice.
                let request = self.http.post(url).headers(map).body(body);
                let mut response = request.try_clone().context("a streamed body")?.send().await;
                for delay in RETRIES {
                    if !response.as_ref().is_err_and(reqwest::Error::is_connect) {
                        break;
                    }
                    tokio::time::sleep(delay).await;
                    response = request.try_clone().context("a streamed body")?.send().await;
                }
                response?.error_for_status()?;
            }
            #[cfg(feature = "aws")]
            WebhookTarget::Lambda { function, is_async, region, client_options } => {
                let headers: HashMap<_, _> = headers.into_iter().collect();
                let event = format!(r#"{{"payload":{body},"headers":{}}}"#, to_json(&headers));
                crate::aws::invoke_lambda(function, *is_async, region, client_options, event).await?;
            }
            #[cfg(not(feature = "aws"))]
            WebhookTarget::Lambda { .. } => anyhow::bail!("this build does not include the `aws` feature"),
        }
        tracing::debug!(app = app.id, "webhook sent");
        Ok(())
    }
}

/// Keep the events this webhook accepts. The body is only rebuilt and signed again when some were
/// filtered out.
fn select(webhook: &Webhook, app: &App, payload: &Payload, body: &str, signature: &str) -> Option<(String, String)> {
    #[derive(Deserialize)]
    struct Head {
        name: String,
        channel: String,
    }
    let accepted: Vec<_> = payload
        .events
        .iter()
        .filter(|e| serde_json::from_str::<Head>(e.get()).is_ok_and(|e| webhook.accepts(&e.name, &e.channel)))
        .cloned()
        .collect();
    if accepted.is_empty() {
        return None;
    }
    if accepted.len() == payload.events.len() {
        return Some((body.to_owned(), signature.to_owned()));
    }
    let body = to_json(&Payload { time_ms: payload.time_ms, events: accepted });
    let signature = hmac_hex(&app.secret, body.as_bytes());
    Some((body, signature))
}

const GROUP: &str = "workers";

/// Consumes the Redis stream. A job is only removed after its delivery was attempted, so jobs of a
/// crashed worker are picked up by another one.
struct RedisWorker {
    reader: Client,
    client: Client,
    key: String,
    consumer: String,
    concurrency: usize,
    server: Weak<Server>,
}

type StreamEntry = (String, HashMap<String, String>);

impl RedisWorker {
    async fn run(self) {
        let permits = Arc::new(Semaphore::new(self.concurrency));
        let mut next_claim = tokio::time::Instant::now();
        loop {
            // Never take more jobs than can be started immediately.
            let Ok(first) = permits.clone().acquire_owned().await else { return };
            let free = 1 + permits.available_permits();

            let entries = if tokio::time::Instant::now() >= next_claim {
                next_claim = tokio::time::Instant::now() + Duration::from_secs(30);
                self.claim(free).await
            } else {
                self.read(free).await
            };
            let entries = match entries {
                Ok(entries) => entries,
                Err(error) => {
                    tracing::error!("cannot read the webhook queue: {error:#}");
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue;
                }
            };
            drop(first);

            for (id, fields) in entries {
                let Ok(permit) = permits.clone().acquire_owned().await else { return };
                let Some(server) = self.server.upgrade() else { return };
                let (client, key) = (self.client.clone(), self.key.clone());
                tokio::spawn(async move {
                    let _permit = permit;
                    match fields.get("job").and_then(|text| serde_json::from_str::<Job>(text).ok()) {
                        Some(job) => server.webhooks.process(&server, &job).await,
                        None => tracing::warn!(id, "dropping an unreadable webhook job"),
                    }
                    let done: Result<(), fred::error::Error> = async {
                        let () = client.xack(&key, GROUP, id.as_str()).await?;
                        client.xdel(&key, id.as_str()).await
                    }
                    .await;
                    if let Err(error) = done {
                        tracing::error!(%error, "cannot remove a finished webhook job");
                    }
                });
            }
        }
    }

    async fn read(&self, count: usize) -> Result<Vec<StreamEntry>> {
        let reply: RedisValue = self
            .reader
            .xreadgroup(GROUP, &self.consumer, Some(count as u64), Some(2_000), false, self.key.as_str(), ">")
            .await?;
        if reply.is_null() {
            return Ok(Vec::new());
        }
        let mut streams: HashMap<String, Vec<StreamEntry>> = reply.flatten_array_values(1).convert()?;
        Ok(streams.remove(&self.key).unwrap_or_default())
    }

    async fn claim(&self, count: usize) -> Result<Vec<StreamEntry>> {
        let (_, entries): (String, Vec<StreamEntry>) = self
            .client
            .xautoclaim_values(&self.key, GROUP, &self.consumer, ABANDONED_AFTER_MS, "0-0", Some(count as u64), false)
            .await?;
        Ok(entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn filtered_batches_are_signed_again() {
        let app = App::from_value(
            &json!({"id": "a", "key": "k", "secret": "s", "webhooks": [
                {"url": "http://a", "event_types": ["member_added"]},
                {"url": "http://b", "event_types": ["member_added", "channel_vacated"]},
                {"url": "http://c", "event_types": ["client_event"]},
            ]}),
            &crate::app::tests::defaults(),
        )
        .unwrap();
        let body = r#"{"time_ms":1,"events":[{"name":"member_added","channel":"c","user_id":"1"},{"name":"channel_vacated","channel":"c"}]}"#;
        let payload: Payload = serde_json::from_str(body).unwrap();
        let pick = |i: usize| select(&app.webhooks[i], &app, &payload, body, "original");

        let (only_added, signature) = pick(0).unwrap();
        assert_eq!(only_added, r#"{"time_ms":1,"events":[{"name":"member_added","channel":"c","user_id":"1"}]}"#);
        assert_eq!(signature, hmac_hex("s", only_added.as_bytes()));
        assert_eq!(pick(1).unwrap(), (body.to_owned(), "original".to_owned()));
        assert!(pick(2).is_none());
    }
}
