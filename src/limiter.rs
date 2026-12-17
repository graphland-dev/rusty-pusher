//! Rate limits: a fixed one-second window per key, starting with its first use.

use crate::{config::{Options, StoreDriver}, redis};
use ahash::RandomState;
use anyhow::Result;
use dashmap::DashMap;
use fred::{clients::Client, interfaces::LuaInterface};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const WINDOW: Duration = Duration::from_secs(1);

/// Same keys and counting as the `rate-limiter-flexible` package, so that nodes can be mixed.
const SCRIPT: &str = r"
redis.call('set', KEYS[1], 0, 'EX', ARGV[2], 'NX')
local consumed = redis.call('incrby', KEYS[1], ARGV[1])
local ttl = redis.call('pttl', KEYS[1])
if ttl == -1 then
    redis.call('expire', KEYS[1], ARGV[2])
    ttl = 1000 * ARGV[2]
end
return {consumed, ttl}
";

pub enum Limiter {
    Local(Arc<DashMap<String, (Instant, u64), RandomState>>),
    Redis { client: Client, prefix: String },
}

#[derive(Debug, PartialEq)]
pub struct Quota {
    pub limit: u64,
    pub remaining: u64,
    pub retry_after: f64,
}

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Unlimited,
    Allowed(Quota),
    Exceeded,
}

impl Limiter {
    pub async fn connect(options: &Options) -> Result<Self> {
        if options.rate_limiter == StoreDriver::Redis {
            return Ok(Self::Redis {
                client: redis::connect(&options.rate_limiter_redis).await?,
                prefix: options.rate_limiter_redis.key_prefix.clone(),
            });
        }
        let windows = Arc::new(DashMap::default());
        let weak = Arc::downgrade(&windows);
        tokio::spawn(async move {
            while let Some(windows) = weak.upgrade() {
                windows.retain(|_, (start, _): &mut (Instant, u64)| start.elapsed() < WINDOW);
                drop(windows);
                tokio::time::sleep(Duration::from_secs(10)).await;
            }
        });
        Ok(Self::Local(windows))
    }

    /// Take `points` from the quota of `key`. A negative `limit` means unlimited.
    pub async fn consume(&self, app_id: &str, key: &str, points: usize, limit: i64) -> Verdict {
        let Ok(limit) = u64::try_from(limit) else { return Verdict::Unlimited };
        let key = format!("app:{app_id}:{app_id}:{key}");
        let points = points as u64;

        let (consumed, left) = match self {
            Self::Local(windows) => {
                let mut window = windows.entry(key).or_insert_with(|| (Instant::now(), 0));
                if window.0.elapsed() >= WINDOW {
                    *window = (Instant::now(), 0);
                }
                window.1 += points;
                (window.1, WINDOW.saturating_sub(window.0.elapsed()))
            }
            Self::Redis { client, prefix } => {
                let args = vec![points, WINDOW.as_secs()];
                match client.eval::<(u64, i64), _, _, _>(SCRIPT, vec![format!("{prefix}{key}")], args).await {
                    Ok((consumed, ttl)) => (consumed, Duration::from_millis(ttl.max(0) as u64)),
                    Err(error) => {
                        // Like the original, a limit that cannot be checked counts as exceeded.
                        tracing::error!(%error, "cannot check the rate limit in Redis");
                        return Verdict::Exceeded;
                    }
                }
            }
        };

        if consumed > limit {
            return Verdict::Exceeded;
        }
        Verdict::Allowed(Quota { limit, remaining: limit - consumed, retry_after: left.as_millis() as f64 / 1000.0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn local_window() {
        let limiter = Limiter::Local(Default::default());
        let take = |points, limit| limiter.consume("a", "k", points, limit);
        assert_eq!(take(1000, -1).await, Verdict::Unlimited);
        assert!(matches!(take(2, 3).await, Verdict::Allowed(Quota { remaining: 1, .. })));
        assert!(matches!(take(1, 3).await, Verdict::Allowed(Quota { remaining: 0, .. })));
        assert_eq!(take(1, 3).await, Verdict::Exceeded);
        tokio::time::sleep(WINDOW).await;
        assert!(matches!(take(1, 3).await, Verdict::Allowed(Quota { remaining: 2, .. })));
        assert_eq!(limiter.consume("b", "k", 1, 0).await, Verdict::Exceeded);
    }
}
