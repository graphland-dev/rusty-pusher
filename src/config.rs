//! Configuration from a JSON file (dot notation or nested keys) and `RUSTYPUSHER_*` environment
//! variables, which soketi users may still call `SOKETI_*`. Environment variables win over the config file.

use crate::util::{truthy, value_to_f64, value_to_i64, value_to_string};
use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};
use std::time::Duration;

/// `RUSTYPUSHER_<name>` => option path. A trailing `!` marks text options, whose value must be kept
/// verbatim even when it looks like a number (an app id of `0123`, a numeric password, ...).
const ENV: &[(&str, &str)] = &[
    ("ADAPTER_DRIVER", "adapter.driver!"),
    ("ADAPTER_REDIS_PREFIX", "adapter.redis.prefix!"),
    ("ADAPTER_REDIS_CLUSTER_MODE", "adapter.redis.clusterMode"),
    ("ADAPTER_REDIS_REQUESTS_TIMEOUT", "adapter.redis.requestsTimeout"),
    ("ADAPTER_REDIS_SUB_OPTIONS", "adapter.redis.redisSubOptions"),
    ("ADAPTER_REDIS_PUB_OPTIONS", "adapter.redis.redisPubOptions"),
    ("ADAPTER_NATS_PREFIX", "adapter.nats.prefix!"),
    ("ADAPTER_NATS_SERVERS", "adapter.nats.servers"),
    ("ADAPTER_NATS_USER", "adapter.nats.user!"),
    ("ADAPTER_NATS_PASSWORD", "adapter.nats.pass!"),
    ("ADAPTER_NATS_TOKEN", "adapter.nats.token!"),
    ("ADAPTER_NATS_TIMEOUT", "adapter.nats.timeout"),
    ("ADAPTER_NATS_REQUESTS_TIMEOUT", "adapter.nats.requestsTimeout"),
    ("ADAPTER_NATS_NODES_NUMBER", "adapter.nats.nodesNumber"),
    ("APP_MANAGER_DRIVER", "appManager.driver!"),
    ("APP_MANAGER_CACHE_ENABLED", "appManager.cache.enabled"),
    ("APP_MANAGER_CACHE_TTL", "appManager.cache.ttl"),
    ("APP_MANAGER_DYNAMODB_TABLE", "appManager.dynamodb.table!"),
    ("APP_MANAGER_DYNAMODB_REGION", "appManager.dynamodb.region!"),
    ("APP_MANAGER_DYNAMODB_ENDPOINT", "appManager.dynamodb.endpoint!"),
    ("APP_MANAGER_MYSQL_TABLE", "appManager.mysql.table!"),
    ("APP_MANAGER_POSTGRES_TABLE", "appManager.postgres.table!"),
    ("CHANNEL_LIMITS_MAX_NAME_LENGTH", "channelLimits.maxNameLength"),
    ("CHANNEL_CACHE_TTL", "channelLimits.cacheTtl"),
    ("CACHE_DRIVER", "cache.driver!"),
    ("CACHE_REDIS_CLUSTER_MODE", "cache.redis.clusterMode"),
    ("CACHE_REDIS_OPTIONS", "cache.redis.redisOptions"),
    ("DEBUG", "debug"),
    ("DEBUGGER_ENABLED", "debugger.enabled"),
    ("DEBUGGER_PASSWORD", "debugger.password!"),
    ("DEFAULT_APP_ID", "appManager.array.apps.0.id!"),
    ("DEFAULT_APP_KEY", "appManager.array.apps.0.key!"),
    ("DEFAULT_APP_SECRET", "appManager.array.apps.0.secret!"),
    ("DEFAULT_APP_MAX_CONNS", "appManager.array.apps.0.maxConnections"),
    ("DEFAULT_APP_ENABLE_CLIENT_MESSAGES", "appManager.array.apps.0.enableClientMessages"),
    ("DEFAULT_APP_ENABLED", "appManager.array.apps.0.enabled"),
    ("DEFAULT_APP_MAX_BACKEND_EVENTS_PER_SEC", "appManager.array.apps.0.maxBackendEventsPerSecond"),
    ("DEFAULT_APP_MAX_CLIENT_EVENTS_PER_SEC", "appManager.array.apps.0.maxClientEventsPerSecond"),
    ("DEFAULT_APP_MAX_READ_REQ_PER_SEC", "appManager.array.apps.0.maxReadRequestsPerSecond"),
    ("DEFAULT_APP_USER_AUTHENTICATION", "appManager.array.apps.0.enableUserAuthentication"),
    ("DEFAULT_APP_WEBHOOKS", "appManager.array.apps.0.webhooks"),
    ("DB_POOLING_ENABLED", "databasePooling.enabled"),
    ("DB_POOLING_MIN", "databasePooling.min"),
    ("DB_POOLING_MAX", "databasePooling.max"),
    ("DB_MYSQL_HOST", "database.mysql.host!"),
    ("DB_MYSQL_PORT", "database.mysql.port"),
    ("DB_MYSQL_USERNAME", "database.mysql.user!"),
    ("DB_MYSQL_PASSWORD", "database.mysql.password!"),
    ("DB_MYSQL_DATABASE", "database.mysql.database!"),
    ("DB_POSTGRES_HOST", "database.postgres.host!"),
    ("DB_POSTGRES_PORT", "database.postgres.port"),
    ("DB_POSTGRES_USERNAME", "database.postgres.user!"),
    ("DB_POSTGRES_PASSWORD", "database.postgres.password!"),
    ("DB_POSTGRES_DATABASE", "database.postgres.database!"),
    ("DB_REDIS_HOST", "database.redis.host!"),
    ("DB_REDIS_PORT", "database.redis.port"),
    ("DB_REDIS_DB", "database.redis.db"),
    ("DB_REDIS_USERNAME", "database.redis.username!"),
    ("DB_REDIS_PASSWORD", "database.redis.password!"),
    ("DB_REDIS_KEY_PREFIX", "database.redis.keyPrefix!"),
    ("DB_REDIS_SENTINELS", "database.redis.sentinels"),
    ("DB_REDIS_SENTINEL_PASSWORD", "database.redis.sentinelPassword!"),
    ("DB_REDIS_CLUSTER_NODES", "database.redis.clusterNodes"),
    ("DB_REDIS_INSTANCE_NAME", "database.redis.name!"),
    ("EVENT_MAX_BATCH_SIZE", "eventLimits.maxBatchSize"),
    ("EVENT_MAX_CHANNELS_AT_ONCE", "eventLimits.maxChannelsAtOnce"),
    ("EVENT_MAX_NAME_LENGTH", "eventLimits.maxNameLength"),
    ("EVENT_MAX_SIZE_IN_KB", "eventLimits.maxPayloadInKb"),
    ("HOST", "host!"),
    ("HTTP_ACCEPT_TRAFFIC_MEMORY_THRESHOLD", "httpApi.acceptTraffic.memoryThreshold"),
    ("METRICS_ENABLED", "metrics.enabled"),
    ("METRICS_DRIVER", "metrics.driver!"),
    ("METRICS_HOST", "metrics.host!"),
    ("METRICS_PROMETHEUS_PREFIX", "metrics.prometheus.prefix!"),
    ("METRICS_SERVER_PORT", "metrics.port"),
    ("MODE", "mode!"),
    ("PORT", "port"),
    ("PATH_PREFIX", "pathPrefix!"),
    ("PRESENCE_MAX_MEMBER_SIZE", "presence.maxMemberSizeInKb"),
    ("PRESENCE_MAX_MEMBERS", "presence.maxMembersPerChannel"),
    ("QUEUE_DRIVER", "queue.driver!"),
    ("QUEUE_REDIS_CONCURRENCY", "queue.redis.concurrency"),
    ("QUEUE_REDIS_OPTIONS", "queue.redis.redisOptions"),
    ("QUEUE_REDIS_CLUSTER_MODE", "queue.redis.clusterMode"),
    ("QUEUE_SQS_REGION", "queue.sqs.region!"),
    ("QUEUE_SQS_CLIENT_OPTIONS", "queue.sqs.clientOptions"),
    ("QUEUE_SQS_URL", "queue.sqs.queueUrl!"),
    ("QUEUE_SQS_ENDPOINT", "queue.sqs.endpoint!"),
    ("QUEUE_SQS_PROCESS_BATCH", "queue.sqs.processBatch"),
    ("QUEUE_SQS_BATCH_SIZE", "queue.sqs.batchSize"),
    ("QUEUE_SQS_POLLING_WAIT_TIME_MS", "queue.sqs.pollingWaitTimeMs"),
    ("RATE_LIMITER_DRIVER", "rateLimiter.driver!"),
    ("RATE_LIMITER_REDIS_OPTIONS", "rateLimiter.redis.redisOptions"),
    ("RATE_LIMITER_REDIS_CLUSTER_MODE", "rateLimiter.redis.clusterMode"),
    ("SHUTDOWN_GRACE_PERIOD", "shutdownGracePeriod"),
    ("SSL_CERT", "ssl.certPath!"),
    ("SSL_KEY", "ssl.keyPath!"),
    ("SSL_PASS", "ssl.passphrase!"),
    ("SSL_CA", "ssl.caPath!"),
    ("USER_AUTHENTICATION_TIMEOUT", "userAuthenticationTimeout"),
    ("WEBHOOKS_BATCHING", "webhooks.batching.enabled"),
    ("WEBHOOKS_BATCHING_DURATION", "webhooks.batching.duration"),
];

fn defaults() -> Value {
    json!({
        "adapter": {
            "driver": "local",
            "redis": { "requestsTimeout": 5000, "prefix": "", "redisPubOptions": {}, "redisSubOptions": {}, "clusterMode": false },
            "nats": { "requestsTimeout": 5000, "prefix": "", "servers": ["127.0.0.1:4222"], "user": null, "pass": null, "token": null, "timeout": 10000, "nodesNumber": null },
        },
        "appManager": {
            "driver": "array",
            "cache": { "enabled": false, "ttl": -1 },
            "array": { "apps": [{
                "id": "app-id", "key": "app-key", "secret": "app-secret",
                "maxConnections": -1, "enableClientMessages": false, "enabled": true,
                "maxBackendEventsPerSecond": -1, "maxClientEventsPerSecond": -1, "maxReadRequestsPerSecond": -1,
                "webhooks": [],
            }] },
            "dynamodb": { "table": "apps", "region": "us-east-1", "endpoint": null },
            "mysql": { "table": "apps" },
            "postgres": { "table": "apps" },
        },
        "cache": { "driver": "memory", "redis": { "redisOptions": {}, "clusterMode": false } },
        "channelLimits": { "maxNameLength": 200, "cacheTtl": 3600 },
        "cors": {
            "origin": ["*"],
            "methods": ["GET", "POST", "PUT", "DELETE", "OPTIONS"],
            "allowedHeaders": ["Origin", "Content-Type", "X-Auth-Token", "X-Requested-With", "Accept", "Authorization", "X-CSRF-TOKEN", "XSRF-TOKEN", "X-Socket-Id"],
        },
        "debugger": { "enabled": false, "password": "" },
        "database": {
            "mysql": { "host": "127.0.0.1", "port": 3306, "user": "root", "password": "password", "database": "main" },
            "postgres": { "host": "127.0.0.1", "port": 5432, "user": "postgres", "password": "password", "database": "main" },
            "redis": { "host": "127.0.0.1", "port": 6379, "db": 0, "username": null, "password": null, "keyPrefix": "", "sentinels": null, "sentinelPassword": null, "name": "mymaster", "clusterNodes": [] },
        },
        "databasePooling": { "enabled": false, "min": 0, "max": 7 },
        "debug": false,
        "eventLimits": { "maxChannelsAtOnce": 100, "maxNameLength": 200, "maxPayloadInKb": 100, "maxBatchSize": 10 },
        "host": "0.0.0.0",
        "httpApi": { "requestLimitInMb": 100, "acceptTraffic": { "memoryThreshold": 85 } },
        "metrics": { "enabled": false, "driver": "prometheus", "host": "0.0.0.0", "prometheus": { "prefix": "rustypusher_" }, "port": 9601 },
        "mode": "full",
        "port": 6001,
        "pathPrefix": "",
        "presence": { "maxMembersPerChannel": 100, "maxMemberSizeInKb": 2 },
        "queue": {
            "driver": "sync",
            "redis": { "concurrency": 1, "redisOptions": {}, "clusterMode": false },
            "sqs": { "region": "us-east-1", "endpoint": null, "clientOptions": {}, "queueUrl": "", "processBatch": false, "batchSize": 1, "pollingWaitTimeMs": 0 },
        },
        "rateLimiter": { "driver": "local", "redis": { "redisOptions": {}, "clusterMode": false } },
        "shutdownGracePeriod": 3000,
        "ssl": { "certPath": "", "keyPath": "", "passphrase": "", "caPath": "" },
        "userAuthenticationTimeout": 30000,
        "webhooks": { "batching": { "enabled": false, "duration": 50 } },
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AdapterDriver { Local, Redis, Nats }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AppDriver { Array, Mysql, Postgres, Dynamodb }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StoreDriver { Memory, Redis }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum QueueDriver { Sync, Redis, Sqs }

#[derive(Clone, Debug)]
pub struct RedisOptions {
    pub host: String,
    pub port: u16,
    pub db: u8,
    pub username: Option<String>,
    pub password: Option<String>,
    pub key_prefix: String,
    pub sentinels: Vec<(String, u16)>,
    pub sentinel_password: Option<String>,
    pub master_name: String,
    pub cluster_nodes: Vec<(String, u16)>,
    pub cluster_mode: bool,
    pub tls: bool,
}

#[derive(Clone, Debug)]
pub struct SqlOptions {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub database: String,
    pub table: String,
    pub pool_min: u32,
    pub pool_max: u32,
}

#[derive(Clone, Debug)]
pub struct NatsOptions {
    pub servers: Vec<String>,
    pub user: Option<String>,
    pub pass: Option<String>,
    pub token: Option<String>,
    pub timeout: Duration,
    pub nodes_number: Option<usize>,
}

/// Only read by the AWS drivers, hence unused when they are compiled out.
#[derive(Clone, Debug)]
#[cfg_attr(not(feature = "aws"), allow(dead_code))]
pub struct AwsOptions {
    pub dynamodb_table: String,
    pub dynamodb_region: String,
    pub dynamodb_endpoint: Option<String>,
    pub sqs_region: String,
    pub sqs_endpoint: Option<String>,
    pub sqs_client_options: Value,
    pub sqs_queue_url: String,
    pub sqs_batch_size: i32,
    pub sqs_wait_seconds: i32,
}

/// Per-app limits used when the app itself does not define them.
#[derive(Clone, Debug)]
pub struct AppDefaults {
    pub max_presence_members: i64,
    pub max_presence_member_kb: f64,
    pub max_channel_name_length: i64,
    pub max_event_channels: i64,
    pub max_event_name_length: i64,
    pub max_event_payload_kb: f64,
    pub max_event_batch_size: i64,
}

#[derive(Clone, Debug)]
pub struct Options {
    pub debug: bool,
    /// Its password, which may be empty, when the debugger is enabled.
    pub debugger: Option<String>,
    pub host: String,
    pub port: u16,
    pub path_prefix: String,
    pub serves_requests: bool,
    pub processes_queues: bool,
    pub adapter: AdapterDriver,
    /// Prefix of the pub/sub channels shared by all nodes of a deployment.
    pub adapter_prefix: String,
    pub adapter_requests_timeout: Duration,
    pub adapter_redis_pub: RedisOptions,
    pub adapter_redis_sub: RedisOptions,
    pub nats: NatsOptions,
    pub app_driver: AppDriver,
    pub apps: Vec<Value>,
    pub app_cache_enabled: bool,
    pub app_cache_ttl: i64,
    pub app_defaults: AppDefaults,
    pub sql: SqlOptions,
    pub aws: AwsOptions,
    pub cache: StoreDriver,
    pub cache_redis: RedisOptions,
    pub channel_cache_ttl: i64,
    pub rate_limiter: StoreDriver,
    pub rate_limiter_redis: RedisOptions,
    pub queue: QueueDriver,
    pub queue_redis: RedisOptions,
    pub queue_concurrency: usize,
    pub webhook_batching: Option<Duration>,
    pub cors_origin: String,
    pub cors_methods: String,
    pub cors_headers: String,
    pub request_limit_bytes: usize,
    pub memory_threshold: f64,
    pub metrics_enabled: bool,
    pub metrics_host: String,
    pub metrics_port: u16,
    pub metrics_prefix: String,
    pub shutdown_grace: Duration,
    pub ssl_cert: String,
    pub ssl_key: String,
    pub user_auth_timeout: Duration,
}

/// Merge `value` at the dot-separated `path`. Objects are merged so that a nested config file keeps
/// the defaults it does not mention; everything else is replaced.
fn set(target: &mut Value, path: &str, value: Value) {
    let (head, rest) = match path.split_once('.') {
        Some((head, rest)) => (head, Some(rest)),
        None => (path, None),
    };

    let slot = match target {
        Value::Array(items) if head.parse::<usize>().is_ok_and(|i| i <= items.len()) => {
            let index: usize = head.parse().unwrap();
            if index == items.len() {
                items.push(Value::Null);
            }
            &mut items[index]
        }
        Value::Object(map) => map.entry(head).or_insert(Value::Null),
        other => {
            *other = Value::Object(Map::new());
            other.as_object_mut().unwrap().entry(head).or_insert(Value::Null)
        }
    };

    match (rest, value) {
        (Some(rest), value) => set(slot, rest, value),
        (None, Value::Object(map)) if slot.is_object() => {
            for (key, value) in map {
                // Nested keys are literal here, except that a dotted key keeps its usual meaning.
                set(slot, &key, value);
            }
        }
        (None, value) => *slot = value,
    }
}

struct Reader(Value);

impl Reader {
    fn get(&self, path: &str) -> &Value {
        path.split('.').fold(&self.0, |v, key| &v[key])
    }
    fn bool(&self, path: &str) -> bool {
        truthy(self.get(path))
    }
    fn opt(&self, path: &str) -> Option<String> {
        value_to_string(self.get(path)).filter(|s| !s.is_empty())
    }
    fn str(&self, path: &str) -> String {
        self.opt(path).unwrap_or_default()
    }
    fn f64(&self, path: &str) -> Result<f64> {
        value_to_f64(self.get(path)).with_context(|| format!("option `{path}` must be a number, got {}", self.get(path)))
    }
    fn i64(&self, path: &str) -> Result<i64> {
        Ok(self.f64(path)? as i64)
    }
    fn port(&self, path: &str) -> Result<u16> {
        u16::try_from(self.i64(path)?).with_context(|| format!("option `{path}` is not a valid port"))
    }
    fn millis(&self, path: &str) -> Result<Duration> {
        Ok(Duration::from_millis(self.i64(path)?.max(0) as u64))
    }
    fn list(&self, path: &str) -> String {
        match self.get(path) {
            Value::Array(items) => items.iter().filter_map(value_to_string).collect::<Vec<_>>().join(", "),
            other => value_to_string(other).unwrap_or_default(),
        }
    }

    /// `database.redis` with the component-specific ioredis options applied on top.
    fn redis(&self, overrides: &str, cluster_mode: &str) -> Result<RedisOptions> {
        let mut merged = self.get("database.redis").clone();
        if let Value::Object(map) = self.get(overrides) {
            for (key, value) in map {
                merged[key] = value.clone();
            }
        }
        let r = Reader(merged);
        Ok(RedisOptions {
            host: r.str("host"),
            port: r.port("port")?,
            db: u8::try_from(r.i64("db")?).context("option `database.redis.db` is out of range")?,
            username: r.opt("username"),
            password: r.opt("password"),
            key_prefix: r.str("keyPrefix"),
            sentinels: nodes(r.get("sentinels"), 26379),
            sentinel_password: r.opt("sentinelPassword"),
            master_name: r.str("name"),
            cluster_nodes: nodes(r.get("clusterNodes"), 6379),
            cluster_mode: self.bool(cluster_mode),
            tls: truthy(r.get("tls")),
        })
    }
}

/// `[{"host": "a", "port": 1}]` or `["a:1"]`.
fn nodes(value: &Value, default_port: u16) -> Vec<(String, u16)> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|node| match node {
            Value::String(s) => match s.rsplit_once(':') {
                Some((host, port)) => Some((host.to_owned(), port.parse().ok()?)),
                None => Some((s.clone(), default_port)),
            },
            node => Some((
                value_to_string(&node["host"])?,
                value_to_i64(&node["port"]).and_then(|p| p.try_into().ok()).unwrap_or(default_port),
            )),
        })
        .collect()
}

impl Options {
    pub fn load(config_path: Option<&str>) -> Result<Self> {
        let mut tree = defaults();

        if let Some(path) = config_path {
            let text = std::fs::read_to_string(path).with_context(|| format!("cannot read config file {path}"))?;
            let config: Map<String, Value> =
                serde_json::from_str(&text).with_context(|| format!("config file {path} is not a JSON object"))?;
            for (key, value) in config {
                set(&mut tree, &key, value);
            }
        }

        Self::apply_env(&mut tree, |name| std::env::var(name).ok());
        Self::from_tree(tree)
    }

    fn apply_env(tree: &mut Value, lookup: impl Fn(&str) -> Option<String>) {
        for (name, path) in ENV {
            let value = |prefix: &str| lookup(&format!("{prefix}_{name}")).filter(|v| !v.is_empty());
            let Some(raw) = value("RUSTYPUSHER").or_else(|| value("SOKETI")) else { continue };
            let (path, is_text) = match path.strip_suffix('!') {
                Some(path) => (path, true),
                None => (*path, false),
            };
            let value = match serde_json::from_str::<Value>(&raw) {
                Ok(Value::String(s)) => Value::String(s),
                Ok(Value::Null) | Err(_) => Value::String(raw),
                Ok(_) if is_text => Value::String(raw),
                Ok(value) => value,
            };
            set(tree, path, value);
        }
    }

    fn from_tree(tree: Value) -> Result<Self> {
        let r = Reader(tree);

        let adapter = match r.str("adapter.driver").as_str() {
            "local" => AdapterDriver::Local,
            "redis" => AdapterDriver::Redis,
            "nats" => AdapterDriver::Nats,
            "cluster" => bail!(
                "the `cluster` adapter is not supported. One rustypusher process already uses every CPU core, so use \
                 `local` on a single machine; use `redis` or `nats` to connect several machines"
            ),
            other => bail!("unknown adapter driver `{other}`"),
        };
        let store = |path: &str, memory: &str| match r.str(path).as_str() {
            "redis" => Ok(StoreDriver::Redis),
            driver if driver == memory => Ok(StoreDriver::Memory),
            "cluster" => bail!("`{path}` = `cluster` is not supported; use `redis` to share limits between nodes"),
            other => bail!("unknown `{path}` value `{other}`"),
        };
        let app_driver = match r.str("appManager.driver").as_str() {
            "array" => AppDriver::Array,
            "mysql" => AppDriver::Mysql,
            "postgres" => AppDriver::Postgres,
            "dynamodb" => AppDriver::Dynamodb,
            other => bail!("unknown app manager driver `{other}`"),
        };
        let queue = match r.str("queue.driver").as_str() {
            "sync" => QueueDriver::Sync,
            "redis" => QueueDriver::Redis,
            "sqs" => QueueDriver::Sqs,
            other => bail!("unknown queue driver `{other}`"),
        };
        let (serves_requests, processes_queues) = match r.str("mode").as_str() {
            "full" => (true, true),
            "server" => (true, false),
            "worker" => (false, true),
            other => bail!("unknown mode `{other}`, expected `full`, `server` or `worker`"),
        };
        if r.str("metrics.driver") != "prometheus" {
            bail!("unknown metrics driver `{}`", r.str("metrics.driver"));
        }

        let (ssl_cert, ssl_key) = (r.str("ssl.certPath"), r.str("ssl.keyPath"));
        if ssl_cert.is_empty() != ssl_key.is_empty() {
            bail!("`ssl.certPath` and `ssl.keyPath` must be set together");
        }
        if !r.str("ssl.passphrase").is_empty() {
            bail!("encrypted TLS keys are not supported; decrypt the key and unset `ssl.passphrase`");
        }
        if !r.str("ssl.caPath").is_empty() {
            bail!("`ssl.caPath` is not supported; append intermediate certificates to the `ssl.certPath` file");
        }

        let sql_base = if app_driver == AppDriver::Postgres { "postgres" } else { "mysql" };
        let sql = |key: &str| r.str(&format!("database.{sql_base}.{key}"));
        let pooling = r.bool("databasePooling.enabled");
        let servers = match r.get("adapter.nats.servers") {
            Value::Array(items) => items.iter().filter_map(value_to_string).collect(),
            other => value_to_string(other)
                .unwrap_or_default()
                .split(',')
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect(),
        };
        let adapter_path = if adapter == AdapterDriver::Nats { "adapter.nats" } else { "adapter.redis" };

        Ok(Self {
            debug: r.bool("debug"),
            debugger: (r.bool("debugger.enabled") && serves_requests).then(|| r.str("debugger.password")),
            host: r.str("host"),
            port: r.port("port")?,
            path_prefix: r.str("pathPrefix"),
            serves_requests,
            processes_queues,
            adapter,
            adapter_prefix: r.str(&format!("{adapter_path}.prefix")),
            adapter_requests_timeout: r.millis(&format!("{adapter_path}.requestsTimeout"))?,
            adapter_redis_pub: r.redis("adapter.redis.redisPubOptions", "adapter.redis.clusterMode")?,
            adapter_redis_sub: r.redis("adapter.redis.redisSubOptions", "adapter.redis.clusterMode")?,
            nats: NatsOptions {
                servers,
                user: r.opt("adapter.nats.user"),
                pass: r.opt("adapter.nats.pass"),
                token: r.opt("adapter.nats.token"),
                timeout: r.millis("adapter.nats.timeout")?,
                nodes_number: value_to_i64(r.get("adapter.nats.nodesNumber")).filter(|n| *n > 0).map(|n| n as usize),
            },
            app_driver,
            apps: match r.get("appManager.array.apps") {
                Value::Array(apps) => apps.clone(),
                _ => bail!("`appManager.array.apps` must be an array"),
            },
            app_cache_enabled: r.bool("appManager.cache.enabled"),
            app_cache_ttl: r.i64("appManager.cache.ttl")?,
            app_defaults: AppDefaults {
                max_presence_members: r.i64("presence.maxMembersPerChannel")?,
                max_presence_member_kb: r.f64("presence.maxMemberSizeInKb")?,
                max_channel_name_length: r.i64("channelLimits.maxNameLength")?,
                max_event_channels: r.i64("eventLimits.maxChannelsAtOnce")?,
                max_event_name_length: r.i64("eventLimits.maxNameLength")?,
                max_event_payload_kb: r.f64("eventLimits.maxPayloadInKb")?,
                max_event_batch_size: r.i64("eventLimits.maxBatchSize")?,
            },
            sql: SqlOptions {
                host: sql("host"),
                port: r.port(&format!("database.{sql_base}.port"))?,
                user: sql("user"),
                password: sql("password"),
                database: sql("database"),
                table: r.str(&format!("appManager.{sql_base}.table")),
                pool_min: if pooling { r.i64("databasePooling.min")?.max(0) as u32 } else { 0 },
                pool_max: if pooling { r.i64("databasePooling.max")?.max(1) as u32 } else { 10 },
            },
            aws: AwsOptions {
                dynamodb_table: r.str("appManager.dynamodb.table"),
                dynamodb_region: r.str("appManager.dynamodb.region"),
                dynamodb_endpoint: r.opt("appManager.dynamodb.endpoint"),
                sqs_region: r.str("queue.sqs.region"),
                sqs_endpoint: r.opt("queue.sqs.endpoint"),
                sqs_client_options: r.get("queue.sqs.clientOptions").clone(),
                sqs_queue_url: r.str("queue.sqs.queueUrl"),
                sqs_batch_size: r.i64("queue.sqs.batchSize")?.clamp(1, 10) as i32,
                sqs_wait_seconds: (r.i64("queue.sqs.pollingWaitTimeMs")? / 1000).clamp(0, 20) as i32,
            },
            cache: store("cache.driver", "memory")?,
            cache_redis: r.redis("cache.redis.redisOptions", "cache.redis.clusterMode")?,
            channel_cache_ttl: r.i64("channelLimits.cacheTtl")?,
            rate_limiter: store("rateLimiter.driver", "local")?,
            rate_limiter_redis: r.redis("rateLimiter.redis.redisOptions", "rateLimiter.redis.clusterMode")?,
            queue,
            queue_redis: r.redis("queue.redis.redisOptions", "queue.redis.clusterMode")?,
            queue_concurrency: r.i64("queue.redis.concurrency")?.max(1) as usize,
            webhook_batching: r
                .bool("webhooks.batching.enabled")
                .then(|| r.millis("webhooks.batching.duration"))
                .transpose()?,
            cors_origin: r.list("cors.origin"),
            cors_methods: r.list("cors.methods"),
            cors_headers: r.list("cors.allowedHeaders"),
            request_limit_bytes: (r.f64("httpApi.requestLimitInMb")? * 1024.0 * 1024.0) as usize,
            memory_threshold: r.f64("httpApi.acceptTraffic.memoryThreshold")?,
            metrics_enabled: r.bool("metrics.enabled"),
            metrics_host: r.str("metrics.host"),
            metrics_port: r.port("metrics.port")?,
            metrics_prefix: r.str("metrics.prometheus.prefix"),
            shutdown_grace: r.millis("shutdownGracePeriod")?,
            ssl_cert,
            ssl_key,
            user_auth_timeout: r.millis("userAuthenticationTimeout")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(file: Value, env: &[(&str, &str)]) -> Result<Options> {
        let mut tree = defaults();
        for (k, v) in file.as_object().unwrap().clone() {
            set(&mut tree, &k, v);
        }
        Options::apply_env(&mut tree, |name| {
            env.iter().find(|(k, _)| *k == name).map(|(_, v)| v.to_string())
        });
        Options::from_tree(tree)
    }

    #[test]
    fn dot_and_nested_keys_keep_unmentioned_defaults() {
        let o = load(
            json!({"port": 7000, "adapter": {"driver": "redis"}, "database.redis.host": "r1", "presence": {"maxMembersPerChannel": 5}}),
            &[],
        )
        .unwrap();
        assert_eq!((o.port, o.adapter), (7000, AdapterDriver::Redis));
        assert_eq!((o.adapter_redis_pub.host.as_str(), o.adapter_redis_pub.port), ("r1", 6379));
        assert_eq!(o.app_defaults.max_presence_members, 5);
        assert_eq!(o.app_defaults.max_presence_member_kb, 2.0);
    }

    #[test]
    fn env_wins_and_text_stays_verbatim() {
        let o = load(
            json!({"port": 7000}),
            &[
                ("RUSTYPUSHER_PORT", "7001"),
                ("RUSTYPUSHER_DEBUG", "1"),
                ("RUSTYPUSHER_DEFAULT_APP_ID", "0012345678901234567890"),
                ("RUSTYPUSHER_DEFAULT_APP_SECRET", "1e5"),
                ("RUSTYPUSHER_DB_REDIS_PASSWORD", "123456"),
                ("RUSTYPUSHER_DEFAULT_APP_ENABLE_CLIENT_MESSAGES", "true"),
                ("RUSTYPUSHER_DEFAULT_APP_WEBHOOKS", r#"[{"url":"http://x","event_types":["client_event"]}]"#),
                ("RUSTYPUSHER_CACHE_REDIS_OPTIONS", r#"{"host":"cache","tls":{}}"#),
                ("RUSTYPUSHER_HOST", ""),
            ],
        )
        .unwrap();
        assert_eq!((o.port, o.debug, o.host.as_str()), (7001, true, "0.0.0.0"));
        assert_eq!(o.apps[0]["id"], "0012345678901234567890");
        assert_eq!(o.apps[0]["secret"], "1e5");
        assert_eq!(o.apps[0]["key"], "app-key");
        assert_eq!(o.apps[0]["enableClientMessages"], true);
        assert_eq!(o.apps[0]["webhooks"][0]["url"], "http://x");
        assert_eq!(o.cache_redis.password.as_deref(), Some("123456"));
        assert_eq!((o.cache_redis.host.as_str(), o.cache_redis.tls), ("cache", true));
        assert_eq!((o.queue_redis.host.as_str(), o.queue_redis.tls), ("127.0.0.1", false));
    }

    #[test]
    fn accepts_the_environment_of_soketi() {
        let env = [("SOKETI_PORT", "7001"), ("SOKETI_HOST", "::1"), ("RUSTYPUSHER_HOST", "127.0.0.1")];
        let o = load(json!({}), &env).unwrap();
        assert_eq!((o.port, o.host.as_str()), (7001, "127.0.0.1"));
    }

    #[test]
    fn unsupported_settings_fail_loudly() {
        for bad in [
            json!({"adapter.driver": "cluster"}),
            json!({"rateLimiter.driver": "cluster"}),
            json!({"queue.driver": "nope"}),
            json!({"port": "abc"}),
            json!({"ssl.certPath": "a.pem"}),
        ] {
            assert!(load(bad.clone(), &[]).is_err(), "{bad}");
        }
    }
}
