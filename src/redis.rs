//! Redis connections, built from soketi's ioredis-style options. Covers standalone, Sentinel and
//! Cluster deployments; connections re-establish themselves.

use crate::config::RedisOptions;
use anyhow::{Context, Result, ensure};
use fred::{
    clients::{Client, SubscriberClient},
    interfaces::ClientLike,
    types::{
        Builder,
        config::{Config, Server, ServerConfig, TlsConnector},
    },
};
use std::time::Duration;

/// Messages buffered between the Redis connection and the task handling them.
const SUBSCRIBER_BUFFER: usize = 16 * 1024;

fn builder(o: &RedisOptions) -> Result<Builder> {
    let servers = |nodes: &[(String, u16)]| nodes.iter().map(|(h, p)| Server::new(h, *p)).collect();
    let server = if o.cluster_mode {
        ensure!(!o.cluster_nodes.is_empty(), "Redis cluster mode needs `database.redis.clusterNodes`");
        ServerConfig::Clustered { hosts: servers(&o.cluster_nodes), policy: Default::default() }
    } else if !o.sentinels.is_empty() {
        ServerConfig::Sentinel {
            hosts: servers(&o.sentinels),
            service_name: o.master_name.clone(),
            username: None,
            password: o.sentinel_password.clone(),
        }
    } else {
        ServerConfig::new_centralized(&o.host, o.port)
    };

    let mut config = Config {
        server,
        username: o.username.clone(),
        password: o.password.clone(),
        // Redis Cluster only has database 0.
        database: (!o.cluster_mode && o.db > 0).then_some(o.db),
        ..Default::default()
    };
    if o.tls {
        config.tls = Some(TlsConnector::default_rustls()?.into());
    }

    let mut builder = Builder::from_config(config);
    builder.set_policy(fred::types::config::ReconnectPolicy::new_exponential(0, 50, 5_000, 2));
    builder.with_connection_config(|c| {
        c.connection_timeout = Duration::from_secs(10);
        c.tcp.nodelay = Some(true);
    });
    Ok(builder)
}

fn describe(o: &RedisOptions) -> String {
    if o.cluster_mode {
        format!("cannot connect to the Redis cluster at {:?}", o.cluster_nodes)
    } else if !o.sentinels.is_empty() {
        format!("cannot connect to Redis through the sentinels at {:?}", o.sentinels)
    } else {
        format!("cannot connect to Redis at {}:{}", o.host, o.port)
    }
}

/// Commands fail after a few seconds instead of waiting for an unreachable server.
pub async fn connect(o: &RedisOptions) -> Result<Client> {
    let mut builder = builder(o)?;
    builder.with_performance_config(|c| c.default_command_timeout = Duration::from_secs(5));
    let client = builder.build()?;
    client.init().await.with_context(|| describe(o))?;
    Ok(client)
}

/// For commands that block on the server side, which the default timeout would interrupt.
pub async fn connect_blocking(o: &RedisOptions) -> Result<Client> {
    let client = builder(o)?.build()?;
    client.init().await.with_context(|| describe(o))?;
    Ok(client)
}

pub async fn connect_subscriber(o: &RedisOptions) -> Result<SubscriberClient> {
    let mut builder = builder(o)?;
    builder.with_performance_config(|c| c.broadcast_channel_capacity = SUBSCRIBER_BUFFER);
    let client = builder.build_subscriber_client()?;
    client.init().await.with_context(|| describe(o))?;
    Ok(client)
}
