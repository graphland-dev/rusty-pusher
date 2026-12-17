//! The debugger: a web page showing what happens on this server, as it happens.
//!
//! Nothing is recorded unless it is enabled. Everything the page shows requires the password, because
//! it includes the messages of private channels.

use crate::{
    app_manager::By,
    http::{self, Failure, Reply},
    server::Server,
    util,
};
use http_body_util::{BodyExt, Limited};
use hyper::{
    Method, Request, StatusCode,
    body::Incoming,
    header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, HeaderValue, LOCATION, REFERRER_POLICY},
};
use percent_encoding::percent_decode;
use serde::{Deserialize, Serialize};
use serde_json::{json, value::RawValue};
use std::{
    collections::VecDeque,
    sync::{Mutex, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::watch;

const MAX_ENTRIES: usize = 1000;
/// Longer texts are cut off, which bounds the memory used to about 10 MB.
const MAX_TEXT: usize = 10 * 1024;
const MAX_REQUEST: usize = 1024 * 1024;
/// How long a request waits for something to happen. Shorter than the timeouts of common proxies.
const POLL: Duration = Duration::from_secs(20);
/// Collects bursts into one answer.
const PAUSE: Duration = Duration::from_millis(100);

const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src data:; connect-src 'self'; \
                   form-action 'none'; base-uri 'none'; frame-ancestors 'none'";

/// Something that happened. Empty fields are left out.
#[derive(Default, Serialize)]
pub struct Entry<'a> {
    pub kind: &'static str,
    pub app: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub socket_id: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub channel: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub event: &'a str,
    /// The data of an event, or an explanation.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub text: &'a str,
}

#[derive(Serialize)]
struct Recorded<'a> {
    id: u64,
    time: u64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    cut: bool,
    #[serde(flatten)]
    entry: Entry<'a>,
}

pub struct Debugger {
    password: String,
    /// Tells the page that the server was restarted, and numbering with it.
    run: String,
    log: Mutex<VecDeque<(u64, Box<RawValue>)>>,
    last: watch::Sender<u64>,
}

impl Debugger {
    pub fn new(password: &str) -> Self {
        let password = match password {
            "" => {
                let password = uuid::Uuid::new_v4().simple().to_string();
                tracing::info!("the password for the debugger is {password}");
                password
            }
            password => password.to_owned(),
        };
        Self {
            password,
            run: uuid::Uuid::new_v4().to_string(),
            log: Mutex::default(),
            last: watch::Sender::new(0),
        }
    }

    pub fn record(&self, mut entry: Entry) {
        let cut = entry.text.len() > MAX_TEXT;
        if cut {
            entry.text = &entry.text[..entry.text.floor_char_boundary(MAX_TEXT)];
        }
        let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;

        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        let id = log.back().map_or(1, |(id, _)| id + 1);
        let entry = serde_json::value::to_raw_value(&Recorded { id, time, cut, entry }).expect("plain data always serializes");
        if log.len() == MAX_ENTRIES {
            log.pop_front();
        }
        log.push_back((id, entry));
        self.last.send_replace(id);
    }

    /// What happened after entry `after`, waiting for it if necessary.
    async fn read(&self, after: u64) -> String {
        let mut last = self.last.subscribe();
        if *last.borrow() <= after && tokio::time::timeout(POLL, last.wait_for(|id| *id > after)).await.is_ok() {
            tokio::time::sleep(PAUSE).await;
        }
        let log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        let entries: Vec<_> = log.iter().skip_while(|(id, _)| *id <= after).map(|(_, entry)| entry).collect();
        http::to_json(&json!({"run": self.run, "last": *self.last.borrow(), "entries": entries}))
    }

    fn allows(&self, request: &Request<Incoming>) -> bool {
        // Browsers do not let other websites send this header, so they cannot abuse a signed in user.
        let Some(given) = request.headers().get("x-debugger-password") else { return false };
        let given = percent_decode(given.as_bytes()).decode_utf8_lossy();
        util::secure_eq(&util::hmac_hex(&self.run, given.as_bytes()), &util::hmac_hex(&self.run, self.password.as_bytes()))
    }
}

fn file(kind: &'static str, content: &'static str) -> Reply {
    let mut reply = http::text(StatusCode::OK, content);
    let headers = reply.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static(kind));
    headers.insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    reply
}

/// Answer a request below `/debugger`. `path` are the segments after that.
pub async fn route(server: &Server, path: &[&str], request: Request<Incoming>) -> Result<Reply, Failure> {
    let not_found = || Failure::new(StatusCode::NOT_FOUND, "Not found.");
    let debugger = server.debugger.as_ref().ok_or_else(not_found)?;
    let get = request.method() == Method::GET;

    match path {
        [] if get => return Ok(file("text/html; charset=utf-8", include_str!("debugger/index.html"))),
        [""] if get => {
            // The page refers to its files relative to `/debugger`, to work with any path prefix.
            let mut reply = http::text(StatusCode::FOUND, "");
            reply.headers_mut().insert(LOCATION, HeaderValue::from_static("../debugger"));
            return Ok(reply);
        }
        ["app.js"] if get => return Ok(file("text/javascript; charset=utf-8", include_str!("debugger/app.js"))),
        ["style.css"] if get => return Ok(file("text/css; charset=utf-8", include_str!("debugger/style.css"))),
        _ => {}
    }

    if !debugger.allows(&request) {
        return Err(Failure::new(StatusCode::UNAUTHORIZED, "The password is wrong."));
    }
    let query = http::parse_query(request.uri().query().unwrap_or_default());
    let param = |name: &str| query.get(name).map_or("", String::as_str);

    let body = match path {
        ["api", "log"] if get => debugger.read(param("after").parse().unwrap_or(0)).await,
        ["api", "apps"] if get => apps(server).await,
        ["api", "channels"] if get => {
            let counts = http::channel_counts(server, param("app")).await;
            let mut channels: Vec<_> = counts.into_iter().filter(|(_, count)| *count > 0).collect();
            channels.sort();
            json!({"channels": channels}).to_string()
        }
        ["api", "members"] if get => {
            let members = http::members(server, param("app"), param("channel")).await;
            let members: Vec<_> = members.into_values().map(|m| json!({"id": m.id, "info": m.info})).collect();
            json!({"members": members}).to_string()
        }
        ["api", "events"] if request.method() == Method::POST => send(server, request).await?,
        _ => return Err(not_found()),
    };
    let mut reply = http::json_reply(StatusCode::OK, body);
    reply.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(reply)
}

/// The configured apps, and those that had a connection since the server started.
async fn apps(server: &Server) -> String {
    let mut apps = Vec::new();
    for id in server.known_apps() {
        let here = server.existing_namespace(&id).map_or(0, |ns| ns.connections());
        let elsewhere = match &server.cluster {
            Some(cluster) => cluster.connections(&id).await,
            None => 0,
        };
        apps.push(json!({"id": id, "connections": here + elsewhere}));
    }
    json!({"apps": apps}).to_string()
}

async fn send(server: &Server, request: Request<Incoming>) -> Result<String, Failure> {
    #[derive(Deserialize)]
    struct Message<'a> {
        app: String,
        #[serde(borrow)]
        event: &'a RawValue,
    }
    let incorrect = || Failure::bad_request("The received data is incorrect.");
    let body = Limited::new(request.into_body(), MAX_REQUEST).collect().await.map_err(|_| incorrect())?.to_bytes();
    let Message { app, event } = serde_json::from_slice(&body).map_err(|_| incorrect())?;
    let Some(app) = server.find_app(By::Id, &app).await? else {
        return Err(Failure::new(StatusCode::NOT_FOUND, format!("The app {app} could not be found.")));
    };
    http::send_event(server, &app, event.get()).await?;
    Ok(r#"{"ok":true}"#.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::sync::Arc;

    async fn read(debugger: &Debugger, after: u64) -> Value {
        serde_json::from_str(&debugger.read(after).await).unwrap()
    }

    #[tokio::test]
    async fn keeps_the_latest_entries() {
        let debugger = Debugger::new("secret");
        let long = "é".repeat(MAX_TEXT);
        for _ in 0..MAX_ENTRIES + 5 {
            debugger.record(Entry { kind: "api_event", app: "a", text: &long, ..Default::default() });
        }
        let log = read(&debugger, 0).await;
        assert_eq!(log["entries"].as_array().unwrap().len(), MAX_ENTRIES);
        assert_eq!((&log["entries"][0]["id"], &log["last"]), (&json!(6), &json!(MAX_ENTRIES + 5)));
        assert_eq!(log["entries"][0]["text"].as_str().unwrap().len(), MAX_TEXT);
        assert_eq!(log["entries"][0]["cut"], true);
        assert_eq!(read(&debugger, 1004).await["entries"].as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn waits_for_something_to_happen() {
        let debugger = Arc::new(Debugger::new("secret"));
        let waiting = tokio::spawn({
            let debugger = debugger.clone();
            async move { read(&debugger, 0).await }
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!waiting.is_finished());
        debugger.record(Entry { kind: "connected", app: "a", ..Default::default() });
        assert_eq!(waiting.await.unwrap()["entries"][0]["kind"], "connected");
    }
}
