//! The app (tenant) model. Apps come from config files, SQL rows, DynamoDB items or the cache, so
//! every field is accepted under its camelCase, PascalCase and snake_case names.

use crate::{
    config::AppDefaults,
    util::{truthy, value_to_f64, value_to_i64, value_to_string},
};
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WebhookEvent {
    ClientEvent,
    ChannelOccupied,
    ChannelVacated,
    MemberAdded,
    MemberRemoved,
    CacheMiss,
}

impl WebhookEvent {
    pub fn name(self) -> &'static str {
        match self {
            Self::ClientEvent => "client_event",
            Self::ChannelOccupied => "channel_occupied",
            Self::ChannelVacated => "channel_vacated",
            Self::MemberAdded => "member_added",
            Self::MemberRemoved => "member_removed",
            Self::CacheMiss => "cache_miss",
        }
    }
}

#[derive(Clone, Debug)]
#[cfg_attr(not(feature = "aws"), allow(dead_code))]
pub enum WebhookTarget {
    Url(String),
    Lambda { function: String, is_async: bool, region: String, client_options: Value },
}

#[derive(Clone, Debug)]
pub struct Webhook {
    pub target: WebhookTarget,
    pub event_types: Vec<String>,
    pub headers: Vec<(String, String)>,
    pub starts_with: Option<String>,
    pub ends_with: Option<String>,
}

impl Webhook {
    fn from_value(v: &Value) -> Option<Self> {
        let text = |v: &Value| value_to_string(v).filter(|s| !s.is_empty());
        let target = match (text(&v["url"]), text(&v["lambda_function"])) {
            (Some(url), _) => WebhookTarget::Url(url),
            (None, Some(function)) => WebhookTarget::Lambda {
                function,
                is_async: truthy(&v["lambda"]["async"]),
                region: text(&v["lambda"]["region"]).unwrap_or_else(|| "us-east-1".into()),
                client_options: v["lambda"]["client_options"].clone(),
            },
            (None, None) => return None,
        };
        Some(Self {
            target,
            event_types: v["event_types"].as_array()?.iter().filter_map(value_to_string).collect(),
            headers: v["headers"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(k, v)| Some((k.clone(), value_to_string(v)?)))
                .collect(),
            starts_with: text(&v["filter"]["channel_name_starts_with"]),
            ends_with: text(&v["filter"]["channel_name_ends_with"]),
        })
    }

    pub fn accepts(&self, event: &str, channel: &str) -> bool {
        self.event_types.iter().any(|t| t == event)
            && self.starts_with.as_ref().is_none_or(|p| channel.starts_with(p.as_str()))
            && self.ends_with.as_ref().is_none_or(|s| channel.ends_with(s.as_str()))
    }
}

#[derive(Debug)]
pub struct App {
    pub id: String,
    pub key: String,
    pub secret: String,
    pub max_connections: i64,
    pub enable_client_messages: bool,
    pub enabled: bool,
    pub max_backend_events: i64,
    pub max_client_events: i64,
    pub max_read_requests: i64,
    pub max_presence_members: i64,
    pub max_presence_member_kb: f64,
    pub max_channel_name_length: i64,
    pub max_event_channels: i64,
    pub max_event_name_length: i64,
    pub max_event_payload_kb: f64,
    pub max_event_batch_size: i64,
    pub enable_user_authentication: bool,
    pub webhooks: Vec<Arc<Webhook>>,
    raw_webhooks: Value,
}

impl App {
    /// `None` when the record lacks an id, key or secret: such an app must never be reachable with
    /// guessable fallback credentials.
    pub fn from_value(v: &Value, defaults: &AppDefaults) -> Option<Self> {
        // Like the original, empty values are ignored and the last matching name wins.
        let get = |names: &[&str]| {
            names
                .iter()
                .rev()
                .map(|name| &v[*name])
                .find(|v| !v.is_null() && v.as_str() != Some(""))
        };
        let int = |names: &[&str], default| get(names).and_then(value_to_i64).unwrap_or(default);
        let float = |names: &[&str], default| get(names).and_then(value_to_f64).unwrap_or(default);
        let flag = |names: &[&str], default| get(names).map_or(default, truthy);

        let raw_webhooks = match get(&["webhooks", "Webhooks"]) {
            Some(Value::String(text)) => serde_json::from_str(text).unwrap_or_default(),
            Some(other) => other.clone(),
            None => Value::Null,
        };

        Some(Self {
            id: get(&["id", "AppId"]).and_then(value_to_string)?,
            key: get(&["key", "AppKey"]).and_then(value_to_string)?,
            secret: get(&["secret", "AppSecret"]).and_then(value_to_string)?,
            max_connections: int(&["maxConnections", "MaxConnections", "max_connections"], -1),
            enable_client_messages: flag(&["enableClientMessages", "EnableClientMessages", "enable_client_messages"], false),
            enabled: flag(&["enabled", "Enabled"], true),
            max_backend_events: int(&["maxBackendEventsPerSecond", "MaxBackendEventsPerSecond", "max_backend_events_per_sec"], -1),
            max_client_events: int(&["maxClientEventsPerSecond", "MaxClientEventsPerSecond", "max_client_events_per_sec"], -1),
            max_read_requests: int(&["maxReadRequestsPerSecond", "MaxReadRequestsPerSecond", "max_read_req_per_sec"], -1),
            max_presence_members: int(
                &["maxPresenceMembersPerChannel", "MaxPresenceMembersPerChannel", "max_presence_members_per_channel"],
                defaults.max_presence_members,
            ),
            max_presence_member_kb: float(
                &["maxPresenceMemberSizeInKb", "MaxPresenceMemberSizeInKb", "max_presence_member_size_in_kb"],
                defaults.max_presence_member_kb,
            ),
            max_channel_name_length: int(
                &["maxChannelNameLength", "MaxChannelNameLength", "max_channel_name_length"],
                defaults.max_channel_name_length,
            ),
            max_event_channels: int(
                &["maxEventChannelsAtOnce", "MaxEventChannelsAtOnce", "max_event_channels_at_once"],
                defaults.max_event_channels,
            ),
            max_event_name_length: int(
                &["maxEventNameLength", "MaxEventNameLength", "max_event_name_length"],
                defaults.max_event_name_length,
            ),
            max_event_payload_kb: float(
                &["maxEventPayloadInKb", "MaxEventPayloadInKb", "max_event_payload_in_kb"],
                defaults.max_event_payload_kb,
            ),
            max_event_batch_size: int(
                &["maxEventBatchSize", "MaxEventBatchSize", "max_event_batch_size"],
                defaults.max_event_batch_size,
            ),
            enable_user_authentication: flag(
                &["enableUserAuthentication", "EnableUserAuthentication", "enable_user_authentication"],
                false,
            ),
            webhooks: raw_webhooks
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Webhook::from_value)
                .map(Arc::new)
                .collect(),
            raw_webhooks,
        })
    }

    /// The format soketi uses for apps stored in a shared Redis cache.
    pub fn to_json(&self) -> String {
        json!({
            "id": self.id,
            "key": self.key,
            "secret": self.secret,
            "maxConnections": self.max_connections,
            "enableClientMessages": self.enable_client_messages,
            "enabled": self.enabled,
            "maxBackendEventsPerSecond": self.max_backend_events,
            "maxClientEventsPerSecond": self.max_client_events,
            "maxReadRequestsPerSecond": self.max_read_requests,
            "webhooks": self.raw_webhooks,
            "maxPresenceMembersPerChannel": self.max_presence_members,
            "maxPresenceMemberSizeInKb": self.max_presence_member_kb,
            "maxChannelNameLength": self.max_channel_name_length,
            "maxEventChannelsAtOnce": self.max_event_channels,
            "maxEventNameLength": self.max_event_name_length,
            "maxEventPayloadInKb": self.max_event_payload_kb,
            "maxEventBatchSize": self.max_event_batch_size,
            "enableUserAuthentication": self.enable_user_authentication,
        })
        .to_string()
    }

    pub fn wants(&self, event: WebhookEvent) -> bool {
        self.webhooks.iter().any(|w| w.event_types.iter().any(|t| t == event.name()))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn defaults() -> AppDefaults {
        AppDefaults {
            max_presence_members: 100,
            max_presence_member_kb: 2.0,
            max_channel_name_length: 200,
            max_event_channels: 100,
            max_event_name_length: 200,
            max_event_payload_kb: 100.0,
            max_event_batch_size: 10,
        }
    }

    #[test]
    fn reads_sql_rows_and_survives_the_cache() {
        let row = json!({
            "id": 12, "key": "k", "secret": "s", "max_connections": 200, "enabled": 1, "enable_client_messages": 0,
            "max_event_payload_in_kb": null, "max_event_batch_size": 3,
            "webhooks": r#"[{"url":"http://a","event_types":["member_added"],"headers":{"X-A":1},"filter":{"channel_name_starts_with":"presence-a"}}, {"event_types":[]}]"#,
        });
        let app = App::from_value(&row, &defaults()).unwrap();
        let cached = App::from_value(&serde_json::from_str(&app.to_json()).unwrap(), &defaults()).unwrap();
        for app in [app, cached] {
            assert_eq!((app.id.as_str(), app.max_connections), ("12", 200));
            assert!(app.enabled && !app.enable_client_messages);
            assert_eq!((app.max_event_payload_kb, app.max_event_batch_size), (100.0, 3));
            assert_eq!(app.webhooks.len(), 1);
            assert_eq!(app.webhooks[0].headers, [("X-A".to_owned(), "1".to_owned())]);
            assert!(app.wants(WebhookEvent::MemberAdded) && !app.wants(WebhookEvent::MemberRemoved));
            assert!(app.webhooks[0].accepts("member_added", "presence-ab"));
            assert!(!app.webhooks[0].accepts("member_added", "presence-b"));
        }
    }

    #[test]
    fn never_invents_credentials() {
        assert!(App::from_value(&json!({"id": "a", "key": "k"}), &defaults()).is_none());
        assert!(App::from_value(&json!({"id": "a", "key": "k", "secret": ""}), &defaults()).is_none());
    }
}
