//! Prometheus metrics, using the same metric names and labels as the original.

use dashmap::DashMap;
use serde_json::{Value, json};
use std::{
    fmt::Write,
    sync::{
        Arc,
        atomic::{AtomicI64, AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

/// prom-client's default buckets.
const BUCKETS: [f64; 11] = [0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0];

#[derive(Default)]
pub struct AppMetrics {
    connected: AtomicI64,
    new_connections: AtomicU64,
    new_disconnections: AtomicU64,
    ws_received_bytes: AtomicU64,
    ws_sent_bytes: AtomicU64,
    ws_received: AtomicU64,
    ws_sent: AtomicU64,
    http_received_bytes: AtomicU64,
    http_sent_bytes: AtomicU64,
    http_calls: AtomicU64,
    resolved: AtomicU64,
    unresolved: AtomicU64,
    requests_sent: AtomicU64,
    requests_received: AtomicU64,
    responses_received: AtomicU64,
    resolve_time_buckets: [AtomicU64; BUCKETS.len()],
    resolve_time_sum: AtomicU64,
    resolve_time_count: AtomicU64,
}

impl AppMetrics {
    pub fn connected(&self) {
        self.connected.fetch_add(1, Relaxed);
        self.new_connections.fetch_add(1, Relaxed);
    }
    pub fn disconnected(&self) {
        self.connected.fetch_sub(1, Relaxed);
        self.new_disconnections.fetch_add(1, Relaxed);
    }
    pub fn ws_received(&self, bytes: usize) {
        self.ws_received_bytes.fetch_add(bytes as u64, Relaxed);
        self.ws_received.fetch_add(1, Relaxed);
    }
    /// `messages` copies of a message of `bytes` each.
    pub fn ws_sent(&self, bytes: usize, messages: usize) {
        self.ws_sent_bytes.fetch_add((bytes * messages) as u64, Relaxed);
        self.ws_sent.fetch_add(messages as u64, Relaxed);
    }
    pub fn http(&self, received: usize, sent: usize) {
        self.http_received_bytes.fetch_add(received as u64, Relaxed);
        self.http_sent_bytes.fetch_add(sent as u64, Relaxed);
        self.http_calls.fetch_add(1, Relaxed);
    }
    pub fn node_request_sent(&self) {
        self.requests_sent.fetch_add(1, Relaxed);
    }
    pub fn node_request_received(&self) {
        self.requests_received.fetch_add(1, Relaxed);
    }
    pub fn node_response_received(&self) {
        self.responses_received.fetch_add(1, Relaxed);
    }
    pub fn node_request_resolved(&self, took: Duration, complete: bool) {
        if complete { &self.resolved } else { &self.unresolved }.fetch_add(1, Relaxed);
        let ms = took.as_millis() as u64;
        for (bound, bucket) in BUCKETS.iter().zip(&self.resolve_time_buckets) {
            if ms as f64 <= *bound {
                bucket.fetch_add(1, Relaxed);
            }
        }
        self.resolve_time_sum.fetch_add(ms, Relaxed);
        self.resolve_time_count.fetch_add(1, Relaxed);
    }
}

type Read = fn(&AppMetrics) -> f64;

/// (name, type, help, value)
const METRICS: &[(&str, &str, &str, Read)] = &[
    ("connected", "gauge", "The number of currently connected sockets.", |m| m.connected.load(Relaxed) as f64),
    ("new_connections_total", "counter", "Total amount of rustypusher connection requests.", |m| m.new_connections.load(Relaxed) as f64),
    ("new_disconnections_total", "counter", "Total amount of rustypusher disconnections.", |m| m.new_disconnections.load(Relaxed) as f64),
    ("socket_received_bytes", "counter", "Total amount of bytes that rustypusher received.", |m| m.ws_received_bytes.load(Relaxed) as f64),
    ("socket_transmitted_bytes", "counter", "Total amount of bytes that rustypusher transmitted.", |m| m.ws_sent_bytes.load(Relaxed) as f64),
    ("ws_messages_received_total", "counter", "The total amount of WS messages received from connections by the server.", |m| m.ws_received.load(Relaxed) as f64),
    ("ws_messages_sent_total", "counter", "The total amount of WS messages sent to the connections from the server.", |m| m.ws_sent.load(Relaxed) as f64),
    ("http_received_bytes", "counter", "Total amount of bytes that rustypusher's REST API received.", |m| m.http_received_bytes.load(Relaxed) as f64),
    ("http_transmitted_bytes", "counter", "Total amount of bytes that rustypusher's REST API sent back.", |m| m.http_sent_bytes.load(Relaxed) as f64),
    ("http_calls_received_total", "counter", "Total amount of received REST API calls.", |m| m.http_calls.load(Relaxed) as f64),
    ("horizontal_adapter_resolved_promises", "counter", "The total amount of promises that were fulfilled by other nodes.", |m| m.resolved.load(Relaxed) as f64),
    ("horizontal_adapter_uncomplete_promises", "counter", "The total amount of promises that were not fulfilled entirely by other nodes.", |m| m.unresolved.load(Relaxed) as f64),
    ("horizontal_adapter_sent_requests", "counter", "The total amount of sent requests to other nodes.", |m| m.requests_sent.load(Relaxed) as f64),
    ("horizontal_adapter_received_requests", "counter", "The total amount of received requests from other nodes.", |m| m.requests_received.load(Relaxed) as f64),
    ("horizontal_adapter_received_responses", "counter", "The total amount of received responses from other nodes.", |m| m.responses_received.load(Relaxed) as f64),
];

const RESOLVE_TIME: (&str, &str) =
    ("horizontal_adapter_resolve_time", "The average resolve time for requests to other nodes.");

pub struct Metrics {
    enabled: bool,
    prefix: String,
    port: u16,
    apps: DashMap<String, Arc<AppMetrics>>,
    started: Duration,
}

/// A sample: metric name suffix, labels and value.
type Sample = (&'static str, Vec<(&'static str, String)>, f64);

struct Family {
    name: String,
    kind: &'static str,
    help: &'static str,
    samples: Vec<Sample>,
}

impl Metrics {
    pub fn new(enabled: bool, prefix: &str, port: u16) -> Self {
        Self {
            enabled,
            prefix: prefix.to_owned(),
            port,
            apps: DashMap::new(),
            started: SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default(),
        }
    }

    /// `None` when metrics are disabled.
    pub fn app(&self, app_id: &str) -> Option<Arc<AppMetrics>> {
        self.enabled.then(|| match self.apps.get(app_id) {
            Some(metrics) => metrics.clone(),
            None => self.apps.entry(app_id.to_owned()).or_default().clone(),
        })
    }

    fn families(&self) -> Vec<Family> {
        let port = ("port", self.port.to_string());
        let mut apps: Vec<_> = self.apps.iter().map(|e| (e.key().clone(), e.value().clone())).collect();
        apps.sort_by(|a, b| a.0.cmp(&b.0));
        let labels = |app: &String| vec![("app_id", app.clone()), port.clone()];

        let mut families: Vec<Family> = METRICS
            .iter()
            .map(|(name, kind, help, read)| Family {
                name: format!("{}{name}", self.prefix),
                kind,
                help,
                samples: apps.iter().map(|(app, m)| ("", labels(app), read(m))).collect(),
            })
            .collect();

        let mut samples: Vec<Sample> = Vec::new();
        for (app, m) in apps.iter().filter(|(_, m)| m.resolve_time_count.load(Relaxed) > 0) {
            let count = m.resolve_time_count.load(Relaxed) as f64;
            let bounds = BUCKETS.iter().zip(&m.resolve_time_buckets).map(|(b, n)| (b.to_string(), n.load(Relaxed) as f64));
            for (bound, n) in bounds.chain([("+Inf".to_owned(), count)]) {
                let mut labels = labels(app);
                labels.insert(0, ("le", bound));
                samples.push(("_bucket", labels, n));
            }
            samples.push(("_sum", labels(app), m.resolve_time_sum.load(Relaxed) as f64));
            samples.push(("_count", labels(app), count));
        }
        let (name, help) = RESOLVE_TIME;
        families.push(Family { name: format!("{}{name}", self.prefix), kind: "histogram", help, samples });

        let usage = process_usage();
        for (name, kind, help, value) in [
            ("process_cpu_seconds_total", "counter", "Total user and system CPU time spent in seconds.", usage.cpu_seconds),
            ("process_resident_memory_bytes", "gauge", "Resident memory size in bytes.", usage.memory as f64),
            ("process_start_time_seconds", "gauge", "Start time of the process since unix epoch in seconds.", self.started.as_secs_f64()),
        ] {
            families.push(Family {
                name: format!("{}{name}", self.prefix),
                kind,
                help,
                samples: vec![("", vec![port.clone()], value)],
            });
        }
        families
    }

    pub fn as_text(&self) -> String {
        let mut out = String::new();
        for Family { name, kind, help, samples } in self.families() {
            let _ = writeln!(out, "# HELP {name} {help}\n# TYPE {name} {kind}");
            for (suffix, labels, value) in samples {
                let labels: Vec<_> = labels.iter().map(|(k, v)| format!("{k}=\"{}\"", escape(v))).collect();
                let _ = writeln!(out, "{name}{suffix}{{{}}} {value}", labels.join(","));
            }
            out.push('\n');
        }
        out
    }

    pub fn as_json(&self) -> Value {
        self.families()
            .into_iter()
            .map(|Family { name, kind, help, samples }| {
                let values: Vec<Value> = samples
                    .into_iter()
                    .map(|(suffix, labels, value)| {
                        let labels: serde_json::Map<_, _> =
                            labels.into_iter().map(|(k, v)| (k.to_owned(), Value::String(v))).collect();
                        match kind {
                            "histogram" => json!({"value": value, "labels": labels, "metricName": format!("{name}{suffix}")}),
                            _ => json!({"value": value, "labels": labels}),
                        }
                    })
                    .collect();
                json!({"help": help, "name": name, "type": kind, "values": values, "aggregator": "sum"})
            })
            .collect()
    }
}

fn escape(label: &str) -> String {
    label.replace('\\', "\\\\").replace('\n', "\\n").replace('"', "\\\"")
}

pub struct Usage {
    /// Resident memory of this process.
    pub memory: u64,
    /// Memory available to this process: the container limit if there is one, else the machine's.
    pub total: u64,
    cpu_seconds: f64,
}

pub fn process_usage() -> Usage {
    let pid = Pid::from_u32(std::process::id());
    let mut system = System::new();
    system.refresh_memory();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        false,
        ProcessRefreshKind::nothing().with_memory().with_cpu(),
    );
    let limit = system.cgroup_limits().map(|c| c.total_memory).filter(|t| *t > 0);
    let process = system.process(pid);
    Usage {
        memory: process.map_or(0, |p| p.memory()),
        total: limit.unwrap_or(u64::MAX).min(system.total_memory()).max(1),
        cpu_seconds: process.map_or(0.0, |p| p.accumulated_cpu_time() as f64 / 1000.0),
    }
}
