//! Key/value cache holding the last event of caching channels, and apps when shared via Redis.

use crate::{config::{Options, StoreDriver}, redis};
use anyhow::Result;
use dashmap::DashMap;
use fred::{clients::Client, interfaces::KeysInterface, types::Expiration};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

type Entries = DashMap<String, (String, Option<Instant>)>;

pub enum Cache {
    Memory(Arc<Entries>),
    Redis { client: Client, prefix: String },
}

impl Cache {
    pub async fn connect(options: &Options) -> Result<Self> {
        if options.cache == StoreDriver::Redis {
            return Ok(Self::Redis {
                client: redis::connect(&options.cache_redis).await?,
                prefix: options.cache_redis.key_prefix.clone(),
            });
        }
        let entries = Arc::new(Entries::new());
        let weak = Arc::downgrade(&entries);
        tokio::spawn(async move {
            while let Some(entries) = weak.upgrade() {
                let now = Instant::now();
                entries.retain(|_, (_, expires)| expires.is_none_or(|at| at > now));
                drop(entries);
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        });
        Ok(Self::Memory(entries))
    }

    pub async fn get(&self, key: &str) -> Option<String> {
        match self {
            Self::Memory(entries) => {
                let entry = entries.get(key)?;
                entry.1.is_none_or(|at| at > Instant::now()).then(|| entry.0.clone())
            }
            Self::Redis { client, prefix } => match client.get(format!("{prefix}{key}")).await {
                Ok(value) => value,
                Err(error) => {
                    tracing::warn!(%error, "cannot read from the Redis cache");
                    None
                }
            },
        }
    }

    /// A `ttl` (in seconds) of zero or less never expires.
    pub async fn set(&self, key: &str, value: String, ttl: i64) {
        match self {
            Self::Memory(entries) => {
                let expires = (ttl > 0).then(|| Instant::now() + Duration::from_secs(ttl as u64));
                entries.insert(key.to_owned(), (value, expires));
            }
            Self::Redis { client, prefix } => {
                let expire = (ttl > 0).then_some(Expiration::EX(ttl));
                let result: Result<(), _> = client.set(format!("{prefix}{key}"), value, expire, None, false).await;
                if let Err(error) = result {
                    tracing::warn!(%error, "cannot write to the Redis cache");
                }
            }
        }
    }
}
